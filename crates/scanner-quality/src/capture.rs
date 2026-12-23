use scanner_core::num::u32_to_f32;
use scanner_core::{DocumentCandidate, ImageView, Quadrilateral, ScannerError};

use crate::metrics::{QualityIssue, ScanQuality};
use crate::preview::{CaptureRegion, PreviewReport, PreviewThresholds, Thumbnail, page_score};

/// Conditions a frame must meet before automatic capture.
///
/// The defaults are starting values from the specification and must be
/// calibrated with real photographs.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
pub struct CaptureThresholds {
    /// Smallest detection confidence, in `0.0..=1.0`.
    pub min_confidence: f32,
    /// How long the document must stay still, in milliseconds.
    pub stable_ms: u64,
    /// Largest corner movement while still, as a fraction of the frame diagonal.
    pub max_displacement: f32,
    /// Smallest document area as a fraction of the frame.
    pub min_area_ratio: f32,
    /// Wait after a capture before the next one, in milliseconds.
    pub cooldown_ms: u64,
}

impl Default for CaptureThresholds {
    fn default() -> Self {
        Self {
            min_confidence: 0.85,
            stable_ms: 500,
            max_displacement: 0.02,
            min_area_ratio: 0.30,
            cooldown_ms: 1000,
        }
    }
}

/// One analysed video frame.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameObservation<'a> {
    /// Monotonic frame time in milliseconds.
    pub timestamp_ms: u64,
    /// Frame width in pixels.
    pub frame_width: u32,
    /// Frame height in pixels.
    pub frame_height: u32,
    /// Best detection in this frame, if any.
    pub candidate: Option<&'a DocumentCandidate>,
    /// Quality of this frame.
    pub quality: &'a ScanQuality,
}

/// What the camera UI should do after a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum CaptureDecision {
    /// No suitable document is in view.
    Searching,
    /// A document is in view but the frame has a quality problem.
    Blocked {
        /// The first problem found.
        issue: QualityIssue,
    },
    /// The document is steady; capture fires when `progress` reaches 1.
    HoldSteady {
        /// Fraction of the stability time elapsed, in `0.0..=1.0`.
        progress: f32,
    },
    /// Take the high-resolution photo now.
    Capture,
    /// A capture just happened; wait before the next.
    CoolingDown,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Searching,
    Tracking {
        since_ms: u64,
        anchor: Quadrilateral,
        full_frame: bool,
    },
    Cooldown {
        until_ms: u64,
    },
}

/// Preview memory for [`AutoCapture::observe_preview`].
#[derive(Debug, Clone, PartialEq)]
struct PreviewMemory {
    /// Thumbnail of the previous preview frame, for motion.
    previous: Option<Thumbnail>,
    last_frame_ms: Option<u64>,
    /// Signature of the view at the last capture.
    captured: Option<Thumbnail>,
    /// `false` after a capture until the view changes to a new page.
    armed: bool,
    report: PreviewReport,
}

impl PreviewMemory {
    const fn new() -> Self {
        Self {
            previous: None,
            last_frame_ms: None,
            captured: None,
            armed: true,
            report: PreviewReport::EMPTY,
        }
    }
}

/// State machine that decides when to capture automatically.
///
/// Feed it one [`FrameObservation`] per analysed frame. It reports
/// [`CaptureDecision::Capture`] once a confident, large, sharp document
/// has stayed within `max_displacement` of where it was first seen for
/// `stable_ms`, then waits `cooldown_ms`.
///
/// [`Self::observe_preview`] also reads the preview pixels. It adds motion,
/// a full-frame page classifier and a guard against a second capture of the
/// same page.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoCapture {
    thresholds: CaptureThresholds,
    preview: PreviewThresholds,
    state: State,
    memory: PreviewMemory,
}

impl AutoCapture {
    /// Creates a state machine in the searching state.
    #[must_use]
    pub const fn new(thresholds: CaptureThresholds) -> Self {
        Self::with_preview(thresholds, PreviewThresholds::DEFAULT)
    }

    /// Creates a state machine with limits for [`Self::observe_preview`].
    #[must_use]
    pub const fn with_preview(thresholds: CaptureThresholds, preview: PreviewThresholds) -> Self {
        Self {
            thresholds,
            preview,
            state: State::Searching,
            memory: PreviewMemory::new(),
        }
    }

