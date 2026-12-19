//! Curved book page correction on synthetic photos.
//!
//! A grid printed on a curved page (`scanner_testkit::curved`) is rectified
//! with the plain homography and with the curved-page model. The measures
//! are the largest deviation of a horizontal grid line from a straight line
//! (pixels) and the largest position error of a vertical grid line
//! (fraction of the page width). Flat pages must come out as before.
//!
//! A page that fills the photo shows no top or bottom edge; its curve comes
//! from the text lines. It is printed with thin rules that are measured the
//! same way.

use proptest::prelude::*;
use scanner_engine::ScannerEngine;
use scanner_engine::core::{ImageBuffer, Quadrilateral};
use scanner_engine::geometry::{AUTO_CURVATURE, Dewarp, DewarpReport, RectifyOptions};
use scanner_testkit::curved::{
    CurvedScene, GRID_COLUMNS, GRID_ROWS, curved_scenes, filled_frame_scenes, grid_positions,
    ruled_column_error, ruled_line_bend,
};
use scanner_testkit::metrics::{column_position_error, line_deviation, psnr};
use scanner_testkit::synth::scenes;

/// Line straightness and column position error of a rectified grid page.
#[derive(Debug, Clone, Copy)]
struct GridMeasure {
    bend_px: f64,
    column_error: f64,
}

fn measure(page: &ImageBuffer) -> Option<GridMeasure> {
    let rows = grid_positions(GRID_ROWS);
    let pitch = rows.get(1)? - rows.first()?;
    // Stay inside the outer grid columns.
    let bend_px = line_deviation(&page.view(), &rows, pitch, (0.12, 0.88))?;
    let column_error =
        column_position_error(&page.view(), &grid_positions(GRID_COLUMNS), (0.12, 0.88))?;
    Some(GridMeasure {
        bend_px,
        column_error,
    })
}

fn rectify(scene: &CurvedScene, dewarp: Dewarp) -> Option<(ImageBuffer, DewarpReport)> {
    let photo = scene.render().ok()?;
    let corners = scene.quadrilateral().ok()?;
    ScannerEngine::default()
        .rectify_page(&photo.view(), &corners, &RectifyOptions::default(), dewarp)
        .ok()
}

/// The grid scenes: the standard one, and a mirrored book (spine on the
/// right) seen from a lower, more oblique camera.
const fn grid_scenes() -> [CurvedScene; 2] {
    let [standard, _] = curved_scenes();
    [
        standard,
        CurvedScene {
            name: "curved-grid-oblique",
            spine_right: true,
            lift: 16.0,
            camera: [40.0, 190.0, 300.0],
            target: [75.0, 110.0, 0.0],
            ..standard
        },
    ]
}

#[test]
fn correction_straightens_the_lines_and_evens_the_columns() {
    for scene in grid_scenes() {
        let (flat, off) = rectify(&scene, Dewarp::Off).unwrap();
        let (fixed, on) = rectify(&scene, Dewarp::On).unwrap();
        let before = measure(&flat).unwrap();
        let after = measure(&fixed).unwrap();
        println!(
            "{}: bend {:.2} px -> {:.2} px, column error {:.2}% -> {:.2}%, curvature {:.3}",
            scene.name,
            before.bend_px,
            after.bend_px,
            before.column_error * 100.0,
            after.column_error * 100.0,
            on.curvature
        );
        assert!(!off.applied && on.applied, "{}", scene.name);
        assert!(before.bend_px > 3.0, "{}: {before:?}", scene.name);
        assert!(after.bend_px < 1.0, "{}: {after:?}", scene.name);
        assert!(before.column_error > 0.03, "{}: {before:?}", scene.name);
        assert!(after.column_error < 0.012, "{}: {after:?}", scene.name);
    }
}

#[test]
fn corrected_page_has_the_unrolled_aspect() {
    let scene = curved_scenes()[0];
    let (page, _) = rectify(&scene, Dewarp::On).unwrap();
    let aspect = f64::from(page.width()) / f64::from(page.height());
    let truth = scene.page_aspect();
    assert!((aspect / truth - 1.0).abs() < 0.02, "{aspect} vs {truth}");
}

#[test]
fn automatic_correction_finds_the_curved_pages() {
    for scene in curved_scenes() {
        let (_, report) = rectify(&scene, Dewarp::Auto).unwrap();
        assert!(report.applied, "{}: {report:?}", scene.name);
        assert!(report.curvature > 3.0 * AUTO_CURVATURE, "{report:?}");
    }
}

