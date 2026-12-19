//! Runs the scenarios in `features/scanning`.
#![expect(
    clippy::needless_pass_by_ref_mut,
    reason = "cucumber passes the World to every step as `&mut`"
)]

use std::str::FromStr;

use anyhow::{Context as _, anyhow, ensure};
use cucumber::{Parameter, World as _, given, then, when};
use scanner_engine::core::{ENGINE_VERSION, ImageBuffer, ImageView, PixelFormat, Quadrilateral};
use scanner_engine::enhance::{ClaheParams, EnhanceMode, EnhancementOptions};
use scanner_engine::geometry::{Dewarp, PageAspect, Rotation};
use scanner_engine::{ScanOptions, ScannedPage, ScannerEngine};
use scanner_features::{StepResult, empty_surface_photo, faint_hatching_photo, page_photo};
use scanner_testkit::curved::{
    CurvedScene, GRID_COLUMNS, GRID_ROWS, Pattern, curved_scenes, filled_frame_scenes,
    grid_positions, ruled_column_error, ruled_line_bend,
};
use scanner_testkit::metrics::{column_position_error, line_deviation};

#[derive(Debug, Default, cucumber::World)]
struct ScanningWorld {
    engine: ScannerEngine,
    photo: Option<ImageBuffer>,
    /// The curved page in the photo, if it is one.
    curved: Option<CurvedScene>,
    options: ScanOptions,
    page: Option<ScannedPage>,
}

impl ScanningWorld {
    fn page(&self) -> anyhow::Result<&ScannedPage> {
        self.page.as_ref().context("the photo was not scanned")
    }
}

/// A paper shape the user can select for the flattened page.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(name = "paper", regex = "A4|A3|US Letter|US Legal|business card")]
struct PaperShape(PageAspect);

impl FromStr for PaperShape {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        Ok(Self(match s {
            "A4" => PageAspect::A4,
            "A3" => PageAspect::A3,
            "US Letter" => PageAspect::UsLetter,
            "US Legal" => PageAspect::UsLegal,
            "business card" => PageAspect::BusinessCard,
            other => return Err(anyhow!("unknown paper shape {other:?}")),
        }))
    }
}

/// An enhancement preset, as the user names it.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(name = "mode", regex = "original|auto|grayscale|black and white")]
struct Mode(EnhanceMode);

impl FromStr for Mode {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        Ok(Self(match s {
            "original" => EnhanceMode::Original,
            "auto" => EnhanceMode::Auto,
            "grayscale" => EnhanceMode::Grayscale,
            "black and white" => EnhanceMode::BlackAndWhite,
            other => return Err(anyhow!("unknown enhancement {other:?}")),
        }))
    }
}

/// The color type of a page image.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(name = "colors", regex = "color|grayscale")]
struct Colors(PixelFormat);

impl FromStr for Colors {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        Ok(Self(match s {
            "color" => PixelFormat::Rgb8,
            "grayscale" => PixelFormat::Gray8,
            other => return Err(anyhow!("unknown color type {other:?}")),
        }))
    }
}

#[given("a photo of a page that lies in perspective on a dark desk")]
fn page_in_perspective(world: &mut ScanningWorld) -> StepResult {
    world.photo = Some(page_photo()?);
    Ok(())
}

/// What is printed on a curved book page.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(name = "printing", regex = "a grid|text")]
struct Printing(Pattern);

impl FromStr for Printing {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        Ok(Self(match s {
            "a grid" => Pattern::Grid,
            "text" => Pattern::Text,
            other => return Err(anyhow!("unknown printing {other:?}")),
        }))
    }
}

/// When to correct a curved page, as the user names it.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(name = "dewarp", regex = "on|off|to automatic")]
struct DewarpChoice(Dewarp);

impl FromStr for DewarpChoice {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        Ok(Self(match s {
            "on" => Dewarp::On,
            "off" => Dewarp::Off,
            "to automatic" => Dewarp::Auto,
            other => return Err(anyhow!("unknown curved page setting {other:?}")),
        }))
    }
}

