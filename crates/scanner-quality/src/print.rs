//! Detect print that disappears when the preview shrinks to 128 pixels.

use scanner_core::num::u32_to_usize;
use scanner_core::{ImageView, ScannerError};
use scanner_vision::downscale_gray;

/// A stroke must be darker than the paper two pixels away on both sides.
/// Check both axes so a book can face either way. A textured surface usually
/// has as many bright ridges as dark strokes. Reject it, isolated marks, and
/// lines that run in only one direction.
#[expect(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "The 640 x 640 bound keeps counts and products in usize. The two-pixel inset keeps each neighbour in the image and the tile indices below 16."
)]
pub fn fine_print(image: &ImageView<'_>) -> Result<bool, ScannerError> {
    const CONTRAST: u8 = 25;
    const GRID: usize = 4;
    let gray = downscale_gray(image, 640)?.image;
    let (w, h) = (u32_to_usize(gray.width()), u32_to_usize(gray.height()));
    if w < 64 || h < 64 {
        return Ok(false);
    }
    let pixels = gray.as_raw();
    let mut dark = 0;
    let mut bright = 0;
    let mut across = 0;
    let mut down = 0;
    let mut counts = [0_usize; GRID * GRID];
    // The longest side is at most 640. Leave two pixels on all four sides.
    for y in 2..h - 2 {
        let row = y * w;
        let tile_row = y * GRID / h * GRID;
        for x in 2..w - 2 {
            let i = row + x;
            let value = pixels[i];
            let (left, right) = (pixels[i - 2], pixels[i + 2]);
            let (top, bottom) = (pixels[i - 2 * w], pixels[i + 2 * w]);
            let horizontal = left.min(right);
            let vertical = top.min(bottom);
            if horizontal.max(vertical) >= 105 {
                let dx = horizontal.saturating_sub(value) >= CONTRAST;
                let dy = vertical.saturating_sub(value) >= CONTRAST;
                if dx || dy {
                    counts[tile_row + x * GRID / w] += 1;
                    dark += 1;
                    across += usize::from(dx);
                    down += usize::from(dy);
                }
            }
            bright +=
                usize::from(value.saturating_sub(left.max(right).min(top.max(bottom))) >= CONTRAST);
        }
    }
    let area = w * h;
    let occupied = counts
        .iter()
        .filter(|&&n| n * 100 * GRID * GRID >= area)
        .count();
    // Require at least 0.8% ink, 50% more dark strokes than light ridges,
    // and ink in at least a quarter of the grid.
    Ok(dark * 125 >= area
        && dark * 2 >= bright * 3
        && across.min(down) * 12 >= dark
        && occupied >= 4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::tests::gray;

    #[test]
    fn small_strokes_survive_in_both_orientations() {
        let stroke = |x: u32, y: u32| {
            if x % 17 < 12 && y % 10 < 3 && (x.is_multiple_of(4) || y.is_multiple_of(10)) {
                115
            } else {
                162
            }
        };
        for page in [gray(272, 480, stroke), gray(480, 272, |x, y| stroke(y, x))] {
            assert!(fine_print(&page.view()).unwrap());
        }
    }

    #[test]
    fn rules_and_isolated_marks_are_insufficient() {
        let rules = gray(272, 480, |x, _| if x.is_multiple_of(10) { 20 } else { 200 });
        let mark = gray(272, 480, |x, y| {
            if x < 60 && y < 100 && (x.is_multiple_of(8) || y.is_multiple_of(8)) {
                40
            } else {
                180
            }
        });
        for page in [rules, mark] {
            assert!(!fine_print(&page.view()).unwrap());
        }
    }
}
