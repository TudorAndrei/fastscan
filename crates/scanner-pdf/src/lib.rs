//! PDF generation for scanned pages.
//!
//! [`write_pdf`] places one image per page, either sized to the image or
//! fitted inside a paper size with margins. JPEG input is embedded as is,
//! without re-encoding. [`write_searchable_pdf`] adds an invisible OCR text
//! layer, so that readers can search, select and copy the text.
//!
//! [`PdfOptions`] also selects PDF/A-2b output or AES-256 password
//! protection. [`merge_pdfs`], [`split_pdf`] and [`protect_pdf`] change
//! existing PDFs.

mod archive;
mod edit;
mod text;

use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};

use miniz_oxide::deflate::compress_to_vec_zlib;
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, TextStr};
use scanner_codecs::{ContainerFormat, EncodeFormat, decode, encode, probe};
use scanner_core::num::u32_to_f32;
use scanner_core::{ImageView, Limits, PixelFormat, ScannerError};
use scanner_ocr::OcrResult;

pub use edit::{PageRange, merge_pdfs, page_count, protect_pdf, split_pdf};

/// PostScript points per inch.
const POINTS_PER_INCH: f32 = 72.0;

/// zlib level for lossless pages (0 to 10).
const FLATE_LEVEL: u8 = 6;

/// Largest page side in points (200 in), from ISO 32000-1 Annex C.
/// Readers reject or misread larger pages, and PDF has no exponent notation
/// for the huge numbers that out-of-range options would otherwise produce.
const MAX_PAGE_PT: f32 = 14_400.0;

/// Producer string written to the document information dictionary.
const PRODUCER: &str = concat!("fastscan ", env!("CARGO_PKG_VERSION"));

/// Page size of the output PDF.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(
        tag = "type",
        rename_all = "camelCase",
        rename_all_fields = "camelCase"
    )
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum PdfPageSize {
    /// Each page matches its image at the configured DPI, plus margins.
    #[default]
    FitImage,
    /// ISO A4, 595 x 842 pt.
    A4,
    /// ISO A3, 842 x 1191 pt.
    A3,
    /// US Letter, 612 x 792 pt.
    UsLetter,
    /// US Legal, 612 x 1008 pt.
    UsLegal,
    /// Any size, in points.
    Custom {
        /// Page width in points.
        width_pt: f32,
        /// Page height in points.
        height_pt: f32,
    },
}

impl PdfPageSize {
    /// Returns the portrait page size in points, or `None` for [`PdfPageSize::FitImage`].
    #[must_use]
    pub const fn points(self) -> Option<(f32, f32)> {
        match self {
            Self::FitImage => None,
            Self::A4 => Some((595.0, 842.0)),
            Self::A3 => Some((842.0, 1191.0)),
            Self::UsLetter => Some((612.0, 792.0)),
            Self::UsLegal => Some((612.0, 1008.0)),
            Self::Custom {
                width_pt,
                height_pt,
            } => Some((width_pt, height_pt)),
        }
    }
}

/// How raw page images are compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum ImageCompression {
    /// JPEG at `quality` (1 to 100). Small; best for photos and color pages.
    Jpeg {
        /// Compression quality, 1 to 100.
        quality: u8,
    },
    /// Deflate. Exact; best for black-and-white pages.
    Lossless,
}

impl Default for ImageCompression {
    fn default() -> Self {
        Self::Jpeg {
            quality: EncodeFormat::DEFAULT_JPEG_QUALITY,
        }
    }
}

/// Standard that the output PDF conforms to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum PdfConformance {
    /// Plain PDF 1.7.
    #[default]
    Standard,
    /// PDF/A-2b for long-term archiving: XMP metadata, an sRGB output intent
    /// and embedded fonts. It cannot be encrypted.
    #[cfg_attr(feature = "serde", serde(rename = "pdfA2b"))]
    PdfA2b,
}

/// Passwords for an encrypted PDF.
#[derive(Clone, PartialEq, Eq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct PdfPassword {
    /// Password needed to open the file; must not be empty.
    pub user: String,
    /// Password that controls the security settings; defaults to `user`.
    pub owner: Option<String>,
}