    /// Returns the active thresholds.
    #[must_use]
    pub const fn thresholds(&self) -> &CaptureThresholds {
        &self.thresholds
    }

    /// Returns the limits for [`Self::observe_preview`].
    #[must_use]
    pub const fn preview_thresholds(&self) -> &PreviewThresholds {
        &self.preview
    }

    /// Returns the measurements of the last [`Self::observe_preview`] call.
    #[must_use]
    pub const fn preview_report(&self) -> &PreviewReport {
        &self.memory.report
    }

    /// Returns to the searching state, for example after manual capture.
    ///
    /// This also forgets the preview history, so the page in view can be
    /// captured again after `stable_ms`. To prevent that after a photo was
    /// saved, call [`Self::mark_captured`] after this method.
    pub fn reset(&mut self) {
        self.state = State::Searching;
        self.memory = PreviewMemory::new();
    }

    /// Records that a photo of the current view was saved at `timestamp_ms`.
    ///
    /// Call this after a successful manual or automatic camera capture. It
    /// starts the cooldown. [`Self::observe_preview`] then does not capture
    /// again until the view changes to a new page: a burst of motion, or a
    /// still view that differs from the one in view now.
    pub fn mark_captured(&mut self, timestamp_ms: u64) {
        self.state = State::Cooldown {
            until_ms: timestamp_ms.saturating_add(self.thresholds.cooldown_ms),
        };
        self.memory.armed = false;
        self.memory.captured = self.memory.previous.as_ref().and_then(Thumbnail::signature);
        self.memory.report.awaiting_new_page = true;
    }

    /// Processes one frame and returns the decision for it.
    pub fn observe(&mut self, frame: &FrameObservation<'_>) -> CaptureDecision {
        let now = frame.timestamp_ms;
        if let State::Cooldown { until_ms } = self.state {
            if now < until_ms {
                return CaptureDecision::CoolingDown;
            }
            self.state = State::Searching;
        }

        let t = &self.thresholds;
        let Some(candidate) = frame
            .candidate
            .filter(|c| c.confidence >= t.min_confidence && c.area_ratio >= t.min_area_ratio)
        else {
            self.state = State::Searching;
            return CaptureDecision::Searching;
        };
        if let Some(&issue) = frame.quality.issues.first() {
            self.state = State::Searching;
            return CaptureDecision::Blocked { issue };
        }

        let diagonal = u32_to_f32(frame.frame_width).hypot(u32_to_f32(frame.frame_height));
        let max_move = diagonal * t.max_displacement;
        let since_ms = match self.state {
            State::Tracking {
                since_ms,
                anchor,
                full_frame: false,
            } if anchor.max_corner_distance(&candidate.corners) <= max_move => since_ms,
            _ => {
                self.state = State::Tracking {
                    since_ms: now,
                    anchor: candidate.corners,
                    full_frame: false,
                };
                now
            }
        };

        let held = now.saturating_sub(since_ms);
        if held >= t.stable_ms {
            self.state = State::Cooldown {
                until_ms: now.saturating_add(t.cooldown_ms),
            };
            return CaptureDecision::Capture;
        }
        hold_steady(held, t.stable_ms)
    }

