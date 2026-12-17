//! Invisible OCR text layer: an embedded, subsetted font and the text drawn with it.
//!
//! Each distinct character in the document gets its own CID (1, 2, 3, ...).
//! A `CIDToGIDMap` stream maps every CID to a glyph of the embedded font and
//! a `ToUnicode` `CMap` maps it back to the character, so copy and search
//! return the recognised text. A character that the font does not cover is
//! drawn with the space glyph; the text is invisible (rendering mode 3), and
//! `ToUnicode` still gives the right character.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use miniz_oxide::deflate::compress_to_vec_zlib;
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, TextRenderingMode, UnicodeCmap};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str};
use scanner_core::{BoundingBox, ScannerError};
use scanner_ocr::OcrResult;
use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::Metrics;
use skrifa::{FontRef, MetadataProvider};
use subsetter::GlyphRemapper;

/// Noto Sans Regular, reduced to Latin, Latin-1, Latin Extended-A, the
/// Romanian comma-below letters and common punctuation (see `assets/README.md`).
static FONT: &[u8] = include_bytes!("../assets/NotoSans-Latin.ttf");

/// PostScript name of [`FONT`].
const FONT_NAME: &str = "NotoSans-Regular";

/// Resource name of the text-layer font on every page.
pub const FONT_RESOURCE: Name<'static> = Name(b"F0");

/// zlib level for the font streams.
const FLATE_LEVEL: u8 = 6;

/// Character collection for an Identity-H CID font.
const SYSTEM_INFO: SystemInfo<'static> = SystemInfo {
    registry: Str(b"Adobe"),
    ordering: Str(b"Identity"),
    supplement: 0,
};

/// Where a page image is drawn, in points, and its size in pixels.
#[derive(Debug, Clone, Copy)]
pub struct Placement {
    /// Image width in pixels.
    pub image_width: f32,
    /// Image height in pixels.
    pub image_height: f32,
    /// Left edge of the image on the page.
    pub x: f32,
    /// Bottom edge of the image on the page.
    pub y: f32,
    /// Drawn width.
    pub width: f32,
    /// Drawn height.
    pub height: f32,
}

/// One run of text at one position: a word, or a whole line without word boxes.
struct Run<'a> {
    text: &'a str,
    bounds: BoundingBox,
    /// Add a space after the run, so extracted text keeps word breaks.
    trailing_space: bool,
}

/// Calls `f` for every positioned run of `result`, in reading order.
fn for_each_run<'a>(result: &'a OcrResult, mut f: impl FnMut(Run<'a>)) {
    for block in &result.blocks {
        for line in &block.lines {
            if line.words.is_empty() {
                f(Run {
                    text: &line.text,
                    bounds: line.bounds,
                    trailing_space: false,
                });
                continue;
            }
            let last = line.words.len().saturating_sub(1);
            for (index, word) in line.words.iter().enumerate() {
                f(Run {
                    text: &word.text,
                    bounds: word.bounds,
                    trailing_space: index != last,
                });
            }
        }
    }
}

/// Characters that can go in the text layer.
const fn drawable(c: char) -> bool {
    !c.is_control()
}

/// The text-layer font of one document.
pub struct TextFont {
    /// Font-wide metrics in font units.
    metrics: Metrics,
    /// CID of each character.
    cids: BTreeMap<char, u16>,
    /// Glyph of each CID in the original font, in CID order starting at 1.
    glyphs: Vec<u16>,
    /// Advance width of each CID in thousandths of the font size.
    widths: Vec<f32>,
}

