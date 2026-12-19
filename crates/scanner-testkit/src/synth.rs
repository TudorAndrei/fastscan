//! Deterministic synthetic photos of a printed page.
//!
//! A [`Scene`] describes where the page lies in the photo and how it is lit.
//! [`Scene::render`] draws it with 2x2 supersampling. The same scene gives
//! the same bytes on every run and platform: the renderer uses only IEEE
//! arithmetic (no trigonometry or other library functions), and a counter
//! hash instead of a random number generator.

use scanner_core::num::{f32_to_u8, f64_to_f32, u32_to_usize, usize_to_f64};
use scanner_core::{ImageBuffer, PixelFormat, Point, Quadrilateral, ScannerError};

/// Paper color (RGB).
pub(crate) const PAPER: [f64; 3] = [238.0, 234.0, 226.0];
/// Ink color (RGB).
pub(crate) const INK: [f64; 3] = [32.0, 33.0, 40.0];
/// Desk color (RGB).
pub(crate) const DESK: [f64; 3] = [62.0, 54.0, 46.0];
/// Blank border around the text block, as a fraction of the page.
const MARGIN: f64 = 0.09;
/// Distance between text lines, as a fraction of the page height.
const LINE_PITCH: f64 = 0.032;
/// Height of a text line's strokes, as a fraction of the page height.
const X_HEIGHT: f64 = 0.014;
/// Top of the first body line.
const BODY_TOP: f64 = 0.17;
/// Width of one letter cell, as a fraction of the page width.
const LETTER_PITCH: f64 = 0.0115;
/// Gap between words, as a fraction of the page width.
const WORD_GAP: f64 = 0.018;
/// Lines per paragraph, including the blank line after it.
const PARAGRAPH_LINES: f64 = 7.0;
/// Subsample offsets inside a pixel (2x2 supersampling).
pub(crate) const SUBSAMPLES: [f64; 2] = [0.25, 0.75];

/// A bright specular spot, as from a lamp reflected on glossy paper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glare {
    /// Center in photo pixels.
    pub center: (f64, f64),
    /// Radius in photo pixels.
    pub radius: f64,
    /// Peak brightness added at the center, `0.0..=1.0` of full scale.
    pub strength: f64,
}

/// A synthetic photo of one page on a desk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scene {
    /// Short name; golden files are named after it.
    pub name: &'static str,
    /// Photo width in pixels.
    pub width: u32,
    /// Photo height in pixels.
    pub height: u32,
    /// Page corners in photo pixels: top-left, top-right, bottom-right, bottom-left.
    pub corners: [(f64, f64); 4],
    /// Darkening of the top-left half of the photo, `0.0..=1.0`, as from a hand or phone.
    pub shadow: f64,
    /// Optional glare spot.
    pub glare: Option<Glare>,
    /// Seed for the text layout and the noise.
    pub seed: u64,
}

impl Scene {
    /// The page corners as a [`Quadrilateral`].
    #[must_use]
    pub fn quadrilateral(&self) -> Quadrilateral {
        let [tl, tr, br, bl] = self
            .corners
            .map(|(x, y)| Point::new(f64_to_f32(x), f64_to_f32(y)));
        Quadrilateral {
            top_left: tl,
            top_right: tr,
            bottom_right: br,
            bottom_left: bl,
        }
    }

    /// Renders the scene as an RGB image.
    ///
    /// # Errors
    ///
    /// Returns an error if the size is zero or too large, or if the corners
    /// do not form a proper quadrilateral.
    pub fn render(&self) -> Result<ImageBuffer, ScannerError> {
        let to_page = Homography::unit_square_to(self.corners)
            .and_then(|h| h.inverse())
            .ok_or(ScannerError::InvalidGeometry)?;
        let mut image = ImageBuffer::filled(self.width, self.height, PixelFormat::Rgb8, 0)?;
        let width = usize_to_f64(u32_to_usize(self.width));
        let height = usize_to_f64(u32_to_usize(self.height));
        let row_bytes = image.row_bytes();
        for (y, row) in image.data_mut().chunks_exact_mut(row_bytes).enumerate() {
            let py = usize_to_f64(y);
            for (x, pixel) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let px = usize_to_f64(x);
                let mut sum = [0.0; 3];
                for dy in SUBSAMPLES {
                    for dx in SUBSAMPLES {
                        let color = self.surface(&to_page, px + dx, py + dy);
                        for (s, c) in sum.iter_mut().zip(color) {
                            *s += c;
                        }
                    }
                }
                let light = self.lighting(px / width, py / height);
                let glare = self.glare_at(px, py);
                let noise = noise(self.seed, px, py);
                for (out, s) in pixel.iter_mut().zip(sum) {
                    let value = (s / 4.0).mul_add(light, glare) + noise;
                    *out = f32_to_u8(f64_to_f32(value));
                }
            }
        }
        Ok(image)
    }

    /// Unlit color of the desk or page at photo position `(x, y)`.
    fn surface(&self, to_page: &Homography, x: f64, y: f64) -> [f64; 3] {
        match to_page.apply(x, y) {
            Some((u, v)) if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) => {
                if ink(self.seed, u, v) { INK } else { PAPER }
            }
            _ => DESK,
        }
    }

    /// Light factor at normalized photo position `(nx, ny)`: a soft shadow
    /// over the top-left half.
    fn lighting(&self, nx: f64, ny: f64) -> f64 {
        let diagonal = f64::midpoint(nx, ny);
        // 1 in the shadow core (diagonal <= 0.3), 0 outside its edge (>= 0.6).
        let t = ((0.6 - diagonal) / 0.3).clamp(0.0, 1.0);
        let smooth = t * t * 2.0f64.mul_add(-t, 3.0);
        self.shadow.mul_add(-smooth, 1.0)
    }

    /// Brightness added by the glare spot at photo pixel `(x, y)`.
    fn glare_at(&self, x: f64, y: f64) -> f64 {
        self.glare.map_or(0.0, |g| {
            let dx = (x - g.center.0) / g.radius;
            let dy = (y - g.center.1) / g.radius;
            let falloff = (1.0 - dx.mul_add(dx, dy * dy)).max(0.0);
            g.strength * 255.0 * falloff * falloff
        })
    }
}

