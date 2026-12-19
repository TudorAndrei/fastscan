//! Deterministic synthetic photos of a curved book page.
//!
//! The page is a sheet bent like a cylinder: its height above the desk
//! varies only across the page, so the lines on the paper from the top to
//! the bottom edge stay straight. A pinhole camera at a given position
//! looks at it. [`CurvedScene::render`] traces one ray per subsample (2x2
//! per pixel) to the first point where it meets the sheet or the desk.
//!
//! [`filled_frame_scenes`] are close photos in which the page fills the
//! frame, so that no page edge is visible.
//!
//! As in [`crate::synth`], only IEEE arithmetic and `sqrt` are used, so the
//! same scene gives the same bytes on every platform.

use scanner_core::num::{f32_to_u8, f64_to_f32, u32_to_usize, usize_to_f64};
use scanner_core::{ImageBuffer, ImageView, PixelFormat, Point, Quadrilateral, ScannerError};

use crate::metrics::{column_position_error, line_deviation, thin_line_rows};

use crate::synth::{DESK, INK, PAPER, SUBSAMPLES, ink, noise, paragraph_gaps};

/// Steps of the arc-length table across the sheet.
const ARC_STEPS: u32 = 1024;
/// Coarse steps when searching a ray's first hit on the sheet.
const HIT_STEPS: u16 = 24;
/// Bisection steps that refine a hit.
const HIT_REFINE: u16 = 24;

/// What is printed on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    /// Text-like strokes, as in [`crate::synth`].
    Text,
    /// A grid of [`GRID_ROWS`] horizontal and [`GRID_COLUMNS`] vertical lines,
    /// for measuring straightness and spacing.
    Grid,
    /// [`Pattern::Text`] with thin rules for measuring: a horizontal rule
    /// in each blank line between paragraphs, and vertical rules at
    /// [`RULED_COLUMNS`].
    RuledText,
}

/// Positions of the vertical rules of [`Pattern::RuledText`], as fractions
/// of the page width.
pub const RULED_COLUMNS: [f64; 4] = [0.2, 0.36, 0.64, 0.8];
/// The rules of [`Pattern::RuledText`] span this range of the page.
const RULED_SPAN: (f64, f64) = (0.09, 0.91);

/// Horizontal lines of the [`Pattern::Grid`].
pub const GRID_ROWS: u16 = 12;
/// Vertical lines of the [`Pattern::Grid`].
pub const GRID_COLUMNS: u16 = 9;
/// The grid spans this range of the page in both directions.
pub const GRID_SPAN: (f64, f64) = (0.1, 0.9);
/// Grid line thickness, as a fraction of the page height.
const GRID_LINE: f64 = 0.004;

/// Positions of the grid lines, as fractions `0..=1` of the page.
#[must_use]
pub fn grid_positions(lines: u16) -> Vec<f64> {
    let (start, end) = GRID_SPAN;
    let gaps = f64::from(lines.saturating_sub(1).max(1));
    (0..lines)
        .map(|i| (end - start).mul_add(f64::from(i) / gaps, start))
        .collect()
}

/// A camera photo of one curved page on a desk.
///
/// World units are millimetres. The desk is the plane `z = 0`; the page's
/// bound edge (the spine side) runs along `x = 0` from `y = 0` to
/// `y = page_height`, and the sheet rises towards the camera (`+z`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurvedScene {
    /// Short name; golden files are named after it.
    pub name: &'static str,
    /// Photo width in pixels.
    pub width: u32,
    /// Photo height in pixels.
    pub height: u32,
    /// Distance between the spine and the outer edge across the desk (the
    /// chord); the unrolled page is wider.
    pub chord: f64,
    /// Page height along the spine.
    pub page_height: f64,
    /// Largest height of the sheet above the desk.
    pub lift: f64,
    /// The spine is on the right (`x = chord`) instead of the left.
    pub spine_right: bool,
    /// Camera centre.
    pub camera: [f64; 3],
    /// Point the camera looks at.
    pub target: [f64; 3],
    /// Focal length as a fraction of the longer image side.
    pub focal: f64,
    /// Printed content.
    pub pattern: Pattern,
    /// Seed for the text layout and the noise.
    pub seed: u64,
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    [ax - bx, ay - by, az - bz]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    let [ax, ay, az] = a;
    let [bx, by, bz] = b;
    ax.mul_add(bx, ay.mul_add(by, az * bz))
}

fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    a.map(|v| v * s)
}

fn normalize(a: [f64; 3]) -> Option<[f64; 3]> {
    let length = dot(a, a).sqrt();
    (length > f64::EPSILON).then(|| scale(a, 1.0 / length))
}

/// Camera frame: centre, forward, right and down unit vectors, focal length in pixels.
#[derive(Debug, Clone, Copy)]
struct Camera {
    centre: [f64; 3],
    forward: [f64; 3],
    right: [f64; 3],
    down: [f64; 3],
    focal: f64,
    principal: (f64, f64),
}

impl Camera {
    fn new(scene: &CurvedScene) -> Option<Self> {
        let forward = normalize(sub(scene.target, scene.camera))?;
        let x = [1.0, 0.0, 0.0];
        let right = normalize(sub(x, scale(forward, dot(x, forward))))?;
        let y = [0.0, 1.0, 0.0];
        let down = normalize(sub(
            sub(y, scale(forward, dot(y, forward))),
            scale(right, dot(y, right)),
        ))?;
        let width = usize_to_f64(u32_to_usize(scene.width));
        let height = usize_to_f64(u32_to_usize(scene.height));
        Some(Self {
            centre: scene.camera,
            forward,
            right,
            down,
            focal: scene.focal * width.max(height),
            principal: (width / 2.0, height / 2.0),
        })
    }

    /// Ray direction through photo position `(px, py)`.
    fn ray(&self, px: f64, py: f64) -> [f64; 3] {
        let across = (px - self.principal.0) / self.focal;
        let along = (py - self.principal.1) / self.focal;
        [0, 1, 2].map(|axis| {
            let [forward, right, down] =
                [self.forward, self.right, self.down].map(|v| v.get(axis).copied().unwrap_or(0.0));
            across.mul_add(right, along.mul_add(down, forward))
        })
    }

    /// Photo position of world point `p`, or `None` behind the camera.
    fn project(&self, p: [f64; 3]) -> Option<(f64, f64)> {
        let rel = sub(p, self.centre);
        let depth = dot(rel, self.forward);
        (depth > f64::EPSILON).then(|| {
            (
                (self.focal * dot(rel, self.right)).mul_add(1.0 / depth, self.principal.0),
                (self.focal * dot(rel, self.down)).mul_add(1.0 / depth, self.principal.1),
            )
        })
    }
}

/// Arc-length parametrisation of the sheet across the page.
#[derive(Debug, Clone)]
struct Profile {
    chord: f64,
    lift: f64,
    spine_right: bool,
    /// Cumulative arc length at `chord * i / ARC_STEPS`.
    arc: Vec<f64>,
}

impl Profile {
    fn new(scene: &CurvedScene) -> Self {
        let mut profile = Self {
            chord: scene.chord,
            lift: scene.lift,
            spine_right: scene.spine_right,
            arc: Vec::new(),
        };
        let steps = f64::from(ARC_STEPS);
        let mut length = 0.0;
        let mut previous = (0.0, profile.height(0.0));
        profile.arc.push(0.0);
        for i in 1..=ARC_STEPS {
            let x = scene.chord * f64::from(i) / steps;
            let point = (x, profile.height(x));
            length += (point.0 - previous.0).hypot(point.1 - previous.1);
            profile.arc.push(length);
            previous = point;
        }
        profile
    }

    /// Height of the sheet above the desk at `x`: `6.75 t (1 - t)^2` times
    /// the lift, with `t` the distance from the spine over the chord. It
    /// rises steeply out of the spine and peaks a third of the way across.
    fn height(&self, x: f64) -> f64 {
        if !(0.0..=self.chord).contains(&x) {
            return 0.0;
        }
        let t = if self.spine_right {
            1.0 - x / self.chord
        } else {
            x / self.chord
        };
        6.75 * self.lift * t * (1.0 - t) * (1.0 - t)
    }

    /// Page coordinate `u` in `0..=1` (fraction of the unrolled width,
    /// left to right) at `x`.
    fn page_u(&self, x: f64) -> f64 {
        let position = (x / self.chord).clamp(0.0, 1.0) * f64::from(ARC_STEPS);
        let below = position.floor();
        let at = |k: f64| -> f64 {
            let index = u32_to_usize(scanner_core::num::f32_to_u32(f64_to_f32(k)));
            self.arc.get(index).copied().unwrap_or(0.0)
        };
        let lower = at(below);
        let upper = at((below + 1.0).min(f64::from(ARC_STEPS)));
        let total = self.arc.last().copied().unwrap_or(1.0);
        (position - below).mul_add(upper - lower, lower) / total
    }