#[given(expr = "a photo of a curved book page printed with {printing}")]
fn curved_page(world: &mut ScanningWorld, printing: Printing) -> StepResult {
    let scene = curved_scenes()
        .into_iter()
        .find(|s| s.pattern == printing.0)
        .context("no curved scene has this printing")?;
    world.photo = Some(scene.render()?);
    world.curved = Some(scene);
    Ok(())
}

/// The shape of a book page that fills the photo.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(name = "bend", regex = "curved|flat")]
struct Bend(bool);

impl FromStr for Bend {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        match s {
            "curved" => Ok(Self(true)),
            "flat" => Ok(Self(false)),
            other => Err(anyhow!("unknown page shape {other:?}")),
        }
    }
}

#[given(expr = "a photo of a {bend} book page that fills the photo")]
fn filled_page(world: &mut ScanningWorld, bend: Bend) -> StepResult {
    let [curved, flat] = filled_frame_scenes();
    let scene = if bend.0 { curved } else { flat };
    world.photo = Some(scene.render()?);
    world.curved = Some(scene);
    Ok(())
}

#[given("the user marks the page corners")]
fn mark_page_corners(world: &mut ScanningWorld) -> StepResult {
    let scene = world.curved.context("the photo is not of a curved page")?;
    world.options.corners = Some(scene.quadrilateral()?);
    Ok(())
}

#[given(expr = "the user turns curved page correction {dewarp}")]
#[given(expr = "the user sets curved page correction {dewarp}")]
const fn choose_dewarp(world: &mut ScanningWorld, choice: DewarpChoice) {
    world.options.dewarp = choice.0;
}

#[given("a photo of an empty surface")]
fn empty_surface(world: &mut ScanningWorld) -> StepResult {
    world.photo = Some(empty_surface_photo()?);
    Ok(())
}

#[given("a photo of faint pencil hatching on unevenly lit gray paper")]
fn faint_hatching(world: &mut ScanningWorld) -> StepResult {
    world.photo = Some(faint_hatching_photo()?);
    Ok(())
}

#[given(expr = "the user selects the {paper} page shape")]
const fn select_paper(world: &mut ScanningWorld, paper: PaperShape) {
    world.options.rectify.aspect = paper.0;
}

#[given(expr = "the user turns the page {int} degrees clockwise")]
fn turn(world: &mut ScanningWorld, degrees: i32) -> StepResult {
    world.options.rotation =
        Rotation::from_degrees(degrees).context("the turn is not a multiple of 90 degrees")?;
    Ok(())
}

#[given("the user marks the whole photo as the page")]
fn mark_whole_photo(world: &mut ScanningWorld) -> StepResult {
    let photo = world.photo.as_ref().context("no photo was given")?;
    world.options.corners = Some(Quadrilateral::full_frame(
        f32::from(u16::try_from(photo.width())?),
        f32::from(u16::try_from(photo.height())?),
    ));
    Ok(())
}

#[given(expr = "the user selects the {mode} enhancement")]
const fn select_mode(world: &mut ScanningWorld, mode: Mode) {
    world.options.enhancement = EnhancementOptions::new(mode.0);
}

#[given("the user turns on local contrast enhancement")]
fn turn_on_clahe(world: &mut ScanningWorld) {
    world.options.enhancement.clahe = Some(ClaheParams::default());
}

#[when("the scanner scans the photo")]
fn scan(world: &mut ScanningWorld) -> StepResult {
    let photo = world.photo.as_ref().context("no photo was given")?;
    world.page = Some(world.engine.scan(&photo.view(), &world.options)?);
    Ok(())
}

#[then(
    expr = "the page is between {int} and {int} pixels wide and between {int} and {int} pixels high"
)]
fn size_between(
    world: &mut ScanningWorld,
    min_w: u32,
    max_w: u32,
    min_h: u32,
    max_h: u32,
) -> StepResult {
    let (w, h) = (world.page()?.image.width(), world.page()?.image.height());
    ensure!(
        (min_w..=max_w).contains(&w) && (min_h..=max_h).contains(&h),
        "the page is {w}x{h}"
    );
    Ok(())
}

#[then(expr = "the page is {int} pixels wide and {int} pixels high")]
fn exact_size(world: &mut ScanningWorld, width: u32, height: u32) -> StepResult {
    let image = &world.page()?.image;
    ensure!(
        (image.width(), image.height()) == (width, height),
        "the page is {}x{}",
        image.width(),
        image.height()
    );
    Ok(())
}

