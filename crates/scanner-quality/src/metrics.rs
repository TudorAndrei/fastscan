use imageproc::filter::laplacian_filter;
use scanner_core::num::{f64_to_f32, u32_to_usize, usize_to_f64};
use scanner_core::{ImageView, ScannerError};
use scanner_vision::downscale_gray;

/// A problem that makes a frame unsuitable for capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum QualityIssue {
    /// The frame is out of focus or has motion blur.
    Blurry,
    /// Too many pixels are blown out by reflections.
    Glare,
    /// The frame is underexposed.
    TooDark,
    /// The frame is overexposed.
    TooBright,
}

/// Limits used by [`assess`] to flag [`QualityIssue`]s.
///
/// These are starting values; calibrate them with real photographs.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
pub struct QualityOptions {
    /// Longest side of the analysis frame, in pixels.
    pub analysis_size: u32,
    /// Smallest Laplacian variance accepted as sharp.
    pub min_sharpness: f32,
    /// Largest accepted fraction of the frame covered by glare.
    ///
    /// Only clipped areas that are brighter than the paper around them count,
    /// so evenly bright white paper is accepted. A clipped frame with no
    /// visible detail at all counts in full.
    pub max_glare_ratio: f32,
    /// Gray level at or above which a pixel counts as glare.
    pub glare_level: u8,
    /// Smallest accepted mean brightness, in `0.0..=1.0`.
    pub min_brightness: f32,
    /// Largest accepted mean brightness, in `0.0..=1.0`.
    pub max_brightness: f32,
}

impl Default for QualityOptions {
    fn default() -> Self {
        Self {
            analysis_size: 640,
            min_sharpness: 100.0,
            max_glare_ratio: 0.05,
            glare_level: 250,
            min_brightness: 0.15,
            max_brightness: 0.95,
        }
    }
}

/// Quality measurements for one frame.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct ScanQuality {
    /// Variance of the Laplacian; higher is sharper.
    pub sharpness: f32,
    /// Fraction of pixels at or above the glare level.
    pub glare_ratio: f32,
    /// Mean gray level in `0.0..=1.0`.
    pub brightness: f32,
    /// Problems found, empty when the frame is acceptable.
    pub issues: Vec<QualityIssue>,
}

