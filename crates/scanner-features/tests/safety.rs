//! Runs the scenarios in `features/safety`.
#![expect(
    clippy::needless_pass_by_ref_mut,
    reason = "cucumber passes the World to every step as `&mut`"
)]

use std::str::FromStr;

use anyhow::{Context as _, anyhow, ensure};
use cucumber::{Parameter, World as _, given, then, when};
use scanner_engine::codecs::{EncodeFormat, encode};
use scanner_engine::core::{ImageBuffer, Point, Quadrilateral, ScannerError};
use scanner_engine::{ScanOptions, ScannerConfig, ScannerEngine};
use scanner_features::{StepResult, empty_surface_photo, page_photo};

#[derive(Debug, Default, cucumber::World)]
struct SafetyWorld {
    config: ScannerConfig,
    photo: Option<ImageBuffer>,
    file: Vec<u8>,
    options: ScanOptions,
    /// The error of the last action, if it failed.
    outcome: Option<Result<(), ScannerError>>,
}

impl SafetyWorld {
    fn engine(&self) -> anyhow::Result<ScannerEngine> {
        Ok(ScannerEngine::new(self.config.clone())?)
    }

    fn photo(&self) -> anyhow::Result<&ImageBuffer> {
        self.photo.as_ref().context("no photo was given")
    }
}

/// Why the scanner refuses an input, as the user reads it.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(
    name = "reason",
    regex = "the image is too large|the format is not supported|the file cannot be read|the corners are not a valid page|a resource limit is not valid"
)]
enum Reason {
    TooLarge,
    Unsupported,
    Unreadable,
    BadCorners,
    BadLimit,
}

impl Reason {
    const fn matches(self, err: &ScannerError) -> bool {
        matches!(
            (self, err),
            (Self::TooLarge, ScannerError::ImageTooLarge { .. })
                | (Self::Unsupported, ScannerError::UnsupportedFormat)
                | (Self::Unreadable, ScannerError::EncodingFailed)
                | (Self::BadCorners, ScannerError::InvalidGeometry)
                | (Self::BadLimit, ScannerError::ResourceLimitExceeded)
        )
    }
}

impl FromStr for Reason {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        Ok(match s {
            "the image is too large" => Self::TooLarge,
            "the format is not supported" => Self::Unsupported,
            "the file cannot be read" => Self::Unreadable,
            "the corners are not a valid page" => Self::BadCorners,
            "a resource limit is not valid" => Self::BadLimit,
            other => return Err(anyhow!("unknown refusal reason {other:?}")),
        })
    }
}

#[given(expr = "the scanner accepts images of at most {int} pixels per side")]
const fn limit_side(world: &mut SafetyWorld, pixels: u32) {
    world.config.limits.max_dimension = pixels;
}

#[given(expr = "settings that allow images of {int} pixels per side")]
const fn settings_side(world: &mut SafetyWorld, pixels: u32) {
    world.config.limits.max_dimension = pixels;
}

#[given("a photo of a page that lies in perspective on a dark desk")]
fn page_in_perspective(world: &mut SafetyWorld) -> StepResult {
    world.photo = Some(page_photo()?);
    Ok(())
}

#[given("a photo of an empty surface")]
fn empty_surface(world: &mut SafetyWorld) -> StepResult {
    world.photo = Some(empty_surface_photo()?);
    Ok(())
}

#[given("a PNG file of a page that lies in perspective on a dark desk")]
fn png_file(world: &mut SafetyWorld) -> StepResult {
    world.file = encode(&page_photo()?.view(), EncodeFormat::Png)?;
    Ok(())
}

#[given("a file that contains only text")]
fn text_file(world: &mut SafetyWorld) {
    world.file = b"This is a note, not a photo.".to_vec();
}

#[given("the file is cut off after half of its bytes")]
fn cut_off(world: &mut SafetyWorld) {
    let half = world.file.len() / 2;
    world.file.truncate(half);
}

#[given("the user marks corners outside the photo")]
fn corners_outside(world: &mut SafetyWorld) {
    world.options.corners = Some(Quadrilateral::from_unordered([
        Point::new(-500.0, -500.0),
        Point::new(5000.0, -500.0),
        Point::new(5000.0, 5000.0),
        Point::new(-500.0, 5000.0),
    ]));
}

#[when("the scanner scans the photo")]
fn scan(world: &mut SafetyWorld) -> StepResult {
    let result = world
        .engine()?
        .scan(&world.photo()?.view(), &world.options)
        .map(drop);
    world.outcome = Some(result);
    Ok(())
}

#[when("the scanner opens the file")]
fn open_file(world: &mut SafetyWorld) -> StepResult {
    world.outcome = Some(world.engine()?.decode(&world.file).map(drop));
    Ok(())
}

#[when("the scanner starts")]
fn start(world: &mut SafetyWorld) {
    world.outcome = Some(ScannerEngine::new(world.config.clone()).map(drop));
}

#[then(expr = "the scanner refuses it because {reason}")]
fn refuses(world: &mut SafetyWorld, reason: Reason) -> StepResult {
    match world.outcome.as_ref().context("the scanner did nothing")? {
        Ok(()) => Err(anyhow!("the scanner accepted the input")),
        Err(err) => {
            ensure!(reason.matches(err), "refused for another reason: {err}");
            Ok(())
        }
    }
}

fn main() {
    if scanner_features::is_nextest_listing(std::env::args()) {
        return;
    }
    futures::executor::block_on(
        SafetyWorld::cucumber()
            .fail_on_skipped()
            .run_and_exit(concat!(env!("CARGO_MANIFEST_DIR"), "/features/safety")),
    );
}