/// Rule straightness and column position error of a rectified ruled page.
fn measure_ruled(page: &ImageBuffer, scene: &CurvedScene) -> Option<GridMeasure> {
    Some(GridMeasure {
        bend_px: ruled_line_bend(&page.view())?,
        column_error: ruled_column_error(&page.view(), scene)?,
    })
}

fn rectify_filled(scene: &CurvedScene, dewarp: Dewarp) -> Option<(ImageBuffer, DewarpReport)> {
    let photo = scene.render().ok()?;
    let corners = Quadrilateral::full_frame(
        f32::from(u16::try_from(scene.width).ok()?),
        f32::from(u16::try_from(scene.height).ok()?),
    );
    ScannerEngine::default()
        .rectify_page(&photo.view(), &corners, &RectifyOptions::default(), dewarp)
        .ok()
}

#[test]
fn text_lines_straighten_a_page_that_fills_the_photo() {
    let [scene, _] = filled_frame_scenes();
    let (flat, off) = rectify_filled(&scene, Dewarp::Off).unwrap();
    let (fixed, on) = rectify_filled(&scene, Dewarp::On).unwrap();
    let before = measure_ruled(&flat, &scene).unwrap();
    let after = measure_ruled(&fixed, &scene).unwrap();
    println!(
        "{}: bend {:.2} px -> {:.2} px, column error {:.2}% -> {:.2}%, curvature {:.3}",
        scene.name,
        before.bend_px,
        after.bend_px,
        before.column_error * 100.0,
        after.column_error * 100.0,
        on.curvature
    );
    assert!(!off.applied && on.applied, "{on:?}");
    assert!(before.bend_px > 5.0, "{before:?}");
    assert!(after.bend_px < 1.5, "{after:?}");
    assert!(after.column_error < 0.015, "{after:?}");
    assert!(
        after.column_error < before.column_error,
        "{before:?} {after:?}"
    );
}

#[test]
fn text_lines_of_a_flat_page_are_left_alone() {
    let [curved, flat] = filled_frame_scenes();
    let (_, report) = rectify_filled(&curved, Dewarp::Auto).unwrap();
    assert!(report.applied, "{report:?}");
    assert!(report.curvature > 3.0 * AUTO_CURVATURE, "{report:?}");
    let (plain, _) = rectify_filled(&flat, Dewarp::Off).unwrap();
    let (auto, report) = rectify_filled(&flat, Dewarp::Auto).unwrap();
    println!("{}: curvature {:.4}", flat.name, report.curvature);
    assert!(!report.applied, "{report:?}");
    assert!(report.curvature < AUTO_CURVATURE / 2.0, "{report:?}");
    assert_eq!(auto, plain);
}

proptest! {
    // Integration tests have no lib.rs next to them for a regressions file.
    #![proptest_config(ProptestConfig {
        cases: 12,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// A flat page, wherever its corners are, is left to the homography by
    /// `Auto`, and `On` changes it only by resampling noise.
    #[test]
    fn flat_pages_are_unchanged(
        jitter in proptest::array::uniform8(-25.0f64..25.0),
        which in 0_usize..3,
    ) {
        let mut scene = scenes()[which];
        let [a, b, c, d, e, f, g, h] = jitter;
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = scene.corners;
        scene.corners = [(x0 + a, y0 + b), (x1 + c, y1 + d), (x2 + e, y2 + f), (x3 + g, y3 + h)];
        let photo = scene.render().unwrap();
        let corners = scene.quadrilateral();
        let engine = ScannerEngine::default();
        let options = RectifyOptions::default();
        let run = |dewarp| engine.rectify_page(&photo.view(), &corners, &options, dewarp).unwrap();
        let (plain, _) = run(Dewarp::Off);
        let (auto, auto_report) = run(Dewarp::Auto);
        prop_assert!(!auto_report.applied, "{auto_report:?}");
        prop_assert!(auto_report.curvature < AUTO_CURVATURE / 3.0, "{auto_report:?}");
        prop_assert_eq!(&auto, &plain);
        let (on, on_report) = run(Dewarp::On);
        prop_assert!(on_report.applied);
        prop_assert_eq!((on.width(), on.height()), (plain.width(), plain.height()));
        let similarity = psnr(&on.view(), &plain.view()).unwrap();
        prop_assert!(similarity > 30.0, "PSNR {similarity} dB");
    }
}