    /// Unrolled page width.
    fn width(&self) -> f64 {
        self.arc.last().copied().unwrap_or(self.chord)
    }
}

impl CurvedScene {
    /// Page corners in photo pixels.
    ///
    /// # Errors
    ///
    /// Returns [`ScannerError::InvalidGeometry`] if a corner is behind the camera.
    pub fn quadrilateral(&self) -> Result<Quadrilateral, ScannerError> {
        let camera = Camera::new(self).ok_or(ScannerError::InvalidGeometry)?;
        let corner = |x: f64, y: f64| {
            camera
                .project([x, y, 0.0])
                .map(|(px, py)| Point::new(f64_to_f32(px), f64_to_f32(py)))
                .ok_or(ScannerError::InvalidGeometry)
        };
        Ok(Quadrilateral {
            top_left: corner(0.0, 0.0)?,
            top_right: corner(self.chord, 0.0)?,
            bottom_right: corner(self.chord, self.page_height)?,
            bottom_left: corner(0.0, self.page_height)?,
        })
    }

    /// Width over height of the unrolled page.
    #[must_use]
    pub fn page_aspect(&self) -> f64 {
        Profile::new(self).width() / self.page_height
    }

    /// Renders the scene as an RGB image.
    ///
    /// # Errors
    ///
    /// Returns an error if the size is zero or too large, or the camera
    /// does not see the desk.
    pub fn render(&self) -> Result<ImageBuffer, ScannerError> {
        let camera = Camera::new(self).ok_or(ScannerError::InvalidGeometry)?;
        let profile = Profile::new(self);
        let mut image = ImageBuffer::filled(self.width, self.height, PixelFormat::Rgb8, 0)?;
        let row_bytes = image.row_bytes();
        for (y, row) in image.data_mut().chunks_exact_mut(row_bytes).enumerate() {
            let py = usize_to_f64(y);
            for (x, pixel) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let px = usize_to_f64(x);
                let mut sum = [0.0; 3];
                for dy in SUBSAMPLES {
                    for dx in SUBSAMPLES {
                        let color = self.trace(&camera, &profile, px + dx, py + dy);
                        for (s, c) in sum.iter_mut().zip(color) {
                            *s += c;
                        }
                    }
                }
                let noise = noise(self.seed, px, py);
                for (out, s) in pixel.iter_mut().zip(sum) {
                    *out = f32_to_u8(f64_to_f32(s / 4.0 + noise));
                }
            }
        }
        Ok(image)
    }

    /// Page position `(u, v)` (fractions of the unrolled width and of the
    /// height) seen at photo position `(px, py)`, or `None` where the
    /// photo shows the desk.
    #[must_use]
    pub fn page_position(&self, px: f64, py: f64) -> Option<(f64, f64)> {
        let camera = Camera::new(self)?;
        let profile = Profile::new(self);
        let (x, y) = self.hit(&camera, &profile, px, py)?;
        Some((profile.page_u(x), y / self.page_height))
    }

    /// Lit color where the ray through photo position `(px, py)` first meets
    /// the sheet or the desk.
    fn trace(&self, camera: &Camera, profile: &Profile, px: f64, py: f64) -> [f64; 3] {
        let Some((x, y)) = self.hit(camera, profile, px, py) else {
            return DESK;
        };
        let u = profile.page_u(x);
        let v = y / self.page_height;
        let inked = match self.pattern {
            Pattern::Text => ink(self.seed, u, v),
            Pattern::Grid => self.grid(u, v, profile.width()),
            Pattern::RuledText => ink(self.seed, u, v) || self.ruled(u, v, profile.width()),
        };
        // Shade by the slope: light from above the desk.
        let slope = (profile.height(x + 0.05) - profile.height(x - 0.05)) / 0.1;
        let light = 0.15f64.mul_add(1.0 / slope.mul_add(slope, 1.0).sqrt(), 0.85);
        (if inked { INK } else { PAPER }).map(|c| c * light)
    }

    /// Desk-plane position `(x, y)` of the point on the sheet where the ray
    /// through photo position `(px, py)` first meets it, or `None` where
    /// it meets the desk.
    fn hit(&self, camera: &Camera, profile: &Profile, px: f64, py: f64) -> Option<(f64, f64)> {
        let ray = camera.ray(px, py);
        let [ox, oy, oz] = camera.centre;
        let [dx, dy, dz] = ray;
        if dz >= 0.0 {
            return None;
        }
        let at = |z: f64| {
            let t = (z - oz) / dz;
            (dx.mul_add(t, ox), dy.mul_add(t, oy))
        };
        // The sheet lies between z = 0 and z = lift: a ray that passes that
        // slab outside the page on one side sees the desk.
        let (top, bottom) = (at(self.lift), at(0.0));
        let outside = |a: f64, b: f64, high: f64| (a < 0.0 && b < 0.0) || (a > high && b > high);
        if outside(top.0, bottom.0, profile.chord) || outside(top.1, bottom.1, self.page_height) {
            return None;
        }
        // Above the sheet where `gap > 0`; walk down from the top of the
        // sheet to the desk and bisect the first crossing.
        let gap = |z: f64| {
            let (x, y) = at(z);
            let surface = if (0.0..=self.page_height).contains(&y) {
                profile.height(x)
            } else {
                0.0
            };
            z - surface
        };
        let mut upper = self.lift;
        let mut hit = 0.0;
        let step = self.lift / f64::from(HIT_STEPS);
        for i in 1..=HIT_STEPS {
            let z = step.mul_add(-f64::from(i), self.lift);
            if gap(z) <= 0.0 {
                let mut lower = z;
                for _ in 0..HIT_REFINE {
                    let middle = f64::midpoint(lower, upper);
                    if gap(middle) > 0.0 {
                        upper = middle;
                    } else {
                        lower = middle;
                    }
                }
                hit = f64::midpoint(lower, upper);
                break;
            }
            upper = z;
        }
        let (x, y) = at(hit);
        ((0.0..=profile.chord).contains(&x) && (0.0..=self.page_height).contains(&y))
            .then_some((x, y))
    }

    /// Returns `true` on a rule of [`Pattern::RuledText`] at page position `(u, v)`.
    fn ruled(&self, u: f64, v: f64, page_width: f64) -> bool {
        let half_v = GRID_LINE / 2.0;
        let half_u = half_v * self.page_height / page_width;
        let (start, end) = RULED_SPAN;
        if !(start..=end).contains(&u) || !(start..=end).contains(&v) {
            return false;
        }
        paragraph_gaps().iter().any(|&g| (v - g).abs() <= half_v)
            || RULED_COLUMNS.iter().any(|&g| (u - g).abs() <= half_u)
    }

    /// Returns `true` on a grid line at page position `(u, v)`.
    fn grid(&self, u: f64, v: f64, page_width: f64) -> bool {
        let half_v = GRID_LINE / 2.0;
        let half_u = half_v * self.page_height / page_width;
        let (start, end) = GRID_SPAN;
        let inside = |p: f64, half: f64| (start - half..=end + half).contains(&p);
        if !inside(u, half_u) || !inside(v, half_v) {
            return false;
        }
        grid_positions(GRID_ROWS)
            .iter()
            .any(|&g| (v - g).abs() <= half_v)
            || grid_positions(GRID_COLUMNS)
                .iter()
                .any(|&g| (u - g).abs() <= half_u)
    }
}

