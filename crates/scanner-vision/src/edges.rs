//! Canny edge detection on luminance and on color difference planes.
//!
//! One pass computes two edge maps: edges of the luminance alone, and edges
//! of the strongest gradient over all planes. A white page on a pale desk
//! often has a weak luminance step but a clear color step.

use image::GrayImage;
use scanner_core::num::u32_to_usize;

use crate::detect::blur;

/// Extra blur before the gradient, as in `imageproc::edges::canny`.
const CANNY_SIGMA: f32 = 1.4;

/// `tan(22.5 degrees)`: gradient directions are rounded to 0, 45, 90 or 135 degrees.
const TAN_22_5: f32 = 0.414_213_57;

/// The two edge maps of [`edge_maps`]; edge pixels are 255, others 0.
#[derive(Debug, Clone)]
pub struct EdgeMaps {
    /// Edges of the luminance.
    pub luma: GrayImage,
    /// Edges of the strongest gradient of the luminance and the color planes.
    pub all: GrayImage,
}

/// Sobel gradients of one plane, with clamped borders.
struct Gradient {
    gx: Vec<f32>,
    gy: Vec<f32>,
}

/// `row` as floats with its first and last value repeated at the ends.
fn padded(row: &[u8], out: &mut Vec<f32>) {
    out.clear();
    out.extend(row.first().map(|&v| f32::from(v)));
    out.extend(row.iter().map(|&v| f32::from(v)));
    out.extend(row.last().map(|&v| f32::from(v)));
}

fn sobel(plane: &GrayImage, gain: f32) -> Gradient {
    let width = u32_to_usize(plane.width()).max(1);
    let rows: Vec<&[u8]> = plane.as_raw().chunks_exact(width).collect();
    let len = plane.as_raw().len();
    let (mut gx, mut gy) = (Vec::with_capacity(len), Vec::with_capacity(len));
    let last = rows.len().saturating_sub(1);
    let (mut up, mut mid, mut down) = (Vec::new(), Vec::new(), Vec::new());
    for y in 0..rows.len() {
        let row = |r: usize| rows.get(r).copied().unwrap_or(&[]);
        padded(row(y.saturating_sub(1)), &mut up);
        padded(row(y), &mut mid);
        padded(row(y.saturating_add(1).min(last)), &mut down);
        for ((u, m), d) in up.windows(3).zip(mid.windows(3)).zip(down.windows(3)) {
            if let ([u0, u1, u2], [m0, _, m2], [d0, d1, d2]) = (u, m, d) {
                let dx = 2.0f32.mul_add(m2 - m0, u2 - u0) + (d2 - d0);
                let dy = 2.0f32.mul_add(d1 - u1, d0 - u0) + (d2 - u2);
                gx.push(dx * gain);
                gy.push(dy * gain);
            }
        }
    }
    Gradient { gx, gy }
}

/// Canny edges of the blurred luminance, and of the strongest gradient over
/// the luminance and the `chroma` planes, whose gradients are multiplied by
/// `chroma_gain`.
///
/// Thresholds are on the Sobel gradient magnitude, as in
/// `imageproc::edges::canny`.
pub fn edge_maps(
    luma: &GrayImage,
    chroma: Option<&[GrayImage; 2]>,
    low: f32,
    high: f32,
    chroma_gain: f32,
) -> EdgeMaps {
    let smooth = |plane: &GrayImage| blur(plane, CANNY_SIGMA).unwrap_or_else(|_| plane.clone());
    let luma_gradient = sobel(&smooth(luma), 1.0);
    let (w, h) = (luma.width(), luma.height());
    let luma_edges = canny_from(&luma_gradient, w, h, low, high);
    let Some(planes) = chroma else {
        return EdgeMaps {
            all: luma_edges.clone(),
            luma: luma_edges,
        };
    };
    let mut strongest = luma_gradient;
    for plane in planes {
        let g = sobel(&smooth(plane), chroma_gain);
        for ((sx, sy), (x, y)) in strongest
            .gx
            .iter_mut()
            .zip(strongest.gy.iter_mut())
            .zip(g.gx.iter().zip(g.gy.iter()))
        {
            if x.mul_add(*x, y * y) > sx.mul_add(*sx, *sy * *sy) {
                (*sx, *sy) = (*x, *y);
            }
        }
    }
    EdgeMaps {
        luma: luma_edges,
        all: canny_from(&strongest, w, h, low, high),
    }
}