impl fmt::Debug for PdfPassword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PdfPassword")
            .field("user", &"***")
            .field("owner", &self.owner.as_ref().map(|_| "***"))
            .finish()
    }
}

/// Options for [`write_pdf`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(default, rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct PdfOptions {
    /// Page size.
    pub page_size: PdfPageSize,
    /// Margin on every side, in points.
    pub margin_pt: f32,
    /// Image resolution used by [`PdfPageSize::FitImage`].
    pub dpi: f32,
    /// Compression for raw images; JPEG input is always embedded as is.
    pub compression: ImageCompression,
    /// Document title.
    pub title: Option<String>,
    /// Document author.
    pub author: Option<String>,
    /// Output standard.
    pub conformance: PdfConformance,
    /// Encrypts the file with AES-256 when set. Not allowed with PDF/A.
    pub password: Option<PdfPassword>,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            page_size: PdfPageSize::default(),
            margin_pt: 0.0,
            dpi: 200.0,
            compression: ImageCompression::default(),
            title: None,
            author: None,
            conformance: PdfConformance::Standard,
            password: None,
        }
    }
}

/// Image source for one PDF page.
#[derive(Debug, Clone, Copy)]
pub enum PdfPage<'a> {
    /// Raw pixels, compressed according to [`PdfOptions::compression`].
    Image(ImageView<'a>),
    /// Encoded JPEG, PNG or WebP bytes. JPEG is embedded without re-encoding.
    Encoded(&'a [u8]),
}

/// One page of a searchable PDF: the image and, optionally, its OCR result.
///
/// The OCR bounding boxes are in pixels of the page image.
#[derive(Debug, Clone, Copy)]
pub struct SearchablePage<'a> {
    /// The page image.
    pub image: PdfPage<'a>,
    /// Recognised text; `None` leaves the page image-only.
    pub ocr: Option<&'a OcrResult>,
}

impl<'a> From<PdfPage<'a>> for SearchablePage<'a> {
    fn from(image: PdfPage<'a>) -> Self {
        Self { image, ocr: None }
    }
}

/// Image data ready to embed as an image `XObject`.
struct Embedded {
    data: Vec<u8>,
    filter: Filter,
    width: u32,
    height: u32,
    gray: bool,
}

fn embed_raw(
    image: &ImageView<'_>,
    compression: ImageCompression,
) -> Result<Embedded, ScannerError> {
    let flat = match image.format() {
        PixelFormat::Rgba8 => image.to_rgb(),
        _ => image.to_buffer(),
    };
    let gray = flat.format() == PixelFormat::Gray8;
    let (data, filter) = match compression {
        ImageCompression::Jpeg { quality } => (
            encode(&flat.view(), EncodeFormat::Jpeg { quality })?,
            Filter::DctDecode,
        ),
        ImageCompression::Lossless => (
            compress_to_vec_zlib(flat.data(), FLATE_LEVEL),
            Filter::FlateDecode,
        ),
    };
    Ok(Embedded {
        data,
        filter,
        width: flat.width(),
        height: flat.height(),
        gray,
    })
}

fn embed(page: &PdfPage<'_>, options: &PdfOptions) -> Result<Embedded, ScannerError> {
    match *page {
        PdfPage::Image(ref view) => embed_raw(view, options.compression),
        PdfPage::Encoded(bytes) => {
            let info = probe(bytes)?;
            if info.container == ContainerFormat::Jpeg && info.format != PixelFormat::Rgba8 {
                Ok(Embedded {
                    data: bytes.to_vec(),
                    filter: Filter::DctDecode,
                    width: info.width,
                    height: info.height,
                    gray: info.format == PixelFormat::Gray8,
                })
            } else {
                let image = decode(bytes, &Limits::new())?;
                embed_raw(&image.view(), options.compression)
            }
        }
    }
}

