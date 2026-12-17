use scanner_core::num::u32_to_f32;
use scanner_core::{DocumentCandidate, Quadrilateral};

use crate::metrics::{QualityIssue, ScanQuality};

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
    },
    Cooldown {
        until_ms: u64,
    },
}

/// State machine that decides when to capture automatically.
///
/// Feed it one [`FrameObservation`] per analysed frame. It reports
/// [`CaptureDecision::Capture`] once a confident, large, sharp document
/// has stayed within `max_displacement` of where it was first seen for
/// `stable_ms`, then waits `cooldown_ms`.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoCapture {
    thresholds: CaptureThresholds,
    state: State,
}

impl AutoCapture {
    /// Creates a state machine in the searching state.
    #[must_use]
    pub const fn new(thresholds: CaptureThresholds) -> Self {
        Self {
            thresholds,
            state: State::Searching,
        }
    }

    /// Returns the active thresholds.
    #[must_use]
    pub const fn thresholds(&self) -> &CaptureThresholds {
        &self.thresholds
    }

    /// Returns to the searching state, for example after manual capture.
    pub const fn reset(&mut self) {
        self.state = State::Searching;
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
            State::Tracking { since_ms, anchor }
                if anchor.max_corner_distance(&candidate.corners) <= max_move =>
            {
                since_ms
            }
            _ => {
                self.state = State::Tracking {
                    since_ms: now,
                    anchor: candidate.corners,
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
        let progress = if t.stable_ms == 0 {
            1.0
        } else {
            let held = u32::try_from(held).unwrap_or(u32::MAX);
            let total = u32::try_from(t.stable_ms).unwrap_or(u32::MAX);
            (f64::from(held) / f64::from(total)).clamp(0.0, 1.0)
        };
        CaptureDecision::HoldSteady {
            progress: scanner_core::num::f64_to_f32(progress),
        }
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
}
