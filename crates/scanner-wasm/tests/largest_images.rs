//! The largest images that the default limits accept (spec section 12.1), as WebAssembly.
//!
//! Runs the web app's photo path (decode, detect, scan with auto enhancement, JPEG encode,
//! thumbnail) on a 64 MP photo and on a photo with a 16,384 px side. Each step must give a
//! result or a `JsError`, never a trap. A counting allocator records the peak heap of each run,
//! and the linear memory size records what the module reserved; the test prints both.
//!
//! `mise run test-wasm` runs it on the single-threaded build, and `mise run test-wasm-threads`
//! on the threaded build, whose shared memory has a fixed 1 GiB maximum. This binary holds one
//! test, so the counters see only its allocations. On native targets this file is empty.
#![cfg(target_arch = "wasm32")]
// Clippy's test exemptions see `#[test]`, not `#[wasm_bindgen_test]`.
#![expect(
    clippy::unwrap_used,
    reason = "a failed unwrap fails the test with its message"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use js_sys::JSON;
use scanner_engine::core::num::{u32_to_usize, usize_to_f64};
use scanner_engine::core::{ImageBuffer, Limits, PixelFormat};
use scanner_testkit::synth::Scene;
use scanner_wasm::{RasterImage, Scanner};
use tsify::{Ts, Tsify};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::wasm_bindgen_test;

/// Bytes currently allocated.
static LIVE: AtomicUsize = AtomicUsize::new(0);
/// Highest value of [`LIVE`] since the last reset.
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// Forwards to the system allocator and counts live and peak bytes.
struct Counting;

fn grow(size: usize) {
    let live = LIVE.fetch_add(size, Ordering::Relaxed).wrapping_add(size);
    PEAK.fetch_max(live, Ordering::Relaxed);
}

// SAFETY: every method forwards to `System` with the caller's arguments unchanged, so `System`
// upholds the `GlobalAlloc` contract; the counters only observe sizes.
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
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller upholds `realloc`'s contract; `ptr` came from `System`.
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            grow(new_size);
        }
        new
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const MIB: f64 = 1024.0 * 1024.0;

/// Spec section 12.3: under 150 MB peak for vision processing of a 12 MP photo. The largest
/// photos must keep the same bytes per pixel.
const BUDGET_BYTES_PER_PIXEL: f64 = 150_000_000.0 / 12_000_000.0;

/// The threaded build's shared memory maximum (`--max-memory` in `mise.toml`).
const THREADED_MAX_MEMORY: usize = 1 << 30;

fn mib(bytes: usize) -> f64 {
    usize_to_f64(bytes) / MIB
}

/// Size of the linear memory; it never shrinks, so it is the high-water mark of the module.
fn memory_bytes() -> usize {
    core::arch::wasm32::memory_size::<0>().saturating_mul(65_536)
}

fn js(json: &str) -> JsValue {
    JSON::parse(json).unwrap()
}

/// A JS value as a typed argument of the bindings, which check it when they read it.
fn arg<T: Tsify>(value: JsValue) -> Ts<T> {
    Ts::new_unchecked(value)
}