/// Writes `img` as an image `XObject`.
fn write_image(pdf: &mut Pdf, id: Ref, img: &Embedded) -> Result<(), ScannerError> {
    let mut xobject = pdf.image_xobject(id, &img.data);
    xobject.filter(img.filter);
    xobject.width(i32::try_from(img.width).map_err(|_| ScannerError::PdfGenerationFailed)?);
    xobject.height(i32::try_from(img.height).map_err(|_| ScannerError::PdfGenerationFailed)?);
    if img.gray {
        xobject.color_space().device_gray();
    } else {
        xobject.color_space().device_rgb();
    }
    xobject.bits_per_component(8);
    xobject.finish();
    Ok(())
}

/// Sequential PDF object ids.
struct Ids(i32);

impl Ids {
    fn next(&mut self) -> Result<Ref, ScannerError> {
        self.0 = self
            .0
            .checked_add(1)
            .ok_or(ScannerError::PdfGenerationFailed)?;
        Ok(Ref::new(self.0))
    }
}

/// Returns `(page_width, page_height, x, y, draw_width, draw_height)` in points.
fn layout(width: u32, height: u32, options: &PdfOptions) -> (f32, f32, f32, f32, f32, f32) {
    let margin = options.margin_pt.max(0.0);
    let (iw, ih) = (u32_to_f32(width), u32_to_f32(height));
    if let Some((pw, ph)) = options.page_size.points() {
        // Turn the paper to match the image orientation.
        let (pw, ph) = if (iw > ih) == (pw > ph) {
            (pw, ph)
        } else {
            (ph, pw)
        };
        let (bw, bh) = (
            2.0f32.mul_add(-margin, pw).max(1.0),
            2.0f32.mul_add(-margin, ph).max(1.0),
        );
        let scale = (bw / iw).min(bh / ih);
        let (dw, dh) = (iw * scale, ih * scale);
        (pw, ph, (pw - dw) / 2.0, (ph - dh) / 2.0, dw, dh)
    } else {
        let dpi = if options.dpi > 0.0 {
            options.dpi
        } else {
            PdfOptions::default().dpi
        };
        let (dw, dh) = (iw * POINTS_PER_INCH / dpi, ih * POINTS_PER_INCH / dpi);
        (
            2.0f32.mul_add(margin, dw),
            2.0f32.mul_add(margin, dh),
            margin,
            margin,
            dw,
            dh,
        )
    }
}