#[then("the page area away from the text is near white")]
fn near_white(world: &mut ScanningWorld) -> StepResult {
    let view = world.page()?.image.view();
    // The top fifth of the page has no text.
    let pixel = view
        .pixel(view.width() / 2, view.height() / 5)
        .context("the sample point is outside the page")?;
    ensure!(pixel.iter().all(|&v| v > 230), "the paper is {pixel:?}");
    Ok(())
}

#[then(expr = "the page width to height ratio is {int}:{int}")]
fn ratio(world: &mut ScanningWorld, width: u32, height: u32) -> StepResult {
    let image = &world.page()?.image;
    let got = f64::from(image.width()) / f64::from(image.height());
    let want = f64::from(width) / f64::from(height);
    ensure!(
        (got / want - 1.0).abs() < 0.01,
        "the ratio is {got:.4}, not {want:.4}"
    );
    Ok(())
}

/// Whether the scanner corrected a curved page, as a step states it.
#[derive(Debug, Clone, Copy, Parameter)]
#[param(name = "corrected", regex = "corrected|did not correct")]
struct Corrected(bool);

impl FromStr for Corrected {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        match s {
            "corrected" => Ok(Self(true)),
            "did not correct" => Ok(Self(false)),
            other => Err(anyhow!("unknown outcome {other:?}")),
        }
    }
}

#[then(expr = "the scanner reports that it {corrected} a curved page")]
fn reports_dewarp(world: &mut ScanningWorld, corrected: Corrected) -> StepResult {
    let report = world.page()?.dewarp;
    ensure!(
        report.applied == corrected.0,
        "the scanner reported {report:?}"
    );
    Ok(())
}

/// Largest deviation of a horizontal grid line from a straight line, in pixels.
fn grid_bend(world: &ScanningWorld) -> anyhow::Result<f64> {
    let rows = grid_positions(GRID_ROWS);
    let pitch = rows
        .get(1)
        .zip(rows.first())
        .map(|(b, a)| b - a)
        .context("no rows")?;
    line_deviation(&world.page()?.image.view(), &rows, pitch, (0.12, 0.88))
        .context("a grid line was not found on the page")
}

#[then(expr = "the grid lines on the page are straight within {float} pixel(s)")]
fn grid_straight(world: &mut ScanningWorld, pixels: f64) -> StepResult {
    let bend = grid_bend(world)?;
    ensure!(bend <= pixels, "a grid line bends by {bend:.2} pixels");
    Ok(())
}

#[then(expr = "the grid lines on the page bend by more than {float} pixels")]
fn grid_bent(world: &mut ScanningWorld, pixels: f64) -> StepResult {
    let bend = grid_bend(world)?;
    ensure!(
        bend > pixels,
        "the grid lines bend by only {bend:.2} pixels"
    );
    Ok(())
}

#[then(expr = "the grid columns are within {float}% of the page width of their true places")]
fn grid_columns(world: &mut ScanningWorld, percent: f64) -> StepResult {
    let error = column_position_error(
        &world.page()?.image.view(),
        &grid_positions(GRID_COLUMNS),
        (0.12, 0.88),
    )
    .context("the grid columns were not found on the page")?;
    ensure!(
        error * 100.0 <= percent,
        "a grid column is {:.2}% of the width away",
        error * 100.0
    );
    Ok(())
}

/// Largest deviation of a horizontal rule from a straight line, in pixels.
fn ruled_bend(world: &ScanningWorld) -> anyhow::Result<f64> {
    ruled_line_bend(&world.page()?.image.view()).context("the ruled lines were not found")
}

#[then(expr = "the ruled lines on the page are straight within {float} pixel(s)")]
fn ruled_straight(world: &mut ScanningWorld, pixels: f64) -> StepResult {
    let bend = ruled_bend(world)?;
    ensure!(bend <= pixels, "a ruled line bends by {bend:.2} pixels");
    Ok(())
}