impl TextFont {
    /// Collects the characters of `results`; `None` if there is no text to draw.
    ///
    /// # Errors
    ///
    /// [`ScannerError::PdfGenerationFailed`] if the font cannot be read or the
    /// document has more distinct characters than a CID font can address.
    pub fn new<'a>(
        results: impl IntoIterator<Item = &'a OcrResult>,
    ) -> Result<Option<Self>, ScannerError> {
        let mut chars = BTreeMap::new();
        for result in results {
            for_each_run(result, |run| {
                for c in run.text.chars().filter(|c| drawable(*c)) {
                    chars.insert(c, 0u16);
                }
            });
        }
        if chars.is_empty() {
            return Ok(None);
        }
        chars.insert(' ', 0);
        let font = FontRef::new(FONT).map_err(|_| ScannerError::PdfGenerationFailed)?;
        let charmap = font.charmap();
        let advances = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        let units_per_em = f32::from(metrics.units_per_em.max(1));
        let space = charmap.map(' ').ok_or(ScannerError::PdfGenerationFailed)?;
        let mut glyphs = Vec::with_capacity(chars.len());
        let mut widths = Vec::with_capacity(chars.len());
        for (c, cid) in &mut chars {
            let glyph = charmap.map(*c).unwrap_or(space);
            glyphs.push(
                u16::try_from(glyph.to_u32()).map_err(|_| ScannerError::PdfGenerationFailed)?,
            );
            widths.push(advances.advance_width(glyph).unwrap_or(0.0) * 1000.0 / units_per_em);
            *cid = u16::try_from(glyphs.len()).map_err(|_| ScannerError::PdfGenerationFailed)?;
        }
        Ok(Some(Self {
            metrics,
            cids: chars,
            glyphs,
            widths,
        }))
    }

    /// Scales font units to thousandths of the font size.
    fn scaled(&self, value: f32) -> f32 {
        value * 1000.0 / f32::from(self.metrics.units_per_em.max(1))
    }

    /// A subset tag such as `ABCDEF+`, derived from the characters so that
    /// equal documents get equal output.
    fn base_font(&self) -> String {
        let mut hasher = DefaultHasher::new();
        self.cids.keys().for_each(|c| c.hash(&mut hasher));
        let mut hash = Hasher::finish(&hasher);
        let mut name = String::with_capacity(FONT_NAME.len().saturating_add(7));
        for _ in 0..6 {
            let letter = u8::try_from(hash.checked_rem(26).unwrap_or(0)).unwrap_or(0);
            name.push(char::from(b'A'.saturating_add(letter)));
            hash = hash.checked_div(26).unwrap_or(0);
        }
        name.push('+');
        name.push_str(FONT_NAME);
        name
    }

    /// Writes the font objects and returns the `Type0` font reference.
    ///
    /// # Errors
    ///
    /// [`ScannerError::PdfGenerationFailed`] if subsetting fails or ids run out.
    pub fn write(
        &self,
        pdf: &mut Pdf,
        mut next_id: impl FnMut() -> Result<Ref, ScannerError>,
    ) -> Result<Ref, ScannerError> {
        let (type0_id, cid_font_id, descriptor_id) = (next_id()?, next_id()?, next_id()?);
        let (file_id, cmap_id, gid_map_id) = (next_id()?, next_id()?, next_id()?);
        let base_font = self.base_font();
        let base_font = Name(base_font.as_bytes());

        let mut remapper = GlyphRemapper::new();
        let mut gid_map = Vec::with_capacity(self.glyphs.len().saturating_add(1).saturating_mul(2));
        gid_map.extend_from_slice(&[0, 0]);
        for glyph in &self.glyphs {
            gid_map.extend_from_slice(&remapper.remap(*glyph).to_be_bytes());
        }
        let subset =
            subsetter::subset(FONT, 0, &remapper).map_err(|_| ScannerError::PdfGenerationFailed)?;

        pdf.type0_font(type0_id)
            .base_font(base_font)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(cid_font_id)
            .to_unicode(cmap_id);

        let mut cid_font = pdf.cid_font(cid_font_id);
        cid_font
            .subtype(CidFontType::Type2)
            .base_font(base_font)
            .system_info(SYSTEM_INFO)
            .font_descriptor(descriptor_id)
            .default_width(0.0)
            .cid_to_gid_map_stream(gid_map_id);
        cid_font
            .widths()
            .consecutive(1, self.widths.iter().copied());
        cid_font.finish();

        let m = &self.metrics;
        let bbox = m.bounds.unwrap_or_default();
        let ascent = self.scaled(m.ascent);
        pdf.font_descriptor(descriptor_id)
            .name(base_font)
            .flags(FontFlags::SYMBOLIC)
            .bbox(Rect::new(
                self.scaled(bbox.x_min),
                self.scaled(bbox.y_min),
                self.scaled(bbox.x_max),
                self.scaled(bbox.y_max),
            ))
            .italic_angle(m.italic_angle)
            .ascent(ascent)
            .descent(self.scaled(m.descent))
            .cap_height(m.cap_height.map_or(ascent, |h| self.scaled(h)))
            .stem_v(80.0)
            .font_file2(file_id);

        let font_data = compress_to_vec_zlib(&subset, FLATE_LEVEL);
        pdf.stream(file_id, &font_data)
            .filter(Filter::FlateDecode)
            .pair(
                Name(b"Length1"),
                i32::try_from(subset.len()).map_err(|_| ScannerError::PdfGenerationFailed)?,
            );

        let mut cmap = UnicodeCmap::<u16>::new(Name(b"fastscan-UTF16"), SYSTEM_INFO);
        for (c, cid) in &self.cids {
            cmap.pair(*cid, *c);
        }
        pdf.cmap(cmap_id, &cmap.finish());

        let gid_map = compress_to_vec_zlib(&gid_map, FLATE_LEVEL);
        pdf.stream(gid_map_id, &gid_map).filter(Filter::FlateDecode);
        Ok(type0_id)
    }

    /// Encodes `text` as two-byte CIDs and returns its natural width in
    /// thousandths of the font size.
    fn encode(&self, text: &str, trailing_space: bool, out: &mut Vec<u8>) -> f32 {
        out.clear();
        let mut width = 0.0;
        for c in text.chars().filter(|c| drawable(*c)) {
            if let Some(cid) = self.cids.get(&c) {
                out.extend_from_slice(&cid.to_be_bytes());
                width += self.width_of(*cid);
            }
        }
        if trailing_space
            && !out.is_empty()
            && let Some(cid) = self.cids.get(&' ')
        {
            out.extend_from_slice(&cid.to_be_bytes());
        }
        width
    }

    /// Advance width of `cid` in thousandths of the font size.
    fn width_of(&self, cid: u16) -> f32 {
        usize::from(cid)
            .checked_sub(1)
            .and_then(|index| self.widths.get(index))
            .copied()
            .unwrap_or(0.0)
    }

    /// Draws the invisible text of `result` over an image placed at `place`.
    pub fn draw(&self, content: &mut Content, result: &OcrResult, place: &Placement) {
        if place.image_width <= 0.0 || place.image_height <= 0.0 {
            return;
        }
        let sx = place.width / place.image_width;
        let sy = place.height / place.image_height;
        let ascender = self.scaled(self.metrics.ascent) / 1000.0;
        let descender = self.scaled(self.metrics.descent) / 1000.0;
        let line_height = (ascender - descender).max(f32::EPSILON);

        content.begin_text();
        content.set_text_rendering_mode(TextRenderingMode::Invisible);
        let mut bytes = Vec::new();
        for_each_run(result, |run| {
            let b = run.bounds;
            if ![b.x, b.y, b.width, b.height].iter().all(|v| v.is_finite())
                || b.width <= 0.0
                || b.height <= 0.0
            {
                return;
            }
            let natural = self.encode(run.text, run.trailing_space, &mut bytes);
            if bytes.is_empty() || natural <= 0.0 {
                return;
            }
            let height = b.height * sy;
            let size = height / line_height;
            let left = b.x.mul_add(sx, place.x);
            let bottom = (b.y + b.height).mul_add(-sy, place.y + place.height);
            let baseline = descender.mul_add(-size, bottom);
            let scaling = 100.0 * (b.width * sx) / (natural / 1000.0 * size);
            content.set_font(FONT_RESOURCE, size);
            content.set_horizontal_scaling(scaling);
            content.set_text_matrix([1.0, 0.0, 0.0, 1.0, left, baseline]);
            content.show(Str(&bytes));
        });
        content.end_text();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_ocr::{TextBlock, TextLine, TextWord};

    fn word(text: &str, x: f32) -> TextWord {
        TextWord {
            text: text.into(),
            bounds: BoundingBox {
                x,
                y: 10.0,
                width: 40.0,
                height: 12.0,
            },
            confidence: None,
        }
    }

    fn page(words: Vec<TextWord>) -> OcrResult {
        OcrResult {
            blocks: vec![TextBlock {
                lines: vec![TextLine {
                    words,
                    ..TextLine::default()
                }],
                ..TextBlock::default()
            }],
            ..OcrResult::default()
        }
    }

    #[test]
    fn font_covers_romanian_diacritics() {
        let charmap = FontRef::new(FONT).unwrap().charmap();
        for c in "ăâîșțĂÂÎȘȚşţäöüßéèçñàìòœ€„”".chars() {
            assert!(charmap.map(c).is_some(), "no glyph for {c}");
        }
    }

    #[test]
    fn every_character_gets_its_own_cid() {
        let result = page(vec![word("Țară", 0.0), word("日", 50.0)]);
        let font = TextFont::new([&result]).unwrap().unwrap();
        // Ț, a, r, ă, 日 and the space.
        assert_eq!(font.cids.len(), 6);
        assert_eq!(font.glyphs.len(), 6);
        let mut bytes = Vec::new();
        assert!(font.encode("Țară", true, &mut bytes) > 0.0);
        assert_eq!(bytes.len(), 10);
    }

    #[test]
    fn empty_results_need_no_font() {
        assert!(TextFont::new([&OcrResult::default()]).unwrap().is_none());
    }
}