/// Writes a PDF with one image per page.
///
/// # Errors
///
/// - [`ScannerError::PdfGenerationFailed`] if `pages` is empty or too long,
///   or if the page size, margin or DPI give a page side that is not
///   finite, positive and at most 14,400 pt (200 in).
/// - [`ScannerError::InvalidOptions`] for PDF/A with a password, or an
///   invalid password.
/// - [`ScannerError::EncodingFailed`] or [`ScannerError::UnsupportedFormat`]
///   if a page image cannot be read or compressed.
pub fn write_pdf(pages: &[PdfPage<'_>], options: &PdfOptions) -> Result<Vec<u8>, ScannerError> {
    let pages: Vec<SearchablePage<'_>> = pages.iter().copied().map(SearchablePage::from).collect();
    write_searchable_pdf(&pages, options)
}

/// Checks that the options can be honoured together.
fn validate(options: &PdfOptions) -> Result<(), ScannerError> {
    if let Some(password) = &options.password {
        if options.conformance == PdfConformance::PdfA2b {
            return Err(ScannerError::InvalidOptions(
                "PDF/A does not allow encryption",
            ));
        }
        edit::validate_password(password)?;
    }
    Ok(())
}

/// Writes a PDF with one image per page and an invisible text layer on the
/// pages that have an OCR result.
///
/// The text is drawn in rendering mode 3 (invisible) with an embedded
/// subset of Noto Sans, word by word over the word boxes (or line by line
/// where a line has no words). A `ToUnicode` map makes copy and search
/// return the recognised text, including the Romanian diacritics.
///
/// # Errors
///
/// See [`write_pdf`].
pub fn write_searchable_pdf(
    pages: &[SearchablePage<'_>],
    options: &PdfOptions,
) -> Result<Vec<u8>, ScannerError> {
    validate(options)?;
    if pages.is_empty() {
        return Err(ScannerError::PdfGenerationFailed);
    }
    let mut ids = Ids(0);
    let catalog_id = ids.next()?;
    let tree_id = ids.next()?;
    let info_id = ids.next()?;
    let mut page_ids = Vec::with_capacity(pages.len());
    let mut pdf = Pdf::new();
    let mut file_hash = DefaultHasher::new();

    let font = text::TextFont::new(pages.iter().filter_map(|p| p.ocr))?;
    let font_id = match &font {
        Some(font) => Some(font.write(&mut pdf, || ids.next())?),
        None => None,
    };

    for page in pages {
        let img = embed(&page.image, options)?;
        img.data.hash(&mut file_hash);
        let (page_id, content_id, image_id) = (ids.next()?, ids.next()?, ids.next()?);
        page_ids.push(page_id);
        let (pw, ph, x, y, dw, dh) = layout(img.width, img.height, options);
        // A NaN, empty or oversized box would make the page unreadable.
        let finite = [pw, ph, x, y, dw, dh].iter().all(|v| v.is_finite());
        let page_ok = (f32::MIN_POSITIVE..=MAX_PAGE_PT).contains(&pw)
            && (f32::MIN_POSITIVE..=MAX_PAGE_PT).contains(&ph);
        if !finite || !page_ok || dw <= 0.0 || dh <= 0.0 {
            return Err(ScannerError::PdfGenerationFailed);
        }
        let name = Name(b"Im0");
        let text_layer = font.as_ref().zip(font_id).zip(page.ocr);

        let mut writer = pdf.page(page_id);
        writer
            .parent(tree_id)
            .media_box(Rect::new(0.0, 0.0, pw, ph))
            .contents(content_id);
        let mut resources = writer.resources();
        resources.x_objects().pair(name, image_id);
        if let Some(((_, font_id), _)) = text_layer {
            resources.fonts().pair(text::FONT_RESOURCE, font_id);
        }
        resources.finish();
        writer.finish();

        write_image(&mut pdf, image_id, &img)?;

        let mut content = Content::new();
        content.save_state();
        content.transform([dw, 0.0, 0.0, dh, x, y]);
        content.x_object(name);
        content.restore_state();
        if let Some(((font, _), ocr)) = text_layer {
            let place = text::Placement {
                image_width: u32_to_f32(img.width),
                image_height: u32_to_f32(img.height),
                x,
                y,
                width: dw,
                height: dh,
            };
            font.draw(&mut content, ocr, &place);
        }
        pdf.stream(content_id, &content.finish());
    }

    let archive = if options.conformance == PdfConformance::PdfA2b {
        let xmp = archive::xmp(
            options.title.as_deref(),
            options.author.as_deref(),
            PRODUCER,
        );
        Some(archive::ArchiveRefs::write(&mut pdf, || ids.next(), &xmp)?)
    } else {
        None
    };

    let mut catalog = pdf.catalog(catalog_id);
    catalog.pages(tree_id);
    if let Some(archive) = archive {
        archive.link(&mut catalog);
    }
    catalog.finish();
    let count = i32::try_from(page_ids.len()).map_err(|_| ScannerError::PdfGenerationFailed)?;
    pdf.pages(tree_id).kids(page_ids).count(count);
    let mut info = pdf.document_info(info_id);
    info.producer(TextStr(PRODUCER));
    if let Some(title) = &options.title {
        title.hash(&mut file_hash);
        info.title(TextStr(title));
    }
    if let Some(author) = &options.author {
        author.hash(&mut file_hash);
        info.author(TextStr(author));
    }
    info.finish();
    let id = Hasher::finish(&file_hash).to_be_bytes().repeat(2);
    pdf.set_file_id((id.clone(), id));
    let bytes = pdf.finish();
    match &options.password {
        Some(password) => protect_pdf(&bytes, password),
        None => Ok(bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scanner_core::ImageBuffer;

    fn count(haystack: &[u8], needle: &[u8]) -> usize {
        haystack
            .windows(needle.len())
            .filter(|w| *w == needle)
            .count()
    }

    #[test]
    fn writes_multi_page_document() {
        let color = ImageBuffer::filled(200, 300, PixelFormat::Rgb8, 220).unwrap();
        let gray = ImageBuffer::filled(300, 200, PixelFormat::Gray8, 30).unwrap();
        let jpeg = encode(&color.view(), EncodeFormat::default()).unwrap();
        let pages = [
            PdfPage::Image(color.view()),
            PdfPage::Image(gray.view()),
            PdfPage::Encoded(&jpeg),
        ];
        let options = PdfOptions {
            title: Some("Receipt".into()),
            ..PdfOptions::default()
        };
        let pdf = write_pdf(&pages, &options).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert_eq!(count(&pdf, b"/Type /Page\n"), 3);
        assert_eq!(count(&pdf, b"/Count 3"), 1);
        assert_eq!(count(&pdf, b"/DeviceGray"), 1);
        assert_eq!(count(&pdf, b"(Receipt)"), 1);
        assert!(pdf.ends_with(b"%%EOF") || pdf.ends_with(b"%%EOF\n"));
    }

    #[test]
    fn jpeg_input_is_embedded_unchanged() {
        let img = ImageBuffer::filled(64, 64, PixelFormat::Rgb8, 120).unwrap();
        let jpeg = encode(&img.view(), EncodeFormat::default()).unwrap();
        let pdf = write_pdf(&[PdfPage::Encoded(&jpeg)], &PdfOptions::default()).unwrap();
        assert_eq!(count(&pdf, &jpeg), 1);
    }

    #[test]
    fn empty_document_is_an_error() {
        assert_eq!(
            write_pdf(&[], &PdfOptions::default()),
            Err(ScannerError::PdfGenerationFailed)
        );
    }

    #[test]
    fn page_geometry_that_is_not_finite_and_positive_is_an_error() {
        let img = ImageBuffer::filled(16, 16, PixelFormat::Gray8, 128).unwrap();
        let custom = |width_pt, height_pt| PdfOptions {
            page_size: PdfPageSize::Custom {
                width_pt,
                height_pt,
            },
            ..PdfOptions::default()
        };
        let bad = [
            custom(0.0, 0.0),
            custom(-595.0, 842.0),
            custom(f32::NAN, 842.0),
            custom(f32::INFINITY, 842.0),
            custom(20_000.0, 842.0),
            PdfOptions {
                dpi: f32::INFINITY,
                ..PdfOptions::default()
            },
            PdfOptions {
                dpi: 1e-38,
                ..PdfOptions::default()
            },
            PdfOptions {
                margin_pt: f32::INFINITY,
                ..PdfOptions::default()
            },
        ];
        for options in bad {
            assert_eq!(
                write_pdf(&[PdfPage::Image(img.view())], &options),
                Err(ScannerError::PdfGenerationFailed),
                "{options:?}"
            );
        }
    }

    #[test]
    fn fits_landscape_image_on_rotated_a4_with_margins() {
        let options = PdfOptions {
            page_size: PdfPageSize::A4,
            margin_pt: 36.0,
            ..PdfOptions::default()
        };
        let (pw, ph, x, y, dw, dh) = layout(2000, 1000, &options);
        assert_eq!((pw, ph), (842.0, 595.0));
        assert!((dw - 770.0).abs() < 1e-3 && (dh - 385.0).abs() < 1e-3);
        assert!((x - 36.0).abs() < 1e-3 && (y - 105.0).abs() < 1e-3);
    }

    #[test]
    fn fit_image_uses_dpi() {
        let (pw, ph, ..) = layout(
            200,
            400,
            &PdfOptions {
                dpi: 100.0,
                ..PdfOptions::default()
            },
        );
        assert!((pw - 144.0).abs() < 1e-3 && (ph - 288.0).abs() < 1e-3);
    }
}
