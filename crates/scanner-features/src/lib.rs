//! Shared fixtures for the Gherkin feature tests in `features/`.
//!
//! Each file in `tests/` runs the scenarios of one product area with
//! Cucumber. Run them with `cargo test -p scanner-features`.

use image::{Rgb, RgbImage};
use imageproc::drawing::{draw_filled_rect_mut, draw_polygon_mut};
use imageproc::point::Point as IPoint;
use imageproc::rect::Rect;
use scanner_engine::core::{ImageBuffer, PixelFormat, Point, Quadrilateral};

/// Result type of every step, so that steps use `?` and `ensure!` instead of panics.
pub type StepResult = anyhow::Result<()>;

/// Width of [`page_photo`] in pixels.
pub const PHOTO_WIDTH: u32 = 1600;
/// Height of [`page_photo`] in pixels.
pub const PHOTO_HEIGHT: u32 = 1800;

/// Page corners in [`page_photo`]: top-left, top-right, bottom-right, bottom-left.
const PAGE_CORNERS: [(i16, i16); 4] = [(260, 140), (1340, 220), (1300, 1660), (200, 1580)];

/// Corners of the page in [`page_photo`].
#[must_use]
pub fn page_corners() -> Quadrilateral {
    Quadrilateral::from_unordered(PAGE_CORNERS.map(|(x, y)| Point::new(x.into(), y.into())))
}

/// A white page with a dark bar, photographed in perspective on a dark desk.
///
/// # Errors
///
/// Returns an error if the buffer does not match its size, which is a fixture bug.
pub fn page_photo() -> anyhow::Result<ImageBuffer> {
    let mut img = RgbImage::from_pixel(PHOTO_WIDTH, PHOTO_HEIGHT, Rgb([50, 45, 40]));
    let polygon = PAGE_CORNERS.map(|(x, y)| IPoint::new(i32::from(x), i32::from(y)));
    draw_polygon_mut(&mut img, &polygon, Rgb([235, 232, 225]));
    draw_filled_rect_mut(
        &mut img,
        Rect::at(500, 700).of_size(500, 60),
        Rgb([20, 20, 20]),
    );
    Ok(ImageBuffer::try_new(
        PHOTO_WIDTH,
        PHOTO_HEIGHT,
        PixelFormat::Rgb8,
        img.into_raw(),
    )?)
}

/// Width of [`high_resolution_page_photo`] in pixels.
pub const HIGH_RES_WIDTH: u32 = 4000;
/// Height of [`high_resolution_page_photo`] in pixels.
pub const HIGH_RES_HEIGHT: u32 = 3000;

/// Page corners in [`high_resolution_page_photo`]: top-left, top-right, bottom-right, bottom-left.
const HIGH_RES_CORNERS: [(i16, i16); 4] = [(520, 350), (3560, 430), (3410, 2690), (390, 2570)];

/// Corners of the page in [`high_resolution_page_photo`].
#[must_use]
pub fn high_resolution_page_corners() -> Quadrilateral {
    Quadrilateral::from_unordered(HIGH_RES_CORNERS.map(|(x, y)| Point::new(x.into(), y.into())))
}

/// A 12 megapixel photo of a white page in perspective on a dark desk.
///
/// # Errors
///
/// Returns an error if the buffer does not match its size, which is a fixture bug.
pub fn high_resolution_page_photo() -> anyhow::Result<ImageBuffer> {
    let mut img = RgbImage::from_pixel(HIGH_RES_WIDTH, HIGH_RES_HEIGHT, Rgb([50, 45, 40]));
    let polygon = HIGH_RES_CORNERS.map(|(x, y)| IPoint::new(i32::from(x), i32::from(y)));
    draw_polygon_mut(&mut img, &polygon, Rgb([235, 232, 225]));
    Ok(ImageBuffer::try_new(
        HIGH_RES_WIDTH,
        HIGH_RES_HEIGHT,
        PixelFormat::Rgb8,
        img.into_raw(),
    )?)
}

/// Page corners in [`pale_desk_photo`]: top-left, top-right, bottom-right, bottom-left.
const PALE_DESK_CORNERS: [(i16, i16); 4] = [(560, 380), (1030, 410), (1000, 880), (530, 850)];

/// Corners of the page in [`pale_desk_photo`].
#[must_use]
pub fn pale_desk_page_corners() -> Quadrilateral {
    Quadrilateral::from_unordered(PALE_DESK_CORNERS.map(|(x, y)| Point::new(x.into(), y.into())))
}

/// A cool white page with text bars on a warm, pale desk.
///
/// The desk is only 6 gray levels darker than the page. A dark floor runs
/// along the top of the photo, so the desk edge and the photo border also
/// form a large quadrilateral.
///
/// # Errors
///
/// Returns an error if the buffer does not match its size, which is a fixture bug.
pub fn pale_desk_photo() -> anyhow::Result<ImageBuffer> {
    let (width, height) = (1600_u32, 1000_u32);
    let mut img = RgbImage::from_pixel(width, height, Rgb([200, 180, 165]));
    draw_filled_rect_mut(
        &mut img,
        Rect::at(0, 0).of_size(width, 220),
        Rgb([60, 60, 70]),
    );
    let polygon = PALE_DESK_CORNERS.map(|(x, y)| IPoint::new(i32::from(x), i32::from(y)));
    draw_polygon_mut(&mut img, &polygon, Rgb([190, 188, 200]));
    for top in (480..800).step_by(40) {
        draw_filled_rect_mut(
            &mut img,
            Rect::at(620, top).of_size(330, 12),
            Rgb([40, 40, 50]),
        );
    }
    Ok(ImageBuffer::try_new(
        width,
        height,
        PixelFormat::Rgb8,
        img.into_raw(),
    )?)
}

/// A plain gray surface with no document on it.
///
/// # Errors
///
/// Returns an error if the size is invalid, which is a fixture bug.
pub fn empty_surface_photo() -> anyhow::Result<ImageBuffer> {
    Ok(ImageBuffer::filled(800, 600, PixelFormat::Rgb8, 90)?)
}

/// Faint pencil hatching (2 px stripes, 3 gray levels apart) on gray paper
/// that gets brighter from left to right.
///
/// # Errors
///
/// Returns an error if the buffer does not match its size, which is a fixture bug.
pub fn faint_hatching_photo() -> anyhow::Result<ImageBuffer> {
    let (width, height) = (512_u32, 384_u32);
    let img = RgbImage::from_fn(width, height, |x, _| {
        let paper = u8::try_from(x / 16).unwrap_or(u8::MAX).saturating_add(130);
        let mark = if (x / 2) % 2 == 0 { 0 } else { 3 };
        Rgb([paper.saturating_sub(mark); 3])
    });
    Ok(ImageBuffer::try_new(
        width,
        height,
        PixelFormat::Rgb8,
        img.into_raw(),
    )?)
}

/// Returns `true` if `runner_args` show that cargo-nextest is listing tests.
///
/// Cucumber targets do not support `--list`; they exit early so that
/// `cargo nextest run --workspace` skips them.
pub fn is_nextest_listing(mut runner_args: impl Iterator<Item = String>) -> bool {
    runner_args.any(|arg| arg == "--list")
}
