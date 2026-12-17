//! Runs the scenarios in `features/capture`.
#![expect(
    clippy::needless_pass_by_ref_mut,
    reason = "cucumber passes the World to every step as `&mut`"
)]

use std::str::FromStr;

use anyhow::{anyhow, ensure};
use cucumber::{Parameter, World as _, given, then, when};
use scanner_engine::core::{DocumentCandidate, Point, Quadrilateral};
use scanner_engine::quality::{
    AutoCapture, CaptureDecision, FrameObservation, QualityIssue, ScanQuality,
};
use scanner_features::StepResult;

/// Size of the simulated camera frame.
const FRAME_WIDTH: u32 = 1000;
const FRAME_HEIGHT: u32 = 750;
/// Time between analysed frames (20 frames per second).
const FRAME_INTERVAL_MS: u64 = 50;

#[derive(Debug, cucumber::World)]
#[world(init = Self::new)]
struct CaptureWorld {
    capture: AutoCapture,
    candidate: DocumentCandidate,
    quality: ScanQuality,
    /// Time of the next frame.
    now_ms: u64,
    /// Decisions for the frames of the last "stays still" step.
    decisions: Vec<CaptureDecision>,
}

impl CaptureWorld {
    fn new() -> Self {
        Self {
            capture: AutoCapture::default(),
            candidate: candidate(0.6, 0.95),
            quality: sharp_frame(),
            now_ms: 0,
            decisions: Vec::new(),
        }
    }
}

const fn sharp_frame() -> ScanQuality {
    ScanQuality {
        sharpness: 500.0,
        glare_ratio: 0.0,
        brightness: 0.5,
        issues: Vec::new(),
    }
}

/// A document in the middle of the frame. Only the scores decide capture;
/// the corners matter for movement.
fn candidate(area_ratio: f32, confidence: f32) -> DocumentCandidate {
    DocumentCandidate {
        corners: Quadrilateral::from_unordered([
            Point::new(200.0, 150.0),
            Point::new(800.0, 150.0),
            Point::new(800.0, 600.0),
            Point::new(200.0, 600.0),
        ]),
        confidence,
        area_ratio,
        geometry_score: 1.0,
    }
}

/// A frame quality problem, as the user sees it.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(name = "problem", regex = "blurry|glared|too dark|too bright")]
struct Problem(QualityIssue);

impl FromStr for Problem {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        Ok(Self(match s {
            "blurry" => QualityIssue::Blurry,
            "glared" => QualityIssue::Glare,
            "too dark" => QualityIssue::TooDark,
            "too bright" => QualityIssue::TooBright,
            other => return Err(anyhow!("unknown frame problem {other:?}")),
        }))
    }
}

#[given(expr = "a sharp document that fills {float}% of the frame with {float}% confidence")]
fn document(world: &mut CaptureWorld, area_percent: f32, confidence_percent: f32) {
    world.candidate = candidate(area_percent / 100.0, confidence_percent / 100.0);
}

#[given(expr = "the frame is {problem}")]
fn frame_problem(world: &mut CaptureWorld, problem: Problem) {
    world.quality.issues = vec![problem.0];
}

#[when(expr = "the document stays still for {int} ms")]
fn stay_still(world: &mut CaptureWorld, duration_ms: u64) -> StepResult {
    let end = world
        .now_ms
        .checked_add(duration_ms)
        .ok_or_else(|| anyhow!("time overflow"))?;
    world.decisions.clear();
    loop {
        let decision = world.capture.observe(&FrameObservation {
            timestamp_ms: world.now_ms,
            frame_width: FRAME_WIDTH,
            frame_height: FRAME_HEIGHT,
            candidate: Some(&world.candidate),
            quality: &world.quality,
        });
        world.decisions.push(decision);
        if world.now_ms >= end {
            break;
        }
        world.now_ms = world.now_ms.saturating_add(FRAME_INTERVAL_MS).min(end);
    }
    world.now_ms = end.saturating_add(FRAME_INTERVAL_MS);
    Ok(())
}

#[when(expr = "the document moves by {float}% of the frame")]
fn move_document(world: &mut CaptureWorld, percent: f32) {
    let shift = f32::from(u16::try_from(FRAME_WIDTH).unwrap_or(u16::MAX)) * percent / 100.0;
    let moved = world
        .candidate
        .corners
        .corners()
        .map(|p| Point::new(p.x + shift, p.y));
    world.candidate.corners = Quadrilateral::from_unordered(moved);
}

#[then("the scanner captures the page")]
fn captures(world: &mut CaptureWorld) -> StepResult {
    ensure!(
        world.decisions.contains(&CaptureDecision::Capture),
        "no capture: {:?}",
        world.decisions
    );
    Ok(())
}

#[then("the scanner asks the user to hold steady")]
fn hold_steady(world: &mut CaptureWorld) -> StepResult {
    ensure!(
        !world.decisions.contains(&CaptureDecision::Capture)
            && matches!(
                world.decisions.last(),
                Some(CaptureDecision::HoldSteady { .. })
            ),
        "decisions: {:?}",
        world.decisions
    );
    Ok(())
}

#[then("the scanner keeps searching")]
fn keeps_searching(world: &mut CaptureWorld) -> StepResult {
    ensure!(
        world
            .decisions
            .iter()
            .all(|d| *d == CaptureDecision::Searching),
        "decisions: {:?}",
        world.decisions
    );
    Ok(())
}

#[then(expr = "capture is blocked because the frame is {problem}")]
fn blocked(world: &mut CaptureWorld, problem: Problem) -> StepResult {
    let expected = CaptureDecision::Blocked { issue: problem.0 };
    ensure!(
        world.decisions.iter().all(|d| *d == expected),
        "decisions: {:?}",
        world.decisions
    );
    Ok(())
}

#[then("the scanner waits before the next capture")]
fn cooling_down(world: &mut CaptureWorld) -> StepResult {
    ensure!(
        !world.decisions.contains(&CaptureDecision::Capture)
            && world.decisions.contains(&CaptureDecision::CoolingDown),
        "decisions: {:?}",
        world.decisions
    );
    Ok(())
}

fn main() {
    if scanner_features::is_nextest_listing(std::env::args()) {
        return;
    }
    futures::executor::block_on(
        CaptureWorld::cucumber()
            .fail_on_skipped()
            .run_and_exit(concat!(env!("CARGO_MANIFEST_DIR"), "/features/capture")),
    );
}
