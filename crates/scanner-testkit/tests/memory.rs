//! Memory regression: runs the whole scan pipeline many times and checks
//! that memory does not grow, with a counting global allocator.
//!
//! Each iteration decodes a JPEG photo, detects the page, rectifies and
//! enhances it, encodes the page and exports a PDF, then drops everything.
//! After a warm-up iteration, every iteration must end with the same live
//! heap and reach the same peak, within a small jitter of the thread pool.
//! The peak, per photo pixel, must also stay
//! within the specification's vision budget (section 12.3).
//!
//! This binary holds one test, so the counters see only its allocations.
// Clippy exempts `#[test]` functions, not the helpers that check output for them.
#![expect(clippy::unwrap_used, reason = "a failed unwrap fails the test")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use scanner_engine::ScannerEngine;
use scanner_engine::codecs::{EncodeFormat, encode};
use scanner_engine::core::num::usize_to_f64;
use scanner_engine::pdf::{PdfOptions, PdfPage};
use scanner_testkit::synth::{Glare, Scene};

/// Bytes currently allocated.
static LIVE: AtomicUsize = AtomicUsize::new(0);
/// Highest value of [`LIVE`] since the last [`reset_peak`].
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// Forwards to the system allocator and counts live and peak bytes.
struct Counting;

fn grow(size: usize) {
    let live = LIVE.fetch_add(size, Ordering::Relaxed).wrapping_add(size);
    PEAK.fetch_max(live, Ordering::Relaxed);
}

fn shrink(size: usize) {
    LIVE.fetch_sub(size, Ordering::Relaxed);
}

// SAFETY: every method forwards to `System` with the caller's arguments
// unchanged, so `System` upholds the `GlobalAlloc` contract; the counters
// only observe sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller upholds `alloc`'s contract for `layout`.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            grow(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller upholds `alloc_zeroed`'s contract for `layout`.
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            grow(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by this allocator, that is by `System`, with `layout`.
        unsafe { System.dealloc(ptr, layout) };
        shrink(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller upholds `realloc`'s contract; `ptr` came from `System`.
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            shrink(layout.size());
            grow(new_size);
        }
        new
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn reset_peak() {
    PEAK.store(LIVE.load(Ordering::Relaxed), Ordering::Relaxed);
}

/// Scan repetitions after the warm-up.
const ITERATIONS: usize = 6;

/// Largest difference between the peaks of two scans. With the `parallel`
/// feature, the rayon pool allocates its job queues while the scan runs, and
/// the timing of the workers changes those short allocations: under a high
/// CPU load, one scan peaked 496 bytes above the others. A leak still fails
/// the exact live-heap check.
const PEAK_JITTER_BYTES: usize = 16 * 1024;

/// Spec section 12.3: under 150 MB peak for vision processing of a 12 MP photo.
const BUDGET_BYTES_PER_PIXEL: f64 = 150_000_000.0 / 12_000_000.0;

/// A 0.7 MP photo: large enough that per-pixel buffers dominate fixed
/// overhead, small enough for an unoptimized test build.
const SCENE: Scene = Scene {
    name: "memory",
    width: 960,
    height: 720,
    corners: [
        (228.0, 78.0),
        (702.0, 117.0),
        (750.0, 660.0),
        (180.0, 630.0),
    ],
    shadow: 0.3,
    glare: Some(Glare {
        center: (540.0, 300.0),
        radius: 130.0,
        strength: 0.3,
    }),
    seed: 7,
};

/// One full scan; returns the PDF size so the work cannot be optimized away.
fn scan_once(engine: &ScannerEngine, jpeg: &[u8]) -> usize {
    let photo = engine.decode(jpeg).unwrap();
    let corners = engine
        .detect(&photo.view())
        .unwrap()
        .first()
        .unwrap()
        .corners;
    let options = scanner_engine::ScanOptions {
        corners: Some(corners),
        ..scanner_engine::ScanOptions::default()
    };
    let page = engine.scan(&photo.view(), &options).unwrap();
    let encoded = encode(&page.image.view(), EncodeFormat::default()).unwrap();
    let pdf = engine
        .export_pdf(&[PdfPage::Encoded(&encoded)], &PdfOptions::default())
        .unwrap();
    pdf.len()
}

#[test]
fn repeated_scans_do_not_grow_memory() {
    let engine = ScannerEngine::default();
    let photo = SCENE.render().unwrap();
    let jpeg = encode(&photo.view(), EncodeFormat::default()).unwrap();
    let pixels = usize_to_f64(photo.data().len()) / 3.0;
    drop(photo);

    // Warm-up: lets lazily built tables and the allocator settle.
    assert!(scan_once(&engine, &jpeg) > 0);

    let mut live_after = Vec::with_capacity(ITERATIONS);
    let mut peaks = Vec::with_capacity(ITERATIONS);
    for _ in 0..ITERATIONS {
        let before = LIVE.load(Ordering::Relaxed);
        reset_peak();
        assert!(scan_once(&engine, &jpeg) > 0);
        peaks.push(PEAK.load(Ordering::Relaxed).saturating_sub(before));
        live_after.push(LIVE.load(Ordering::Relaxed));
    }

    let first_live = live_after.first().copied().unwrap();
    assert!(
        live_after.iter().all(|&live| live == first_live),
        "live heap after each scan changed: {live_after:?}"
    );
    let first_peak = peaks.first().copied().unwrap();
    let max_peak = peaks.iter().copied().max().unwrap();
    let min_peak = peaks.iter().copied().min().unwrap();
    assert!(
        max_peak - min_peak <= PEAK_JITTER_BYTES,
        "peak per scan changed: {peaks:?}"
    );
    let per_pixel = usize_to_f64(max_peak) / pixels;
    println!(
        "peak {max_peak} bytes per scan (first {first_peak}), {per_pixel:.2} bytes per photo pixel \
         (budget {BUDGET_BYTES_PER_PIXEL:.2})"
    );
    assert!(
        per_pixel < BUDGET_BYTES_PER_PIXEL,
        "peak {per_pixel:.2} bytes per pixel exceeds the 150 MB / 12 MP budget"
    );
}