/// Returns `true` where page position `(u, v)` (both `0..=1`) is inked.
pub(crate) fn ink(seed: u64, u: f64, v: f64) -> bool {
    let inside = MARGIN..=(1.0 - MARGIN);
    if !inside.contains(&u) || !inside.contains(&v) {
        return false;
    }
    // Title: one line of heavy letters.
    if v < MARGIN + 0.035 {
        return u < 0.55 && letter(u - MARGIN, 0.45, seed, -1.0);
    }
    if v < BODY_TOP {
        return false;
    }
    let line = ((v - BODY_TOP) / LINE_PITCH).floor();
    let within_line = line.mul_add(-LINE_PITCH, v - BODY_TOP);
    let line_in_paragraph = line.rem_euclid(PARAGRAPH_LINES);
    if within_line > X_HEIGHT || line_in_paragraph >= PARAGRAPH_LINES - 1.0 {
        return false;
    }
    // The last line of each paragraph is short.
    let right = if line_in_paragraph >= PARAGRAPH_LINES - 2.0 {
        0.55
    } else {
        1.0 - MARGIN
    };
    let mut start = MARGIN;
    // A line holds at most 1 / (0.03 + WORD_GAP) < 21 words.
    for word in 0..21_u8 {
        if start >= right {
            break;
        }
        let length = 0.08f64.mul_add(unit_hash(seed, line, f64::from(word)), 0.03);
        let end = (start + length).min(right);
        if u < start {
            return false;
        }
        if u < end {
            // Some letters get a cap bar, like t, f or T.
            let cap = within_line < 0.003;
            return letter(u - start, 0.28, seed, line) || (cap && u - start > 0.004);
        }
        start = end + WORD_GAP;
    }
    false
}

/// Centres, as fractions of the page height, of the blank lines between
/// the paragraphs that [`ink`] prints, inside the text block.
pub(crate) fn paragraph_gaps() -> Vec<f64> {
    // Midway between the strokes of the last text line and of the next paragraph.
    let gap_line = PARAGRAPH_LINES - 1.0;
    (0..8_u8)
        .map(|paragraph| {
            let line = PARAGRAPH_LINES.mul_add(f64::from(paragraph), gap_line);
            line.mul_add(LINE_PITCH, BODY_TOP) + X_HEIGHT / 2.0
        })
        .take_while(|&v| v < 1.0 - MARGIN)
        .collect()
}

/// Returns `true` on the vertical stem of a letter cell, `offset` from the word start.
fn letter(offset: f64, stem: f64, seed: u64, line: f64) -> bool {
    let cell = offset / LETTER_PITCH;
    let phase = cell - cell.floor();
    // Vary stem widths a little per letter so the text is not a regular grating.
    let jitter = 0.12 * unit_hash(seed ^ 0x5eed, line, cell.floor());
    phase < stem + jitter
}

/// Deterministic hash of `(seed, a, b)` mapped to `0.0..1.0`.
fn unit_hash(seed: u64, a: f64, b: f64) -> f64 {
    let mixed = splitmix(splitmix(seed ^ a.to_bits()) ^ b.to_bits());
    // The top 53 bits fill an f64 mantissa exactly.
    let top = mixed >> 11;
    f64::from_bits(0x3ff0_0000_0000_0000 | (top & 0x000f_ffff_ffff_ffff)) - 1.0
}

/// Sensor noise in `-3.0..3.0` at pixel `(x, y)`.
pub(crate) fn noise(seed: u64, x: f64, y: f64) -> f64 {
    6.0f64.mul_add(unit_hash(seed ^ 0x0015_e000, x, y), -3.0)
}

/// The `SplitMix64` finalizer.
const fn splitmix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A 3x3 projective transform, row-major.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Homography([[f64; 3]; 3]);

