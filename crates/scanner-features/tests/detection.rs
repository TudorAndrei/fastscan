//! Runs the scenarios in `features/detection`.
#![expect(
    clippy::needless_pass_by_ref_mut,
    reason = "cucumber passes the World to every step as `&mut`"
)]

use anyhow::{Context as _, ensure};
use cucumber::{World as _, given, then, when};
use scanner_engine::core::{DocumentCandidate, ImageBuffer, Quadrilateral, ScannerError};
use scanner_engine::{ScanOptions, ScannedPage, ScannerEngine};
use scanner_features::{
    StepResult, empty_surface_photo, high_resolution_page_corners, high_resolution_page_photo,
    page_corners, page_photo, pale_desk_page_corners, pale_desk_photo,
};

#[derive(Debug, Default, cucumber::World)]
struct DetectionWorld {
    engine: ScannerEngine,
    photo: Option<ImageBuffer>,
    /// True corners of the page in `photo`.
    truth: Option<Quadrilateral>,
    candidates: Vec<DocumentCandidate>,
    /// Candidates found on the downscaled frame only, before refinement.
    coarse: Vec<DocumentCandidate>,
    scan: Option<Result<ScannedPage, ScannerError>>,
}

impl DetectionWorld {
    fn photo(&self) -> anyhow::Result<&ImageBuffer> {
        self.photo.as_ref().context("no photo was given")
    }
}

#[given("a photo of a page that lies in perspective on a dark desk")]
fn page_in_perspective(world: &mut DetectionWorld) -> StepResult {
    world.photo = Some(page_photo()?);
    world.truth = Some(page_corners());
    Ok(())
}

#[given("a 12 megapixel photo of a page that lies in perspective on a dark desk")]
fn high_resolution_page(world: &mut DetectionWorld) -> StepResult {
    world.photo = Some(high_resolution_page_photo()?);
    world.truth = Some(high_resolution_page_corners());
    Ok(())
}

#[given("a photo of a white page on a pale desk of almost the same brightness")]
fn page_on_pale_desk(world: &mut DetectionWorld) -> StepResult {
    world.photo = Some(pale_desk_photo()?);
    world.truth = Some(pale_desk_page_corners());
    Ok(())
}

#[given("a photo of an empty surface")]
fn empty_surface(world: &mut DetectionWorld) -> StepResult {
    world.photo = Some(empty_surface_photo()?);
    Ok(())
}

#[when("the scanner looks for documents")]
fn look_for_documents(world: &mut DetectionWorld) -> StepResult {
    world.candidates = world.engine.detect(&world.photo()?.view())?;
    Ok(())
}

#[when("the scanner looks for documents in the still photo")]
fn look_in_still_photo(world: &mut DetectionWorld) -> StepResult {
    let view = world.photo()?.view();
    let (fine, coarse) = (
        world.engine.detect_photo(&view)?,
        world.engine.detect(&view)?,
    );
    world.candidates = fine;
    world.coarse = coarse;
    Ok(())
}

#[when("the scanner scans the photo")]
fn scan(world: &mut DetectionWorld) -> StepResult {
    let result = world
        .engine
        .scan(&world.photo()?.view(), &ScanOptions::default());
    world.scan = Some(result);
    Ok(())
}

#[then(expr = "it finds the page within {float} pixels of each true corner")]
fn finds_page(world: &mut DetectionWorld, tolerance: f32) -> StepResult {
    let best = world.candidates.first().context("no document was found")?;
    let truth = world.truth.context("the photo has no known page")?;
    for (found, truth) in best.corners.corners().iter().zip(truth.corners()) {
        ensure!(
            found.distance(truth) <= tolerance,
            "corner {found:?} is not within {tolerance} px of {truth:?}"
        );
    }
    Ok(())
}

#[then("each corner is closer to the true corner than the corner found on the downscaled frame")]
fn closer_than_coarse(world: &mut DetectionWorld) -> StepResult {
    let fine = world.candidates.first().context("no document was found")?;
    let coarse = world
        .coarse
        .first()
        .context("no coarse document was found")?;
    let truth = world.truth.context("the photo has no known page")?;
    for ((f, c), t) in fine
        .corners
        .corners()
        .iter()
        .zip(coarse.corners.corners())
        .zip(truth.corners())
    {
        ensure!(
            f.distance(t) < c.distance(t),
            "refined corner {f:?} ({} px) is not closer to {t:?} than {c:?} ({} px)",
            f.distance(t),
            c.distance(t)
        );
    }
    Ok(())
}

#[then("every candidate has a confidence and an area ratio between 0 and 1")]
fn scores_are_fractions(world: &mut DetectionWorld) -> StepResult {
    for candidate in &world.candidates {
        ensure!(
            (0.0..=1.0).contains(&candidate.confidence)
                && (0.0..=1.0).contains(&candidate.area_ratio),
            "candidate scores out of range: {candidate:?}"
        );
    }
    Ok(())
}

#[then("it finds no document")]
fn finds_nothing(world: &mut DetectionWorld) -> StepResult {
    ensure!(world.candidates.is_empty(), "found {:?}", world.candidates);
    Ok(())
}

#[then("the scan fails because no document was found")]
fn scan_fails(world: &mut DetectionWorld) -> StepResult {
    let result = world.scan.as_ref().context("the photo was not scanned")?;
    ensure!(
        matches!(result, Err(ScannerError::DocumentNotFound)),
        "expected document not found, got {result:?}"
    );
    Ok(())
}

fn main() {
    if scanner_features::is_nextest_listing(std::env::args()) {
        return;
    }
    futures::executor::block_on(
        DetectionWorld::cucumber()
            .fail_on_skipped()
            .run_and_exit(concat!(env!("CARGO_MANIFEST_DIR"), "/features/detection")),
    );
}
