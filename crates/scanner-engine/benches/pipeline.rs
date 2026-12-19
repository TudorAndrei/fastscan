//! Pipeline benchmarks against the specification's latency targets.
//!
//! Inputs are synthetic: a light page in perspective on a dark desk.
//! Contract: native release build, one thread, inputs built once outside
//! the timed loop. Targets (spec 12.2): detection < 33 ms at 640x480,
//! quality < 15 ms, 12 MP rectification < 500 ms, 12 MP enhancement < 750 ms.
//! `detect_photo_12mp` (detection plus full-resolution corner refinement)
//! has no spec target. `rectify_book_12mp_{off,on}` rectify a curved book
//! page in a 12 MP photo (about 5 MP of page) without and with curved page
//! correction; the difference is the cost of the edge search and fit.
//! `rectify_filled_12mp_{off,on}` do the same for a curved page that fills
//! a 3000 x 4000 photo, so the curve comes from the text lines.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use imageproc::drawing::draw_polygon_mut;
use imageproc::point::Point;
use scanner_core::{ImageBuffer, ImageDefect, PixelFormat, Quadrilateral};
use scanner_engine::ScannerEngine;
use scanner_engine::enhance::EnhancementOptions;
use scanner_engine::geometry::{Dewarp, RectifyOptions};
use scanner_testkit::curved::{CurvedScene, curved_scenes, filled_frame_scenes};

fn page_corners(w: u32, h: u32) -> [Point<i32>; 4] {
    let (w, h) = (i32::try_from(w).unwrap_or(0), i32::try_from(h).unwrap_or(0));
    [
        Point::new(w / 8, h / 10),
        Point::new(w.saturating_sub(w / 7), h / 8),
        Point::new(w.saturating_sub(w / 10), h.saturating_sub(h / 9)),
        Point::new(w / 12, h.saturating_sub(h / 10)),
    ]
}

fn live_frame() -> Result<ImageBuffer, ImageDefect> {
    let mut img = RgbaImage::from_pixel(640, 480, Rgba([50, 45, 40, 255]));
    draw_polygon_mut(
        &mut img,
        &page_corners(640, 480),
        Rgba([235, 232, 225, 255]),
    );
    ImageBuffer::try_new(640, 480, PixelFormat::Rgba8, img.into_raw())
}

fn photo_12mp() -> Result<ImageBuffer, ImageDefect> {
    let (w, h) = (4000, 3000);
    let mut img = RgbImage::from_pixel(w, h, Rgb([50, 45, 40]));
    draw_polygon_mut(&mut img, &page_corners(w, h), Rgb([235, 232, 225]));
    ImageBuffer::try_new(w, h, PixelFormat::Rgb8, img.into_raw())
}

/// A curved book page that fills most of a 4000 x 3000 photo.
const fn book_12mp() -> CurvedScene {
    let [_, text] = curved_scenes();
    CurvedScene {
        width: 4000,
        height: 3000,
        camera: [70.0, 115.0, 250.0],
        target: [70.0, 105.0, 0.0],
        ..text
    }
}

/// A curved book page that fills a 3000 x 4000 photo.
const fn filled_12mp() -> CurvedScene {
    let [curved, _] = filled_frame_scenes();
    CurvedScene {
        width: 3000,
        height: 4000,
        ..curved
    }
}

fn benches(c: &mut Criterion) {
    let engine = ScannerEngine::default();
    let (Ok(frame), Ok(photo)) = (live_frame(), photo_12mp()) else {
        return;
    };
    // The full frame gives exactly 12 MP of output.
    let quad = Quadrilateral::full_frame(4000.0, 3000.0);
    let flat = engine.rectify(&photo.view(), &quad, &RectifyOptions::default());
    let Ok(flat) = flat else {
        return;
    };
    let book = book_12mp();
    let (Ok(book_photo), Ok(book_corners)) = (book.render(), book.quadrilateral()) else {
        return;
    };
    let book_page = |dewarp| {
        engine.rectify_page(
            black_box(&book_photo.view()),
            &book_corners,
            &RectifyOptions::default(),
            dewarp,
        )
    };
    let filled = filled_12mp();
    let Ok(filled_photo) = filled.render() else {
        return;
    };
    let filled_corners = Quadrilateral::full_frame(3000.0, 4000.0);
    let filled_page = |dewarp| {
        engine.rectify_page(
            black_box(&filled_photo.view()),
            &filled_corners,
            &RectifyOptions::default(),
            dewarp,
        )
    };

    c.bench_function("detect_640x480", |b| {
        b.iter(|| engine.detect(black_box(&frame.view())));
    });
    c.bench_function("quality_640x480", |b| {
        b.iter(|| engine.assess_quality(black_box(&frame.view())));
    });
    let mut slow = c.benchmark_group("12mp");
    slow.sample_size(10);
    slow.bench_function("detect_photo_12mp", |b| {
        b.iter(|| engine.detect_photo(black_box(&photo.view())));
    });
    slow.bench_function("rectify_12mp", |b| {
        b.iter(|| engine.rectify(black_box(&photo.view()), &quad, &RectifyOptions::default()));
    });
    slow.bench_function("rectify_book_12mp_off", |b| {
        b.iter(|| book_page(Dewarp::Off));
    });
    slow.bench_function("rectify_book_12mp_on", |b| {
        b.iter(|| book_page(Dewarp::On));
    });
    slow.bench_function("rectify_filled_12mp_off", |b| {
        b.iter(|| filled_page(Dewarp::Off));
    });
    slow.bench_function("rectify_filled_12mp_on", |b| {
        b.iter(|| filled_page(Dewarp::On));
    });
    slow.bench_function("enhance_auto_12mp", |b| {
        b.iter(|| engine.enhance(black_box(&flat.view()), &EnhancementOptions::default()));
    });
    slow.finish();
}

criterion_group!(pipeline, benches);
criterion_main!(pipeline);