/// The curved scenes used by the dewarp tests.
///
/// A 150 x 220 mm book page photographed from about 33 cm: the grid page
/// with the spine on the left and the camera a little to the side, and a
/// text page with the spine on the right, tilted.
#[must_use]
pub const fn curved_scenes() -> [CurvedScene; 2] {
    [
        CurvedScene {
            name: "curved-grid",
            width: 640,
            height: 480,
            chord: 140.0,
            page_height: 210.0,
            lift: 22.0,
            spine_right: false,
            camera: [80.0, 112.0, 330.0],
            target: [70.0, 105.0, 0.0],
            focal: 0.75,
            pattern: Pattern::Grid,
            seed: 11,
        },
        CurvedScene {
            name: "curved-text",
            width: 640,
            height: 480,
            chord: 140.0,
            page_height: 210.0,
            lift: 18.0,
            spine_right: true,
            camera: [60.0, 150.0, 320.0],
            target: [72.0, 100.0, 0.0],
            focal: 0.8,
            pattern: Pattern::Text,
            seed: 12,
        },
    ]
}

/// Close photos of a page that fill the frame, so that no page edge is
/// visible: a curved page and the same page lying flat.
///
/// The camera looks straight down, with the photo's vertical aligned to
/// the spine, so the photo's left and right sides show rulings of the page
/// (lines parallel to the spine). The page is printed with
/// [`Pattern::RuledText`].
#[must_use]
pub const fn filled_frame_scenes() -> [CurvedScene; 2] {
    let curved = CurvedScene {
        name: "curved-text-filled",
        width: 480,
        height: 640,
        chord: 140.0,
        page_height: 210.0,
        lift: 14.0,
        spine_right: false,
        camera: [70.0, 105.0, 125.0],
        target: [70.0, 105.0, 0.0],
        focal: 0.75,
        pattern: Pattern::RuledText,
        seed: 13,
    };
    [
        curved,
        CurvedScene {
            name: "flat-text-filled",
            lift: 0.0,
            ..curved
        },
    ]
}