#[then(expr = "the ruled lines on the page bend by more than {float} pixels")]
fn ruled_bent(world: &mut ScanningWorld, pixels: f64) -> StepResult {
    let bend = ruled_bend(world)?;
    ensure!(
        bend > pixels,
        "the ruled lines bend by only {bend:.2} pixels"
    );
    Ok(())
}

#[then(expr = "the ruled columns are within {float}% of the page width of their true places")]
fn ruled_columns(world: &mut ScanningWorld, percent: f64) -> StepResult {
    let scene = world.curved.context("the photo is not of a curved page")?;
    let error = ruled_column_error(&world.page()?.image.view(), &scene)
        .context("the ruled columns were not found on the page")?;
    ensure!(
        error * 100.0 <= percent,
        "a ruled column is {:.2}% of the width away",
        error * 100.0
    );
    Ok(())
}

#[then("the page is the same as with curved page correction off")]
fn same_as_without_dewarp(world: &mut ScanningWorld) -> StepResult {
    let photo = world.photo.as_ref().context("no photo was given")?;
    let options = ScanOptions {
        dewarp: Dewarp::Off,
        ..world.options
    };
    let plain = world.engine.scan(&photo.view(), &options)?;
    ensure!(
        world.page()?.image == plain.image,
        "the page differs from the scan without correction"
    );
    Ok(())
}

#[then(expr = "the page is in {colors}")]
fn color_type(world: &mut ScanningWorld, colors: Colors) -> StepResult {
    let format = world.page()?.image.format();
    ensure!(format == colors.0, "the page is {format:?}");
    Ok(())
}

#[then("every pixel of the page is black or white")]
fn binary(world: &mut ScanningWorld) -> StepResult {
    let view = world.page()?.image.view();
    for row in view.rows() {
        ensure!(row.iter().all(|&v| v == 0 || v == 255), "a pixel is gray");
    }
    Ok(())
}

/// Mean absolute difference between horizontally neighbouring gray levels.
fn local_contrast(image: &ImageView<'_>) -> f64 {
    let gray = image.to_gray();
    let (mut sum, mut count) = (0_u64, 0_u32);
    for row in gray.view().rows() {
        for pair in row.windows(2) {
            if let [a, b] = *pair {
                sum = sum.saturating_add(u64::from(a.abs_diff(b)));
                count = count.saturating_add(1);
            }
        }
    }
    f64::from(u32::try_from(sum).unwrap_or(u32::MAX)) / f64::from(count.max(1))
}

#[then("the page has at least twice the local contrast of the photo")]
fn more_local_contrast(world: &mut ScanningWorld) -> StepResult {
    let photo = world.photo.as_ref().context("no photo was given")?;
    let before = local_contrast(&photo.view());
    let after = local_contrast(&world.page()?.image.view());
    ensure!(
        after >= 2.0 * before,
        "local contrast went from {before:.2} to {after:.2}"
    );
    Ok(())
}

#[then("the page is the same as the photo")]
fn same_as_photo(world: &mut ScanningWorld) -> StepResult {
    let photo = world.photo.as_ref().context("no photo was given")?;
    ensure!(
        world.page()?.image == *photo,
        "the page differs from the photo"
    );
    Ok(())
}

#[then("the page records the corners, the turn, the enhancement and the engine version")]
fn records_parameters(world: &mut ScanningWorld) -> StepResult {
    let page = world.page()?;
    let options = &world.options;
    let detected = world
        .engine
        .detect_photo(&world.photo.as_ref().context("no photo was given")?.view())?;
    let best = detected.first().context("no document was found")?;
    ensure!(page.corners == best.corners, "corners: {:?}", page.corners);
    ensure!(
        page.rotation == options.rotation,
        "turn: {:?}",
        page.rotation
    );
    ensure!(
        page.enhancement == options.enhancement,
        "enhancement: {:?}",
        page.enhancement
    );
    ensure!(
        page.engine_version == ENGINE_VERSION,
        "version: {}",
        page.engine_version
    );
    Ok(())
}

fn main() {
    if scanner_features::is_nextest_listing(std::env::args()) {
        return;
    }
    futures::executor::block_on(
        ScanningWorld::cucumber()
            .fail_on_skipped()
            .run_and_exit(concat!(env!("CARGO_MANIFEST_DIR"), "/features/scanning")),
    );
}