/// A JPEG photo of a page that fills most of a `width` by `height` frame.
///
/// The scene is drawn at a tenth of the size and enlarged with nearest-neighbour sampling, so
/// that the test spends its time in the pipeline, not in the renderer.
fn photo_jpeg(scanner: &Scanner, width: u32, height: u32) -> Vec<u8> {
    let (small_w, small_h) = (width / 10, height / 10);
    let (w, h) = (f64::from(small_w), f64::from(small_h));
    let scene = Scene {
        name: "largest",
        width: small_w,
        height: small_h,
        corners: [
            (w * 0.12, h * 0.08),
            (w * 0.86, h * 0.1),
            (w * 0.9, h * 0.92),
            (w * 0.1, h * 0.9),
        ],
        shadow: 0.2,
        glare: None,
        seed: 11,
    };
    let small = scene.render().unwrap();
    let row_len = u32_to_usize(width).saturating_mul(3);
    let mut data = Vec::new();
    for source in small
        .data()
        .chunks_exact(u32_to_usize(small_w).saturating_mul(3))
    {
        let mut row: Vec<u8> = source
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|pixel| std::iter::repeat_n(pixel, 10))
            .flatten()
            .copied()
            .collect();
        // The sides need not be multiples of 10; the desk is dark, so pad with black.
        row.resize(row_len, 0);
        for _ in 0..10 {
            data.extend_from_slice(&row);
        }
    }
    data.resize(row_len.saturating_mul(u32_to_usize(height)), 0);
    let image = ImageBuffer::try_new(width, height, PixelFormat::Rgb8, data).unwrap();
    scanner
        .encode(
            &RasterImage::from(image),
            Some(arg(js(r#"{"type":"jpeg","quality":85}"#))),
        )
        .unwrap()
}

/// The web app's photo path. Returns the page size and JPEG size, or the error message.
fn process(scanner: &Scanner, jpeg: &[u8]) -> Result<(u32, u32, usize), String> {
    let error = |e: wasm_bindgen::JsError| format!("{:?}", JsValue::from(e));
    let photo = scanner.decode(jpeg).map_err(error)?;
    scanner.detect_photo(&photo).map_err(error)?;
    let output = scanner
        .scan(
            &photo,
            Some(arg(js(r#"{"rectify":{"aspect":{"type":"auto"},"interpolation":"bilinear"},"enhancement":{"mode":"auto","brightness":0,"contrast":0,"sharpen":0.5}}"#))),
        )
        .map_err(error)?;
    drop(photo);
    let page = output.take_image();
    let processed = scanner
        .encode(&page, Some(arg(js(r#"{"type":"jpeg","quality":85}"#))))
        .map_err(error)?;
    let thumb = scanner.thumbnail(&page, 320).map_err(error)?;
    scanner
        .encode(&thumb, Some(arg(js(r#"{"type":"jpeg","quality":70}"#))))
        .map_err(error)?;
    Ok((page.width(), page.height(), processed.len()))
}

#[wasm_bindgen_test]
fn largest_accepted_photos_finish_or_fail_with_an_error() {
    let scanner = Scanner::new(JsValue::UNDEFINED).unwrap();
    let side = Limits::DEFAULT_MAX_DIMENSION;
    let pixels = u32::try_from(Limits::DEFAULT_MAX_PIXELS).unwrap();
    // 8000 x 8000 is exactly 64 MP; 16,384 x 3,906 is the widest photo under 64 MP.
    for (width, height) in [(8000, 8000), (side, pixels / side)] {
        let jpeg = photo_jpeg(&scanner, width, height);
        let before = LIVE.load(Ordering::Relaxed);
        PEAK.store(before, Ordering::Relaxed);
        let result = process(&scanner, &jpeg);
        let peak = PEAK.load(Ordering::Relaxed).saturating_sub(before);
        wasm_bindgen_test::console_log!(
            "{width} x {height} ({:.1} MP), JPEG {:.1} MiB: {result:?}; peak heap {:.0} MiB, \
             linear memory {:.0} MiB",
            f64::from(width) * f64::from(height) / 1e6,
            mib(jpeg.len()),
            mib(peak),
            mib(memory_bytes()),
        );
        // A JsError is an accepted outcome; only a trap fails the test (it aborts the run).
        if let Ok((page_width, page_height, jpeg_bytes)) = result {
            assert!(page_width > 0 && page_height > 0 && jpeg_bytes > 0);
            let per_pixel = usize_to_f64(peak) / f64::from(width) / f64::from(height);
            assert!(
                per_pixel < BUDGET_BYTES_PER_PIXEL,
                "peak {per_pixel:.2} bytes per pixel exceeds the 150 MB / 12 MP budget"
            );
            // Room for the worker's loaded photo and the pool threads' stacks and scratch rows.
            assert!(
                peak < THREADED_MAX_MEMORY / 4 * 3,
                "peak {:.0} MiB leaves too little of the threaded build's 1 GiB",
                mib(peak)
            );
        }
    }
}