    /// Processes one preview frame and its pixels.
    ///
    /// This extends [`Self::observe`]:
    ///
    /// - A frame without a confident outline is accepted as a full-frame page
    ///   when the embedded classifier scores the thumbnail at least
    ///   `min_page_score` or the fine print check finds distributed dark
    ///   strokes. Both paths keep the full frame for review.
    /// - The view must stay still, by both the corner limit and the fraction
    ///   of changed thumbnail pixels, for `stable_ms`.
    /// - After a capture it reports [`CaptureDecision::CoolingDown`] until the
    ///   view changes to a new page, so a page that stays in view is captured once.
    ///
    /// [`Self::preview_report`] tells which region to keep after
    /// [`CaptureDecision::Capture`].
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::InvalidGeometry`] if `analysis_size` is zero.
    pub fn observe_preview(
        &mut self,
        frame: &FrameObservation<'_>,
        image: &ImageView<'_>,
    ) -> Result<CaptureDecision, ScannerError> {
        let p = self.preview;
        let thumb = Thumbnail::from_image(image, p.analysis_size)?;
        // A processing stall cannot count as time spent holding the camera still.
        // Keep the last saved page signature when the editor closes.
        let previous = self.memory.last_frame_ms.replace(frame.timestamp_ms);
        if matches!(self.state, State::Tracking { .. })
            && previous.is_some_and(|t| frame.timestamp_ms.checked_sub(t).is_none_or(|dt| dt > 500))
        {
            self.state = State::Searching;
        }
        let motion = self
            .memory
            .previous
            .as_ref()
            .and_then(|prev| prev.changed_ratio(&thumb, p.motion_level));
        let score = page_score(&thumb.features());
        if !self.memory.armed {
            let turned = motion.is_some_and(|m| m >= p.change_ratio);
            let replaced = self.memory.captured.as_ref().is_some_and(|captured| {
                thumb
                    .signature()
                    .and_then(|s| captured.content_change_ratio(&s, p.motion_level))
                    .is_some_and(|c| c >= p.change_ratio)
            });
            if turned || replaced {
                self.memory.armed = true;
                self.memory.captured = None;
            }
        }
        // Preserve the raw motion ratio for page changes and diagnostics.
        let still = motion.is_some_and(|m| {
            m <= p.still_ratio
                && (m <= 0.01
                    || self
                        .memory
                        .previous
                        .as_ref()
                        .is_some_and(|prev| prev.distributed_motion(&thumb, p.motion_level)))
        });
        self.memory.previous = Some(thumb);
        let mut region = self.preview_region(frame, score);
        if region.is_none() && self.preview.check_fine_print && crate::print::fine_print(image)? {
            region = Some(CaptureRegion::FullFrame);
        }
        self.memory.report = PreviewReport {
            region,
            page_score: score,
            motion,
            awaiting_new_page: !self.memory.armed,
        };
        Ok(self.preview_decision(frame, region, still))
    }

    fn preview_region(&self, frame: &FrameObservation<'_>, score: f32) -> Option<CaptureRegion> {
        let t = &self.thresholds;
        if frame
            .candidate
            .is_some_and(|c| c.confidence >= t.min_confidence && c.area_ratio >= t.min_area_ratio)
        {
            Some(CaptureRegion::Outline)
        } else if score >= self.preview.min_page_score {
            Some(CaptureRegion::FullFrame)
        } else {
            None
        }
    }

    fn preview_decision(
        &mut self,
        frame: &FrameObservation<'_>,
        region: Option<CaptureRegion>,
        still: bool,
    ) -> CaptureDecision {
        let now = frame.timestamp_ms;
        if let State::Cooldown { until_ms } = self.state {
            if now < until_ms {
                return CaptureDecision::CoolingDown;
            }
            self.state = State::Searching;
        }
        let Some(region) = region else {
            self.state = State::Searching;
            return CaptureDecision::Searching;
        };
        if !self.memory.armed {
            self.state = State::Searching;
            return CaptureDecision::CoolingDown;
        }
        if let Some(&issue) = frame.quality.issues.first() {
            self.state = State::Searching;
            return CaptureDecision::Blocked { issue };
        }

        let full_frame = region == CaptureRegion::FullFrame;
        let anchor = match (full_frame, frame.candidate) {
            (false, Some(candidate)) => candidate.corners,
            _ => Quadrilateral::full_frame(
                u32_to_f32(frame.frame_width),
                u32_to_f32(frame.frame_height),
            ),
        };
        let diagonal = u32_to_f32(frame.frame_width).hypot(u32_to_f32(frame.frame_height));
        let max_move = diagonal * self.thresholds.max_displacement;
        let since_ms = match self.state {
            State::Tracking {
                since_ms,
                anchor: previous,
                full_frame: was_full,
            } if still
                && was_full == full_frame
                && previous.max_corner_distance(&anchor) <= max_move =>
            {
                since_ms
            }
            _ => {
                self.state = State::Tracking {
                    since_ms: now,
                    anchor,
                    full_frame,
                };
                now
            }
        };

        let held = now.saturating_sub(since_ms);
        if still && held >= self.thresholds.stable_ms {
            self.mark_captured(now);
            return CaptureDecision::Capture;
        }
        hold_steady(held, self.thresholds.stable_ms)
    }
}

fn hold_steady(held: u64, stable_ms: u64) -> CaptureDecision {
    let progress = if stable_ms == 0 {
        1.0
    } else {
        let held = u32::try_from(held).unwrap_or(u32::MAX);
        let total = u32::try_from(stable_ms).unwrap_or(u32::MAX);
        (f64::from(held) / f64::from(total)).clamp(0.0, 1.0)
    };
    CaptureDecision::HoldSteady {
        progress: scanner_core::num::f64_to_f32(progress),
    }
}

impl Default for AutoCapture {
    fn default() -> Self {
        Self::new(CaptureThresholds::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::Point;

    fn good_quality() -> ScanQuality {
        ScanQuality {
            sharpness: 500.0,
            glare_ratio: 0.0,
            brightness: 0.5,
            issues: vec![],
        }
    }

    fn candidate(offset: f32) -> DocumentCandidate {
        let q = Quadrilateral::full_frame(400.0, 300.0);
        DocumentCandidate {
            corners: Quadrilateral::from_unordered(
                q.corners()
                    .map(|p| Point::new(p.x + offset + 100.0, p.y + 80.0)),
            ),
            confidence: 0.95,
            area_ratio: 0.4,
            geometry_score: 1.0,
        }
    }

    fn frame<'a>(
        t: u64,
        c: Option<&'a DocumentCandidate>,
        q: &'a ScanQuality,
    ) -> FrameObservation<'a> {
        FrameObservation {
            timestamp_ms: t,
            frame_width: 640,
            frame_height: 480,
            candidate: c,
            quality: q,
        }
    }

    #[test]
    fn captures_after_stable_period_then_cools_down() {
        let mut ac = AutoCapture::default();
        let q = good_quality();
        let c = candidate(0.0);
        assert_eq!(
            ac.observe(&frame(0, Some(&c), &q)),
            CaptureDecision::HoldSteady { progress: 0.0 }
        );
        assert_eq!(
            ac.observe(&frame(250, Some(&c), &q)),
            CaptureDecision::HoldSteady { progress: 0.5 }
        );
        assert_eq!(
            ac.observe(&frame(500, Some(&c), &q)),
            CaptureDecision::Capture
        );
        assert_eq!(
            ac.observe(&frame(900, Some(&c), &q)),
            CaptureDecision::CoolingDown
        );
        assert_eq!(
            ac.observe(&frame(1500, Some(&c), &q)),
            CaptureDecision::HoldSteady { progress: 0.0 }
        );
    }

    #[test]
    fn movement_restarts_the_timer() {
        let mut ac = AutoCapture::default();
        let q = good_quality();
        let (still, moved) = (candidate(0.0), candidate(40.0));
        ac.observe(&frame(0, Some(&still), &q));
        ac.observe(&frame(400, Some(&moved), &q));
        assert_eq!(
            ac.observe(&frame(600, Some(&moved), &q)),
            CaptureDecision::HoldSteady { progress: 0.4 }
        );
    }

    #[test]
    fn small_jitter_is_tolerated() {
        let mut ac = AutoCapture::default();
        let q = good_quality();
        ac.observe(&frame(0, Some(&candidate(0.0)), &q));
        assert_eq!(
            ac.observe(&frame(600, Some(&candidate(5.0)), &q)),
            CaptureDecision::Capture
        );
    }

    #[test]
    fn quality_issue_blocks_and_resets() {
        let mut ac = AutoCapture::default();
        let good = good_quality();
        let blurry = ScanQuality {
            issues: vec![QualityIssue::Blurry],
            ..good_quality()
        };
        let c = candidate(0.0);
        ac.observe(&frame(0, Some(&c), &good));
        assert_eq!(
            ac.observe(&frame(300, Some(&c), &blurry)),
            CaptureDecision::Blocked {
                issue: QualityIssue::Blurry
            }
        );
        assert_eq!(
            ac.observe(&frame(600, Some(&c), &good)),
            CaptureDecision::HoldSteady { progress: 0.0 }
        );
    }

    #[test]
    fn low_confidence_is_searching() {
        let mut ac = AutoCapture::default();
        let q = good_quality();
        let weak = DocumentCandidate {
            confidence: 0.5,
            ..candidate(0.0)
        };
        assert_eq!(
            ac.observe(&frame(0, Some(&weak), &q)),
            CaptureDecision::Searching
        );
        assert_eq!(ac.observe(&frame(10, None, &q)), CaptureDecision::Searching);
    }

    use crate::preview::tests::{gray, text_page};
    use scanner_core::ImageBuffer;

    /// Feeds `img` at each time and returns the decisions.
    fn feed(
        ac: &mut AutoCapture,
        img: &ImageBuffer,
        c: Option<&DocumentCandidate>,
        times: impl IntoIterator<Item = u64>,
    ) -> Vec<CaptureDecision> {
        let q = good_quality();
        times
            .into_iter()
            .map(|t| ac.observe_preview(&frame(t, c, &q), &img.view()).unwrap())
            .collect()
    }

    fn captures(decisions: &[CaptureDecision]) -> usize {
        decisions
            .iter()
            .filter(|d| **d == CaptureDecision::Capture)
            .count()
    }

    #[test]
    fn full_frame_page_without_outline_is_captured_once_when_still() {
        let mut ac = AutoCapture::default();
        let page = text_page(0, 0);
        let decisions = feed(&mut ac, &page, None, (0..=6).map(|i| i * 100));
        assert_eq!(
            decisions.first(),
            Some(&CaptureDecision::HoldSteady { progress: 0.0 })
        );
        assert_eq!(decisions.get(5), Some(&CaptureDecision::Capture));
        assert_eq!(ac.preview_report().region, Some(CaptureRegion::FullFrame));
        assert!(ac.preview_report().awaiting_new_page);

        // The same page stays in view long after the cooldown.
        let later = feed(&mut ac, &page, None, (7..=40).map(|i| i * 100));
        assert_eq!(captures(&later), 0);
        assert_eq!(later.last(), Some(&CaptureDecision::CoolingDown));
    }

    #[test]
    fn a_new_page_after_motion_is_captured_again() {
        let mut ac = AutoCapture::default();
        let first = feed(&mut ac, &text_page(0, 0), None, (0..=30).map(|i| i * 100));
        assert_eq!(captures(&first), 1);
        let next = text_page(0, 3);
        let turn = feed(&mut ac, &next, None, [3100]);
        assert!(!ac.preview_report().awaiting_new_page, "{turn:?}");
        let second = feed(&mut ac, &next, None, (32..=40).map(|i| i * 100));
        assert_eq!(captures(&second), 1);
    }

    #[test]
    fn blank_and_busy_views_are_not_captured() {
        let busy = gray(640, 480, |x, y| {
            let h = |s: u32| {
                let v = (x / s).wrapping_mul(73_856_093) ^ (y / s).wrapping_mul(19_349_663);
                v.wrapping_mul(2_654_435_761) >> 24
            };
            u8::try_from((h(3) + h(9) + h(27)) / 3).unwrap()
        });
        for img in [gray(640, 480, |_, _| 200), busy] {
            let mut ac = AutoCapture::default();
            let decisions = feed(&mut ac, &img, None, (0..=10).map(|i| i * 100));
            assert!(decisions.iter().all(|d| *d == CaptureDecision::Searching));
            assert_eq!(ac.preview_report().region, None);
        }
    }

    #[test]
    fn a_stall_restarts_the_hold_without_clearing_the_saved_page() {
        let mut ac = AutoCapture::default();
        let page = text_page(0, 0);
        let decisions = feed(&mut ac, &page, None, [0, 200, 900, 1100, 1400, 4000]);
        assert_eq!(decisions[2], CaptureDecision::HoldSteady { progress: 0.0 });
        assert_eq!(decisions[4], CaptureDecision::Capture);
        assert_eq!(decisions[5], CaptureDecision::CoolingDown);
    }

    #[test]
    fn preview_motion_restarts_the_timer() {
        let mut ac = AutoCapture::default();
        let (a, b) = (text_page(0, 0), text_page(11, 0));
        let mut decisions = Vec::new();
        for i in 0..10 {
            let img = if i % 2 == 0 { &a } else { &b };
            decisions.extend(feed(&mut ac, img, None, [i * 100]));
        }
        assert_eq!(captures(&decisions), 0);
        assert!(ac.preview_report().motion.unwrap() > 0.03);
    }

    #[test]
    fn a_settling_page_is_not_captured() {
        let mut ac = AutoCapture::default();
        let page = text_page(0, 0);
        // A dark patch that comes and goes covers about 2% of the view.
        let mut settling = page.clone();
        for row in settling.rows_mut().take(70) {
            row.iter_mut().take(90).for_each(|v| *v = 0);
        }
        let mut decisions = Vec::new();
        for i in 0..10 {
            let img = if i % 2 == 0 { &page } else { &settling };
            decisions.extend(feed(&mut ac, img, None, [i * 100]));
        }
        assert_eq!(captures(&decisions), 0);
        let motion = ac.preview_report().motion.unwrap();
        assert!((0.01..0.03).contains(&motion), "{motion}");
    }

    #[test]
    fn small_distributed_motion_allows_a_handheld_capture() {
        let mut ac = AutoCapture::default();
        let page = text_page(0, 0);
        let mut moved = page.clone();
        // Spread the same amount of motion across the page instead of one corner.
        for (y, row) in moved.rows_mut().enumerate() {
            if y % 120 < 20 {
                for (x, v) in row.iter_mut().enumerate() {
                    if x % 160 < 20 {
                        *v = 255 - *v;
                    }
                }
            }
        }
        let mut decisions = Vec::new();
        for i in 0..10 {
            let img = if i % 2 == 0 { &page } else { &moved };
            decisions.extend(feed(&mut ac, img, None, [i * 100]));
        }
        let motion = ac.preview_report().motion.unwrap();
        assert!((0.01..0.03).contains(&motion), "{motion}");
        assert_eq!(captures(&decisions), 1);
    }

    #[test]
    fn confident_outline_is_captured_without_the_classifier() {
        let mut ac = AutoCapture::default();
        let blank = gray(640, 480, |_, _| 128);
        let c = candidate(0.0);
        let decisions = feed(&mut ac, &blank, Some(&c), (0..=5).map(|i| i * 100));
        assert_eq!(decisions.last(), Some(&CaptureDecision::Capture));
        assert_eq!(ac.preview_report().region, Some(CaptureRegion::Outline));
    }

    #[test]
    fn preview_quality_issue_blocks() {
        let mut ac = AutoCapture::default();
        let blurry = ScanQuality {
            issues: vec![QualityIssue::Glare],
            ..good_quality()
        };
        let page = text_page(0, 0);
        let decision = ac
            .observe_preview(&frame(0, None, &blurry), &page.view())
            .unwrap();
        assert_eq!(
            decision,
            CaptureDecision::Blocked {
                issue: QualityIssue::Glare
            }
        );
    }

    #[test]
    fn reset_allows_a_new_capture_and_mark_captured_prevents_it() {
        let page = text_page(0, 0);
        let mut ac = AutoCapture::default();
        feed(&mut ac, &page, None, (0..=5).map(|i| i * 100));
        ac.reset();
        let again = feed(&mut ac, &page, None, (6..=12).map(|i| i * 100));
        assert_eq!(captures(&again), 1);

        // After a manual photo the parent calls reset and then mark_captured.
        let mut ac = AutoCapture::default();
        feed(&mut ac, &page, None, [0, 100]);
        ac.reset();
        feed(&mut ac, &page, None, [200]);
        ac.mark_captured(200);
        let after = feed(&mut ac, &page, None, (3..=30).map(|i| i * 100));
        assert_eq!(captures(&after), 0);
    }

    #[test]
    fn zero_analysis_size_is_an_error() {
        let preview = PreviewThresholds {
            analysis_size: 0,
            ..PreviewThresholds::default()
        };
        let mut ac = AutoCapture::with_preview(CaptureThresholds::default(), preview);
        let q = good_quality();
        let page = text_page(0, 0);
        assert_eq!(
            ac.observe_preview(&frame(0, None, &q), &page.view()),
            Err(ScannerError::InvalidGeometry)
        );
    }
}