impl ScanQuality {
    /// Returns `true` if no issue was found.
    #[must_use]
    pub const fn is_acceptable(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Measures sharpness, glare and brightness of `image`.
///
/// The image is analysed in grayscale at `options.analysis_size`, so the
/// sharpness value is comparable between frames of different resolution.
///
/// # Errors
///
/// Returns [`ScannerError::InvalidGeometry`] if `analysis_size` is zero.
pub fn assess(
    image: &ImageView<'_>,
    options: &QualityOptions,
) -> Result<ScanQuality, ScannerError> {
    let frame = downscale_gray(image, options.analysis_size)?;
    let gray = frame.image.as_raw();
    let count = usize_to_f64(gray.len().max(1));

    let sum: u64 = gray.iter().map(|&v| u64::from(v)).sum();
    let glare = gray.iter().filter(|&&v| v >= options.glare_level).count();
    let brightness =
        f64_to_f32(usize_to_f64(usize::try_from(sum).unwrap_or(usize::MAX)) / count / 255.0);
    let glare_ratio = f64_to_f32(usize_to_f64(glare) / count);

    let laplacian = laplacian_filter(&frame.image);
    let values = laplacian.as_raw();
    let mean = values.iter().map(|&v| f64::from(v)).sum::<f64>() / count;
    let variance = values
        .iter()
        .map(|&v| {
            let d = f64::from(v) - mean;
            d * d
        })
        .sum::<f64>()
        / count;
    let sharpness = f64_to_f32(variance);

    let mut issues = Vec::new();
    if sharpness < options.min_sharpness {
        issues.push(QualityIssue::Blurry);
    }
    let (width, height) = frame.image.dimensions();
    let tiles = TileGrid::new(
        gray,
        u32_to_usize(width),
        u32_to_usize(height),
        options.glare_level,
    );
    if tiles.has_glare(glare_ratio, options) {
        issues.push(QualityIssue::Glare);
    }
    if brightness < options.min_brightness {
        issues.push(QualityIssue::TooDark);
    } else if brightness > options.max_brightness {
        issues.push(QualityIssue::TooBright);
    }
    Ok(ScanQuality {
        sharpness,
        glare_ratio,
        brightness,
        issues,
    })
}

/// Side of a glare tile in analysis pixels.
const TILE: usize = 8;

/// Smallest tile maximum that shows paper rather than desk or shadow.
const PAPER_LEVEL: u8 = 100;

/// Smallest step from the brightest to the darkest pixel of a tile that
/// shows visible detail, such as print.
const DETAIL_CONTRAST: u8 = 60;

/// Paper at least this far below the glare level is clearly not clipped.
const HIGHLIGHT_STEP: u8 = 10;

/// Distance in tiles around a clipped area in which its surroundings are read.
const RING_RADIUS: usize = 3;

/// Smallest number of detail tiles around a highlight that marks it as
/// covering content.
const MIN_DETAIL_TILES: usize = 3;

/// Smallest fraction of the frame in highlights over content that blocks capture.
const MIN_HIDDEN_RATIO: f64 = 0.002;

/// Brightness summary of one tile.
#[derive(Debug, Clone, Copy)]
struct Tile {
    min: u8,
    max: u8,
    clipped: u16,
    pixels: u16,
}

impl Tile {
    const EMPTY: Self = Self {
        min: u8::MAX,
        max: 0,
        clipped: 0,
        pixels: 0,
    };

    const fn is_paper(self) -> bool {
        self.max >= PAPER_LEVEL
    }

    const fn has_detail(self) -> bool {
        self.is_paper() && self.max.saturating_sub(self.min) >= DETAIL_CONTRAST
    }

    /// Mostly clipped, with no visible detail left.
    const fn is_washed_out(self) -> bool {
        self.clipped.saturating_mul(2) >= self.pixels && self.pixels > 0 && !self.has_detail()
    }
}

/// Tile summaries of the analysis frame, for glare that depends on position.
///
/// A count of bright pixels cannot tell white paper from a reflection, nor a
/// reflection over a text line from one in a blank margin. The grid groups
/// washed-out tiles into areas and reads the tiles around each area:
///
/// - If the paper around an area is darker than the glare level, the area is
///   a highlight. If the paper there is clipped as well, the page is just
///   bright, and print that stays visible shows that nothing is lost.
/// - A highlight with print around it probably covers print as well.
#[derive(Debug)]
struct TileGrid {
    tiles: Vec<Tile>,
    cols: usize,
    rows: usize,
    pixels: usize,
}

impl TileGrid {
    fn new(gray: &[u8], width: usize, height: usize, glare_level: u8) -> Self {
        let cols = width.div_ceil(TILE);
        let rows = height.div_ceil(TILE);
        let mut tiles = vec![Tile::EMPTY; cols.saturating_mul(rows)];
        for (y, line) in gray.chunks_exact(width.max(1)).take(height).enumerate() {
            let start = (y / TILE).saturating_mul(cols);
            let Some(row) = tiles.get_mut(start..start.saturating_add(cols)) else {
                continue;
            };
            for (tile, chunk) in row.iter_mut().zip(line.chunks(TILE)) {
                for &v in chunk {
                    tile.min = tile.min.min(v);
                    tile.max = tile.max.max(v);
                    tile.clipped = tile.clipped.saturating_add(u16::from(v >= glare_level));
                    tile.pixels = tile.pixels.saturating_add(1);
                }
            }
        }
        Self {
            tiles,
            cols,
            rows,
            pixels: gray.len().max(1),
        }
    }

    /// Column and row of tile index `i`.
    fn position(&self, i: usize) -> (usize, usize) {
        (
            i.checked_rem(self.cols).unwrap_or(0),
            i.checked_div(self.cols).unwrap_or(0),
        )
    }

    fn tile(&self, col: usize, row: usize) -> Option<Tile> {
        self.tiles
            .get(row.saturating_mul(self.cols).saturating_add(col))
            .copied()
    }

    /// Returns `true` if glare hides content or covers too much of the frame.
    ///
    /// `clipped_ratio` is the fraction of pixels at or above the glare level.
    fn has_glare(&self, clipped_ratio: f32, options: &QualityOptions) -> bool {
        let limit = f64::from(options.max_glare_ratio);
        if f64::from(clipped_ratio) > limit && !self.tiles.iter().any(|t| t.has_detail()) {
            // Nothing is visible at all, so nothing shows that the page survived.
            return true;
        }
        let bright_paper = options.glare_level.saturating_sub(HIGHLIGHT_STEP);
        let mut area = vec![usize::MAX; self.tiles.len()];
        let mut ring_mark = vec![usize::MAX; self.tiles.len()];
        let mut stack = Vec::new();
        let mut members = Vec::new();
        let (mut highlight, mut hidden) = (0_usize, 0_usize);
        for seed in 0..self.tiles.len() {
            let washed = self.tiles.get(seed).is_some_and(|t| t.is_washed_out());
            if !washed || area.get(seed) != Some(&usize::MAX) {
                continue;
            }
            self.flood(seed, &mut area, &mut stack, &mut members);
            let ring = self.ring(seed, &members, &area, &mut ring_mark, bright_paper);
            if ring.darker_paper > ring.clipped_paper {
                let pixels = members
                    .iter()
                    .filter_map(|&i| self.tiles.get(i))
                    .map(|t| usize::from(t.pixels))
                    .sum::<usize>();
                highlight = highlight.saturating_add(pixels);
                if ring.detail >= MIN_DETAIL_TILES {
                    hidden = hidden.saturating_add(pixels);
                }
            }
        }
        let total = usize_to_f64(self.pixels);
        usize_to_f64(highlight) / total > limit || usize_to_f64(hidden) / total >= MIN_HIDDEN_RATIO
    }

    /// Collects the washed-out tiles 4-connected to `seed` into `members`
    /// and labels them with `seed` in `area`.
    fn flood(
        &self,
        seed: usize,
        area: &mut [usize],
        stack: &mut Vec<usize>,
        members: &mut Vec<usize>,
    ) {
        members.clear();
        stack.clear();
        stack.push(seed);
        if let Some(a) = area.get_mut(seed) {
            *a = seed;
        }
        while let Some(i) = stack.pop() {
            members.push(i);
            let (col, row) = self.position(i);
            let neighbours = [
                (col.checked_sub(1), Some(row)),
                (col.checked_add(1).filter(|&c| c < self.cols), Some(row)),
                (Some(col), row.checked_sub(1)),
                (Some(col), row.checked_add(1).filter(|&r| r < self.rows)),
            ];
            for (c, r) in neighbours {
                let (Some(c), Some(r)) = (c, r) else { continue };
                let j = r.saturating_mul(self.cols).saturating_add(c);
                let washed = self.tiles.get(j).is_some_and(|t| t.is_washed_out());
                if let Some(a) = area.get_mut(j)
                    && washed
                    && *a == usize::MAX
                {
                    *a = seed;
                    stack.push(j);
                }
            }
        }
    }

    /// Counts the kinds of tile within [`RING_RADIUS`] of an area, outside it.
    fn ring(
        &self,
        seed: usize,
        members: &[usize],
        area: &[usize],
        mark: &mut [usize],
        bright_paper: u8,
    ) -> Ring {
        let mut ring = Ring::default();
        let cols = self.cols.max(1);
        for &i in members {
            let (col, row) = self.position(i);
            let rows = row.saturating_sub(RING_RADIUS)..=row.saturating_add(RING_RADIUS);
            for r in rows.filter(|&r| r < self.rows) {
                let cs = col.saturating_sub(RING_RADIUS)..=col.saturating_add(RING_RADIUS);
                for c in cs.filter(|&c| c < self.cols) {
                    let j = r.saturating_mul(cols).saturating_add(c);
                    if area.get(j) == Some(&seed) {
                        continue;
                    }
                    let (Some(slot), Some(tile)) = (mark.get_mut(j), self.tile(c, r)) else {
                        continue;
                    };
                    if *slot == seed {
                        continue;
                    }
                    *slot = seed;
                    if !tile.is_paper() || tile.is_washed_out() {
                        continue;
                    }
                    if tile.max <= bright_paper {
                        ring.darker_paper = ring.darker_paper.saturating_add(1);
                    } else if tile.clipped > 0 {
                        ring.clipped_paper = ring.clipped_paper.saturating_add(1);
                    }
                    if tile.has_detail() {
                        ring.detail = ring.detail.saturating_add(1);
                    }
                }
            }
        }
        ring
    }
}

/// Tiles around one washed-out area.
#[derive(Debug, Default)]
struct Ring {
    /// Paper tiles clearly below the glare level.
    darker_paper: usize,
    /// Paper tiles that reach the glare level but keep detail or are only partly clipped.
    clipped_paper: usize,
    /// Tiles with visible detail.
    detail: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::num::f32_to_u8;
    use scanner_core::{ImageBuffer, PixelFormat};

    fn checkerboard(size: u32) -> ImageBuffer {
        let mut img = ImageBuffer::filled(size, size, PixelFormat::Gray8, 0).unwrap();
        for (y, row) in img.rows_mut().enumerate() {
            for (x, v) in row.iter_mut().enumerate() {
                *v = if (x / 4).wrapping_add(y / 4).is_multiple_of(2) {
                    40
                } else {
                    210
                };
            }
        }
        img
    }

    #[test]
    fn sharp_pattern_is_acceptable() {
        let q = assess(&checkerboard(256).view(), &QualityOptions::default()).unwrap();
        assert!(q.is_acceptable(), "{q:?}");
    }

    #[test]
    fn flat_frame_is_blurry() {
        let img = ImageBuffer::filled(256, 256, PixelFormat::Gray8, 128).unwrap();
        let q = assess(&img.view(), &QualityOptions::default()).unwrap();
        assert_eq!(q.issues, vec![QualityIssue::Blurry]);
    }

    #[test]
    fn white_frame_has_glare() {
        let img = ImageBuffer::filled(64, 64, PixelFormat::Rgb8, 255).unwrap();
        let q = assess(&img.view(), &QualityOptions::default()).unwrap();
        assert!(q.issues.contains(&QualityIssue::Glare));
        assert!(q.issues.contains(&QualityIssue::TooBright));
    }

    /// Fills a `w` x `h` rectangle at `(x0, y0)` with `level`.
    fn fill(img: &mut ImageBuffer, (x0, y0): (usize, usize), (w, h): (usize, usize), level: u8) {
        for row in img.rows_mut().skip(y0).take(h) {
            if let Some(span) = row.get_mut(x0..x0.saturating_add(w)) {
                span.fill(level);
            }
        }
    }

    /// The control frame of the glare test in `docs/research/scanner-public-research.md`:
    /// a 640 x 480 desk, a 420 x 400 page and 13 rows of eight 32 x 5 bars,
    /// with an optional 340 x 8 white strip at `strip`.
    fn research_frame(page: u8, strip: Option<(usize, usize)>) -> ImageBuffer {
        let mut img = ImageBuffer::filled(640, 480, PixelFormat::Gray8, 45).unwrap();
        fill(&mut img, (110, 40), (420, 400), page);
        for y in (120..).step_by(20).take(13) {
            for x in (150..).step_by(42).take(8) {
                fill(&mut img, (x, y), (32, 5), 30);
            }
        }
        if let Some(at) = strip {
            fill(&mut img, at, (340, 8), 255);
        }
        img
    }

    fn glare(img: &ImageBuffer) -> bool {
        let q = assess(&img.view(), &QualityOptions::default()).unwrap();
        q.issues.contains(&QualityIssue::Glare)
    }

    #[test]
    fn research_control_is_acceptable() {
        let q = assess(
            &research_frame(235, None).view(),
            &QualityOptions::default(),
        )
        .unwrap();
        assert!(q.is_acceptable(), "{q:?}");
    }

    #[test]
    fn evenly_bright_page_with_visible_print_is_not_glare() {
        let img = research_frame(252, None);
        let q = assess(&img.view(), &QualityOptions::default()).unwrap();
        assert!(q.glare_ratio > 0.4, "{q:?}");
        assert!(!glare(&img), "{q:?}");
    }

    #[test]
    fn strip_over_a_text_row_is_glare() {
        assert!(glare(&research_frame(235, Some((145, 119)))));
    }

    #[test]
    fn strip_of_equal_area_in_the_margin_is_accepted() {
        assert!(!glare(&research_frame(235, Some((145, 60)))));
    }

    #[test]
    fn strip_over_text_is_glare_at_double_resolution() {
        // A 1280 x 960 copy of the hidden-row frame is analysed at 640 x 480.
        let small = research_frame(235, Some((145, 119)));
        let mut big = ImageBuffer::filled(1280, 960, PixelFormat::Gray8, 0).unwrap();
        let view = small.view();
        let source: Vec<&[u8]> = view.rows().collect();
        for (y, row) in big.rows_mut().enumerate() {
            for (x, v) in row.iter_mut().enumerate() {
                *v = source[y / 2][x / 2];
            }
        }
        assert!(glare(&big));
    }

    #[test]
    fn large_highlight_on_blank_paper_is_glare() {
        // A round reflection with a soft edge, a fifth of the frame wide, on a blank page.
        let mut img = ImageBuffer::filled(640, 480, PixelFormat::Gray8, 45).unwrap();
        fill(&mut img, (40, 20), (560, 440), 220);
        for (y, row) in img.rows_mut().enumerate() {
            for (x, v) in row.iter_mut().enumerate() {
                let (dx, dy) = (usize_to_f64(x) - 320.0, usize_to_f64(y) - 240.0);
                let r2 = dx.mul_add(dx, dy * dy) / (150.0 * 150.0);
                let lift = (1.0 - r2).max(0.0) * 120.0;
                *v = f32_to_u8(f64_to_f32(f64::from(*v) + lift));
            }
        }
        assert!(glare(&img));
    }

    #[test]
    fn dark_frame_is_flagged() {
        let img = ImageBuffer::filled(64, 64, PixelFormat::Gray8, 10).unwrap();
        let q = assess(&img.view(), &QualityOptions::default()).unwrap();
        assert!(q.issues.contains(&QualityIssue::TooDark));
    }
}