#[expect(
    clippy::many_single_char_names,
    reason = "matrix entries use the textbook names a to i"
)]
impl Homography {
    /// Maps the unit square to `corners` (top-left, top-right, bottom-right,
    /// bottom-left), after Heckbert, "Fundamentals of Texture Mapping" (1989).
    fn unit_square_to(corners: [(f64, f64); 4]) -> Option<Self> {
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = corners;
        let (dx1, dy1) = (x1 - x2, y1 - y2);
        let (dx2, dy2) = (x3 - x2, y3 - y2);
        let (dx3, dy3) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
        let det = dx1.mul_add(dy2, -(dx2 * dy1));
        if det.abs() < f64::EPSILON {
            return None;
        }
        let g = dx3.mul_add(dy2, -(dx2 * dy3)) / det;
        let h = dx1.mul_add(dy3, -(dx3 * dy1)) / det;
        Some(Self([
            [g.mul_add(x1, x1 - x0), h.mul_add(x3, x3 - x0), x0],
            [g.mul_add(y1, y1 - y0), h.mul_add(y3, y3 - y0), y0],
            [g, h, 1.0],
        ]))
    }

    /// Returns the inverse transform, or `None` if it is singular.
    fn inverse(&self) -> Option<Self> {
        let [[a, b, c], [d, e, f], [g, h, i]] = self.0;
        let cof = [
            [
                e.mul_add(i, -(f * h)),
                c.mul_add(h, -(b * i)),
                b.mul_add(f, -(c * e)),
            ],
            [
                f.mul_add(g, -(d * i)),
                a.mul_add(i, -(c * g)),
                c.mul_add(d, -(a * f)),
            ],
            [
                d.mul_add(h, -(e * g)),
                b.mul_add(g, -(a * h)),
                a.mul_add(e, -(b * d)),
            ],
        ];
        let det = a.mul_add(cof[0][0], b.mul_add(cof[1][0], c * cof[2][0]));
        if det.abs() < f64::EPSILON {
            return None;
        }
        Some(Self(cof.map(|row| row.map(|v| v / det))))
    }

    /// Maps `(x, y)`; `None` on the line at infinity.
    fn apply(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let [[a, b, c], [d, e, f], [g, h, i]] = self.0;
        let w = g.mul_add(x, h.mul_add(y, i));
        if w.abs() < f64::EPSILON {
            return None;
        }
        Some((
            a.mul_add(x, b.mul_add(y, c)) / w,
            d.mul_add(x, e.mul_add(y, f)) / w,
        ))
    }
}

/// The scenes used by the visual and memory regression tests.
///
/// Each one stresses a different part of the pipeline: a plain tilted page,
/// a strong shadow, and a glare spot over the text.
#[must_use]
pub const fn scenes() -> [Scene; 3] {
    [
        Scene {
            name: "tilted",
            width: 640,
            height: 480,
            corners: [(150.0, 52.0), (468.0, 78.0), (500.0, 440.0), (118.0, 420.0)],
            shadow: 0.0,
            glare: None,
            seed: 1,
        },
        Scene {
            name: "shadow",
            width: 640,
            height: 480,
            corners: [(170.0, 40.0), (480.0, 60.0), (470.0, 452.0), (140.0, 430.0)],
            shadow: 0.45,
            glare: None,
            seed: 2,
        },
        Scene {
            name: "glare",
            width: 640,
            height: 480,
            corners: [(130.0, 70.0), (470.0, 40.0), (510.0, 430.0), (150.0, 455.0)],
            shadow: 0.15,
            glare: Some(Glare {
                center: (360.0, 200.0),
                radius: 90.0,
                strength: 0.35,
            }),
            seed: 3,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homography_maps_unit_square_corners() {
        let corners = [(10.0, 20.0), (110.0, 25.0), (120.0, 140.0), (5.0, 130.0)];
        let h = Homography::unit_square_to(corners).unwrap();
        let inv = h.inverse().unwrap();
        for ((u, v), (x, y)) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
            .into_iter()
            .zip(corners)
        {
            let (px, py) = h.apply(u, v).unwrap();
            assert!((px - x).abs() < 1e-9 && (py - y).abs() < 1e-9);
            let (bu, bv) = inv.apply(x, y).unwrap();
            assert!((bu - u).abs() < 1e-9 && (bv - v).abs() < 1e-9);
        }
    }

    #[test]
    fn rendering_is_deterministic() {
        let scene = scenes()[2];
        assert_eq!(scene.render().unwrap(), scene.render().unwrap());
    }

    #[test]
    fn page_is_bright_desk_is_dark_and_text_is_inked() {
        let scene = scenes()[0];
        let photo = scene.render().unwrap();
        let gray = photo.view().to_gray();
        let at = |x: u32, y: u32| gray.view().pixel(x, y).unwrap()[0];
        assert!(at(5, 5) < 90, "desk");
        assert!(at(320, 75) > 180, "top margin of the page");
        // A row through the body text alternates between ink and paper.
        let row: Vec<u8> = (170..450).map(|x| at(x, 150)).collect();
        let edges = row
            .windows(2)
            .filter(|w| (w[0] < 128) != (w[1] < 128))
            .count();
        assert!(edges > 20, "only {edges} ink edges on a text row");
    }
}