/// Non-maximum suppression and hysteresis on a gradient field.
fn canny_from(gradient: &Gradient, width: u32, height: u32, low: f32, high: f32) -> GrayImage {
    let (cols, rows) = (u32_to_usize(width), u32_to_usize(height));
    // Squared magnitudes, compared with squared thresholds.
    let (low, high) = (low * low, high * high);
    let magnitude: Vec<f32> = gradient
        .gx
        .iter()
        .zip(&gradient.gy)
        .map(|(gx, gy)| gx.mul_add(*gx, gy * gy))
        .collect();
    let mut thin = vec![0.0_f32; magnitude.len()];
    let lines: Vec<&[f32]> = magnitude.chunks_exact(cols.max(1)).collect();
    // Thinned magnitude: zero where a neighbour across the edge is stronger.
    for (row, out) in thin
        .chunks_exact_mut(cols.max(1))
        .enumerate()
        .take(rows.saturating_sub(1))
        .skip(1)
    {
        let (Some(up), Some(mid), Some(down)) = (
            lines.get(row.saturating_sub(1)),
            lines.get(row),
            lines.get(row.saturating_add(1)),
        ) else {
            continue;
        };
        let start = row.saturating_mul(cols);
        let directions = gradient
            .gx
            .get(start..)
            .unwrap_or_default()
            .iter()
            .zip(gradient.gy.get(start..).unwrap_or_default());
        for (((((u, m), d), (gx, gy)), o), _) in up
            .windows(3)
            .zip(mid.windows(3))
            .zip(down.windows(3))
            .zip(directions.skip(1))
            .zip(out.iter_mut().skip(1))
            .zip(1..cols.saturating_sub(1))
        {
            let ([ul, uc, ur], [ml, value, mr], [dl, dc, dr]) = (u, m, d) else {
                continue;
            };
            if *value < low {
                continue;
            }
            let (ax, ay) = (gx.abs(), gy.abs());
            let (before, after) = if ay <= ax * TAN_22_5 {
                (ml, mr)
            } else if ax <= ay * TAN_22_5 {
                (uc, dc)
            } else if (*gx > 0.0) == (*gy > 0.0) {
                (dr, ul)
            } else {
                (dl, ur)
            };
            if value >= before && value >= after {
                *o = *value;
            }
        }
    }
    let edges = hysteresis(&thin, cols, low, high);
    GrayImage::from_raw(width, height, edges).unwrap_or_else(|| GrayImage::new(width, height))
}

/// Keeps thinned pixels at `high` or more, and those at `low` or more that
/// connect to them (8-connected). `cols` is the row length of `thin`.
fn hysteresis(thin: &[f32], cols: usize, low: f32, high: f32) -> Vec<u8> {
    let rows = thin.len().checked_div(cols).unwrap_or(0);
    let mut out = vec![0_u8; thin.len()];
    let mut stack = Vec::new();
    for (seed, &value) in thin.iter().enumerate() {
        if value < high || out.get(seed).is_none_or(|&o| o != 0) {
            continue;
        }
        if let Some(o) = out.get_mut(seed) {
            *o = u8::MAX;
        }
        stack.push(seed);
        while let Some(index) = stack.pop() {
            let (col, row) = (
                index.checked_rem(cols).unwrap_or(0),
                index.checked_div(cols).unwrap_or(0),
            );
            let last_row = row.saturating_add(1).min(rows.saturating_sub(1));
            let last_col = col.saturating_add(1).min(cols.saturating_sub(1));
            for near_row in row.saturating_sub(1)..=last_row {
                for near_col in col.saturating_sub(1)..=last_col {
                    let near = near_row.saturating_mul(cols).saturating_add(near_col);
                    if thin.get(near).is_some_and(|&v| v >= low)
                        && let Some(o) = out.get_mut(near)
                        && *o == 0
                    {
                        *o = u8::MAX;
                        stack.push(near);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn color_step_is_an_edge_only_in_the_color_map() {
        // Equal luminance on both halves, different blue difference.
        let luma = GrayImage::from_pixel(40, 30, Luma([180]));
        let blue = GrayImage::from_fn(40, 30, |x, _| Luma([if x < 20 { 120 } else { 160 }]));
        let red = GrayImage::from_pixel(40, 30, Luma([128]));
        let maps = edge_maps(&luma, Some(&[blue, red]), 20.0, 60.0, 2.0);
        assert!(maps.luma.pixels().all(|p| p.0 == [0]));
        let column: Vec<u32> = (0..40)
            .filter(|&x| maps.all.get_pixel(x, 15).0 == [255])
            .collect();
        assert!(
            !column.is_empty() && column.iter().all(|x| (18..=21).contains(x)),
            "{column:?}"
        );
    }
}