/// Expected positions of the vertical rules of a [`Pattern::RuledText`]
/// page in a flattened photo of `scene`, as fractions of the page width.
///
/// The photo's left and right sides must be rulings of the page, as in
/// [`filled_frame_scenes`]; the flattened photo then spans the page from the
/// ruling at the left side to the ruling at the right side.
///
/// Returns `None` if a side of the photo does not show the page.
#[must_use]
pub fn ruled_column_positions(scene: &CurvedScene) -> Option<Vec<f64>> {
    let middle = usize_to_f64(u32_to_usize(scene.height)) / 2.0;
    let (left, _) = scene.page_position(0.0, middle)?;
    let (right, _) = scene.page_position(usize_to_f64(u32_to_usize(scene.width)), middle)?;
    let span = right - left;
    (span > f64::EPSILON).then(|| RULED_COLUMNS.iter().map(|&u| (u - left) / span).collect())
}

/// Thickest run of rows, in pixels, that counts as a thin rule.
const RULE_THICKNESS: usize = 6;

/// The ruled page is measured across this range of its width.
const RULED_MEASURE: (f64, f64) = (0.06, 0.94);

/// Largest deviation, in pixels, of a horizontal rule of a flattened
/// [`Pattern::RuledText`] page from a straight line (see
/// [`line_deviation`]). `None` if fewer than two rules are found.
#[must_use]
pub fn ruled_line_bend(page: &ImageView<'_>) -> Option<f64> {
    let (left, right) = RULED_MEASURE;
    // `line_deviation` starts each line at 55% of the column range.
    let start = 0.55f64.mul_add(right - left, left);
    let rows = thin_line_rows(page, start, RULE_THICKNESS);
    if rows.len() < 2 {
        return None;
    }
    let pitch = 4.0 / usize_to_f64(u32_to_usize(page.height()));
    line_deviation(page, &rows, pitch, RULED_MEASURE)
}

/// Largest position error of a vertical rule of a flattened photo of the
/// [`Pattern::RuledText`] page in `scene`, as a fraction of the page width
/// (see [`ruled_column_positions`] and [`column_position_error`]).
#[must_use]
pub fn ruled_column_error(page: &ImageView<'_>, scene: &CurvedScene) -> Option<f64> {
    column_position_error(page, &ruled_column_positions(scene)?, (0.15, 0.85))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_lie_inside_the_photo() {
        for scene in curved_scenes() {
            let quad = scene.quadrilateral().unwrap();
            assert!(quad.is_within(640.0, 480.0), "{}: {quad:?}", scene.name);
            assert!(quad.is_convex());
        }
    }

    #[test]
    fn unrolled_page_is_wider_than_the_chord() {
        let scene = curved_scenes()[0];
        let aspect = scene.page_aspect();
        assert!(aspect > scene.chord / scene.page_height + 0.01, "{aspect}");
    }

    #[test]
    fn filled_frame_shows_no_desk() {
        for scene in filled_frame_scenes() {
            let (w, h) = (f64::from(scene.width), f64::from(scene.height));
            for (px, py) in [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h), (w / 2.0, 0.0)] {
                assert!(scene.page_position(px, py).is_some(), "{}", scene.name);
            }
            let columns = ruled_column_positions(&scene).unwrap();
            assert!(
                columns.iter().all(|c| (0.05..0.95).contains(c)),
                "{columns:?}"
            );
        }
    }

    #[test]
    fn rendering_is_deterministic() {
        let scene = curved_scenes()[1];
        assert_eq!(scene.render().unwrap(), scene.render().unwrap());
    }
}
