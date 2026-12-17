//! `fastscan`: scan document photos from the command line.

mod models;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use scanner_engine::codecs::EncodeFormat;
use scanner_engine::core::Quadrilateral;
use scanner_engine::core::num::u32_to_f32;
use scanner_engine::enhance::{ClaheParams, EnhanceMode, EnhancementOptions};
use scanner_engine::extract::PageSize;
use scanner_engine::geometry::{Dewarp, Interpolation, PageAspect, RectifyOptions, Rotation};
use scanner_engine::ocr::OcrResult;
use scanner_engine::pdf::{
    ImageCompression, PageRange, PdfConformance, PdfOptions, PdfPage, PdfPageSize, PdfPassword,
    SearchablePage,
};
use scanner_engine::{ScanOptions, ScannerEngine};
use scanner_ocr::{CancellationToken, Language, OcrEngine as _, OcrOptions};
use serde::Serialize;

#[derive(Debug, Parser)]
#[command(
    name = "fastscan",
    version,
    about = "Turn photos of documents into clean scans and PDFs"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print ranked document candidates as JSON, with corners refined at full resolution.
    Detect {
        /// Photo to analyse (JPEG, PNG or WebP).
        input: PathBuf,
    },
    /// Print blur, glare and exposure measurements as JSON.
    Quality {
        /// Photo to analyse.
        input: PathBuf,
    },
    /// Detect, flatten and enhance one photo.
    Scan {
        /// Photo to scan.
        input: PathBuf,
        /// Output image; the extension selects JPEG, PNG or WebP.
        #[arg(short, long)]
        output: PathBuf,
        #[command(flatten)]
        page: PageArgs,
    },
    /// Scan several photos into one PDF.
    Pdf {
        /// Photos to scan, one page each, in order.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Output PDF file.
        #[arg(short, long)]
        output: PathBuf,
        #[command(flatten)]
        page: PageArgs,
        /// Paper size of the PDF pages.
        #[arg(long, value_enum, default_value_t = Paper::Fit)]
        paper: Paper,
        /// Margin around each image, in points (1/72 inch).
        #[arg(long, default_value_t = 0.0)]
        margin: f32,
        /// Document title.
        #[arg(long)]
        title: Option<String>,
        /// JSON array with one OCR result (or null) per input, in pixels of
        /// the scanned page; adds an invisible, searchable text layer.
        #[arg(long)]
        ocr: Option<PathBuf>,
        /// Write PDF/A-2b for archiving (cannot be combined with --password).
        #[arg(long, conflicts_with_all = ["password", "owner_password"])]
        pdfa: bool,
        #[command(flatten)]
        protection: ProtectionArgs,
    },
    /// Merge PDF files into one, in order.
    Merge {
        /// PDF files to merge.
        #[arg(required = true, num_args = 2..)]
        inputs: Vec<PathBuf>,
        /// Output PDF file.
        #[arg(short, long)]
        output: PathBuf,
        #[command(flatten)]
        protection: ProtectionArgs,
    },
    /// Split a PDF into one file per page range.
    Split {
        /// PDF file to split.
        input: PathBuf,
        /// Page ranges, for example `1-2,3,4-7`.
        // `::std::vec::Vec` makes clap parse the whole list as one value.
        #[arg(long, value_parser = parse_ranges)]
        pages: ::std::vec::Vec<PageRange>,
        /// Output directory; files are named `<input>-<first>-<last>.pdf`.
        #[arg(short, long)]
        output: PathBuf,
        #[command(flatten)]
        protection: ProtectionArgs,
    },
    /// Recognize the text in a photo or scanned page and print it.
    Ocr {
        /// Image to read (JPEG, PNG or WebP); a flat, upright page works best.
        input: PathBuf,
        /// Print the full result (blocks, lines, words, boxes) as JSON.
        #[arg(long)]
        json: bool,
        /// Expected languages, most likely first (comma-separated).
        #[arg(long, value_enum, value_delimiter = ',')]
        lang: Vec<Lang>,
        /// Model directory; default `$FASTSCAN_MODELS_DIR` or the user cache directory.
        #[arg(long)]
        models_dir: Option<PathBuf>,
    },
    /// Name the document type (receipt, invoice, contract, business card,
    /// book, handwritten note or other) from its text; prints JSON.
    Classify {
        #[command(flatten)]
        text: TextSource,
        /// First page size in pixels, for example `400x1400`, when --ocr is
        /// used (images give their own size).
        #[arg(long, value_parser = parse_page_size)]
        page_size: Option<PageSize>,
    },
    /// Read the fields of a receipt (merchant, date, total, taxes, items); prints JSON.
    Receipt {
        #[command(flatten)]
        text: TextSource,
    },
    /// Manage the OCR model files.
    Models {
        #[command(subcommand)]
        command: ModelsCommand,
    },
}

#[derive(Debug, Subcommand)]
enum ModelsCommand {
    /// Download the OCR models and check their size and SHA-256 digest.
    Download {
        /// Model directory; default `$FASTSCAN_MODELS_DIR` or the user cache directory.
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Print the model directory.
    Dir,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Lang {
    En,
    Ro,
    De,
    Fr,
    Es,
    It,
}

impl From<Lang> for Language {
    fn from(lang: Lang) -> Self {
        match lang {
            Lang::En => Self::English,
            Lang::Ro => Self::Romanian,
            Lang::De => Self::German,
            Lang::Fr => Self::French,
            Lang::Es => Self::Spanish,
            Lang::It => Self::Italian,
        }
    }
}

/// Where the text of a document comes from: images to recognize, or OCR JSON.
#[derive(Debug, clap::Args)]
struct TextSource {
    /// Photos or scanned pages of one document, in page order. Their text is
    /// recognized first, which needs the OCR models.
    #[arg(conflicts_with = "ocr")]
    inputs: Vec<PathBuf>,
    /// JSON file with one OCR result or an array of them (as `fastscan ocr
    /// --json` prints), instead of images.
    #[arg(long)]
    ocr: Option<PathBuf>,
    /// Expected languages for recognition, most likely first (comma-separated).
    #[arg(long, value_enum, value_delimiter = ',')]
    lang: Vec<Lang>,
    /// Model directory; default `$FASTSCAN_MODELS_DIR` or the user cache directory.
    #[arg(long)]
    models_dir: Option<PathBuf>,
}

impl TextSource {
    /// The OCR result of each page, and the first page size if it is known.
    fn pages(&self, engine: &ScannerEngine) -> Result<(Vec<OcrResult>, Option<PageSize>)> {
        if let Some(path) = &self.ocr {
            let json = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
            let value: serde_json::Value = serde_json::from_slice(&json)
                .with_context(|| format!("parsing {}", path.display()))?;
            let pages = if value.is_array() {
                serde_json::from_value(value)
            } else {
                serde_json::from_value(value).map(|page| vec![page])
            }
            .with_context(|| format!("{} is not an OCR result", path.display()))?;
            return Ok((pages, None));
        }
        if self.inputs.is_empty() {
            bail!("give images of the document or an --ocr file");
        }
        let mut ocr = models::load_engine(&models::models_dir(self.models_dir.clone())?)?;
        let options = OcrOptions {
            languages: self.lang.iter().copied().map(Language::from).collect(),
        };
        let mut pages = Vec::with_capacity(self.inputs.len());
        let mut size = None;
        for input in &self.inputs {
            let image = read_image(engine, input)?;
            size.get_or_insert_with(|| PageSize {
                width: u32_to_f32(image.width()),
                height: u32_to_f32(image.height()),
            });
            pages.push(
                ocr.recognize(&image.view(), &options, &CancellationToken::new())
                    .with_context(|| format!("reading text in {}", input.display()))?,
            );
        }
        Ok((pages, size))
    }
}

/// Prints the classification of a document; `page_size` overrides the image size.
fn classify(engine: &ScannerEngine, text: &TextSource, page_size: Option<PageSize>) -> Result<()> {
    let (pages, size) = text.pages(engine)?;
    print_json(&engine.classify(&pages, page_size.or(size)))
}

fn parse_page_size(text: &str) -> Result<PageSize, String> {
    let (width, height) = text
        .split_once(['x', 'X'])
        .ok_or_else(|| "expected WIDTHxHEIGHT, for example 400x1400".to_owned())?;
    let number = |s: &str| {
        s.trim()
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0)
            .ok_or_else(|| format!("{s:?} is not a positive number"))
    };
    Ok(PageSize {
        width: number(width)?,
        height: number(height)?,
    })
}

#[derive(Debug, clap::Args)]
struct ProtectionArgs {
    /// Encrypt the output with AES-256; this password opens it. Note that
    /// other users on this machine can see command-line arguments.
    #[arg(long)]
    password: Option<String>,
    /// Owner password for the security settings (default: the --password value).
    #[arg(long, requires = "password")]
    owner_password: Option<String>,
}

impl ProtectionArgs {
    fn password(&self) -> Option<PdfPassword> {
        self.password.as_ref().map(|user| PdfPassword {
            user: user.clone(),
            owner: self.owner_password.clone(),
        })
    }

    /// Encrypts `pdf` if a password was given.
    fn apply(&self, engine: &ScannerEngine, pdf: Vec<u8>) -> Result<Vec<u8>> {
        match self.password() {
            Some(password) => Ok(engine.protect_pdf(&pdf, &password)?),
            None => Ok(pdf),
        }
    }
}

#[derive(Debug, clap::Args)]
struct PageArgs {
    /// Enhancement preset.
    #[arg(long, value_enum, default_value_t = Mode::Auto)]
    mode: Mode,
    /// Raise local contrast with CLAHE after the preset.
    #[arg(long)]
    clahe: bool,
    /// CLAHE tiles along each side of the page (1 to 64) [default: 8].
    #[arg(long, requires = "clahe", value_parser = clap::value_parser!(u32).range(1..=64))]
    clahe_grid: Option<u32>,
    /// CLAHE clip limit, as a multiple of the mean histogram bin [default: 2].
    #[arg(long, requires = "clahe")]
    clahe_clip: Option<f32>,
    /// Output aspect ratio.
    #[arg(long, value_enum, default_value_t = Aspect::Auto)]
    aspect: Aspect,
    /// Clockwise rotation in degrees (0, 90, 180 or 270).
    #[arg(long, default_value = "0", value_parser = parse_rotation)]
    rotate: Rotation,
    /// Corners as `x1,y1,x2,y2,x3,y3,x4,y4` in pixels, any order; skips detection.
    #[arg(long, value_parser = parse_corners)]
    corners: Option<Quadrilateral>,
    /// Use bicubic instead of bilinear interpolation.
    #[arg(long)]
    bicubic: bool,
    /// Curved book page correction: auto corrects only a visibly curved page.
    #[arg(long, value_enum, default_value_t = DewarpArg::Off)]
    dewarp: DewarpArg,
    /// JPEG quality for image output and PDF pages.
    #[arg(long, default_value_t = EncodeFormat::DEFAULT_JPEG_QUALITY, value_parser = clap::value_parser!(u8).range(1..=100))]
    quality: u8,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Mode {
    Original,
    Auto,
    Grayscale,
    Bw,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum DewarpArg {
    Off,
    Auto,
    On,
}

impl From<DewarpArg> for Dewarp {
    fn from(dewarp: DewarpArg) -> Self {
        match dewarp {
            DewarpArg::Off => Self::Off,
            DewarpArg::Auto => Self::Auto,
            DewarpArg::On => Self::On,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Aspect {
    Auto,
    A4,
    A3,
    Letter,
    Legal,
    Card,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Paper {
    Fit,
    A4,
    A3,
    Letter,
    Legal,
}

impl From<Mode> for EnhanceMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Original => Self::Original,
            Mode::Auto => Self::Auto,
            Mode::Grayscale => Self::Grayscale,
            Mode::Bw => Self::BlackAndWhite,
        }
    }
}

impl From<Aspect> for PageAspect {
    fn from(aspect: Aspect) -> Self {
        match aspect {
            Aspect::Auto => Self::Auto,
            Aspect::A4 => Self::A4,
            Aspect::A3 => Self::A3,
            Aspect::Letter => Self::UsLetter,
            Aspect::Legal => Self::UsLegal,
            Aspect::Card => Self::BusinessCard,
        }
    }
}

impl From<Paper> for PdfPageSize {
    fn from(paper: Paper) -> Self {
        match paper {
            Paper::Fit => Self::FitImage,
            Paper::A4 => Self::A4,
            Paper::A3 => Self::A3,
            Paper::Letter => Self::UsLetter,
            Paper::Legal => Self::UsLegal,
        }
    }
}

fn parse_rotation(value: &str) -> Result<Rotation, String> {
    let degrees: i32 = value.parse().map_err(|e| format!("{e}"))?;
    Rotation::from_degrees(degrees).ok_or_else(|| "rotation must be a multiple of 90".to_owned())
}

fn parse_ranges(value: &str) -> Result<Vec<PageRange>, String> {
    value
        .split(',')
        .map(|part| {
            let part = part.trim();
            let (first, last) = part.split_once('-').unwrap_or((part, part));
            let page = |s: &str| {
                s.trim()
                    .parse::<u32>()
                    .map_err(|e| format!("{part:?}: {e}"))
            };
            Ok(PageRange::new(page(first)?, page(last)?))
        })
        .collect()
}

fn parse_corners(value: &str) -> Result<Quadrilateral, String> {
    let numbers: Vec<f32> = value
        .split(',')
        .map(|part| {
            part.trim()
                .parse::<f32>()
                .map_err(|e| format!("{part:?}: {e}"))
        })
        .collect::<Result<_, _>>()?;
    let [x1, y1, x2, y2, x3, y3, x4, y4]: [f32; 8] = numbers
        .try_into()
        .map_err(|_| "expected 8 comma-separated numbers".to_owned())?;
    let p = scanner_engine::core::Point::new;
    Ok(Quadrilateral::from_unordered([
        p(x1, y1),
        p(x2, y2),
        p(x3, y3),
        p(x4, y4),
    ]))
}

impl PageArgs {
    fn scan_options(&self) -> ScanOptions {
        ScanOptions {
            corners: self.corners,
            rectify: RectifyOptions {
                aspect: self.aspect.into(),
                interpolation: if self.bicubic {
                    Interpolation::Bicubic
                } else {
                    Interpolation::Bilinear
                },
            },
            dewarp: self.dewarp.into(),
            rotation: self.rotate,
            enhancement: EnhancementOptions {
                clahe: self.clahe.then(|| ClaheParams {
                    tile_grid: self.clahe_grid.unwrap_or(ClaheParams::DEFAULT_TILE_GRID),
                    clip_limit: self.clahe_clip.unwrap_or(ClaheParams::DEFAULT_CLIP_LIMIT),
                }),
                ..EnhancementOptions::new(self.mode.into())
            },
        }
    }
}

fn read_image(engine: &ScannerEngine, path: &Path) -> Result<scanner_engine::core::ImageBuffer> {
    let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    engine
        .decode(&bytes)
        .with_context(|| format!("decoding {}", path.display()))
}

fn print_json<T: Serialize>(value: &T) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}

fn output_format(path: &Path, quality: u8) -> Result<EncodeFormat> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    Ok(match ext.as_deref() {
        Some("jpg" | "jpeg") => EncodeFormat::Jpeg { quality },
        Some("png") => EncodeFormat::Png,
        Some("webp") => EncodeFormat::WebpLossless,
        _ => bail!(
            "unsupported output extension for {}; use .jpg, .png or .webp",
            path.display()
        ),
    })
}

fn run_ocr(
    engine: &ScannerEngine,
    input: &Path,
    json: bool,
    lang: Vec<Lang>,
    models_dir: Option<PathBuf>,
) -> Result<()> {
    let mut ocr = models::load_engine(&models::models_dir(models_dir)?)?;
    let image = read_image(engine, input)?;
    let options = OcrOptions {
        languages: lang.into_iter().map(Language::from).collect(),
    };
    let result = ocr
        .recognize(&image.view(), &options, &CancellationToken::new())
        .with_context(|| format!("reading text in {}", input.display()))?;
    if json {
        print_json(&result)
    } else {
        let mut out = io::stdout().lock();
        writeln!(out, "{}", result.text)?;
        Ok(())
    }
}

/// Scans one photo and writes the page image.
fn scan(engine: &ScannerEngine, input: &Path, output: &Path, page: &PageArgs) -> Result<()> {
    let format = output_format(output, page.quality)?;
    let image = read_image(engine, input)?;
    let scanned = engine
        .scan(&image.view(), &page.scan_options())
        .with_context(|| format!("scanning {}", input.display()))?;
    let bytes = scanner_engine::codecs::encode(&scanned.image.view(), format)?;
    fs::write(output, bytes).with_context(|| format!("writing {}", output.display()))?;
    eprintln!(
        "{} -> {} ({}x{})",
        input.display(),
        output.display(),
        scanned.image.width(),
        scanned.image.height()
    );
    Ok(())
}

fn run(cli: Cli) -> Result<()> {
    let engine = ScannerEngine::default();
    match cli.command {
        Command::Detect { input } => {
            let image = read_image(&engine, &input)?;
            print_json(&engine.detect_photo(&image.view())?)
        }
        Command::Quality { input } => {
            let image = read_image(&engine, &input)?;
            print_json(&engine.assess_quality(&image.view())?)
        }
        Command::Scan {
            input,
            output,
            page,
        } => scan(&engine, &input, &output, &page),
        Command::Pdf {
            inputs,
            output,
            page,
            paper,
            margin,
            title,
            ocr,
            pdfa,
            protection,
        } => {
            let ocr = read_ocr(ocr.as_deref(), inputs.len())?;
            let options = page.scan_options();
            let mut scanned = Vec::with_capacity(inputs.len());
            for input in &inputs {
                let image = read_image(&engine, input)?;
                let result = engine
                    .scan(&image.view(), &options)
                    .with_context(|| format!("scanning {}", input.display()))?;
                scanned.push(result.image);
            }
            let compression = if options.enhancement.mode == EnhanceMode::BlackAndWhite {
                ImageCompression::Lossless
            } else {
                ImageCompression::Jpeg {
                    quality: page.quality,
                }
            };
            let pdf_options = PdfOptions {
                page_size: paper.into(),
                margin_pt: margin,
                compression,
                title,
                conformance: if pdfa {
                    PdfConformance::PdfA2b
                } else {
                    PdfConformance::Standard
                },
                password: protection.password(),
                ..PdfOptions::default()
            };
            let pages: Vec<SearchablePage<'_>> = scanned
                .iter()
                .enumerate()
                .map(|(index, img)| SearchablePage {
                    image: PdfPage::Image(img.view()),
                    ocr: ocr.get(index).and_then(Option::as_ref),
                })
                .collect();
            let pdf = engine.export_searchable_pdf(&pages, &pdf_options)?;
            fs::write(&output, pdf).with_context(|| format!("writing {}", output.display()))?;
            eprintln!("{} pages -> {}", pages.len(), output.display());
            Ok(())
        }
        Command::Merge {
            inputs,
            output,
            protection,
        } => merge(&engine, &inputs, &output, &protection),
        Command::Split {
            input,
            pages,
            output,
            protection,
        } => split(&engine, &input, &pages, &output, &protection),
        Command::Ocr {
            input,
            json,
            lang,
            models_dir,
        } => run_ocr(&engine, &input, json, lang, models_dir),
        Command::Classify { text, page_size } => classify(&engine, &text, page_size),
        Command::Receipt { text } => print_json(&engine.extract_receipt(&text.pages(&engine)?.0)),
        Command::Models { command } => match command {
            ModelsCommand::Download { dir } => models::download(&models::models_dir(dir)?),
            ModelsCommand::Dir => {
                println!("{}", models::models_dir(None)?.display());
                Ok(())
            }
        },
    }
}

/// Reads the `--ocr` file: one OCR result (or null) per input.
fn read_ocr(path: Option<&Path>, inputs: usize) -> Result<Vec<Option<OcrResult>>> {
    let Some(path) = path else {
        return Ok(Vec::new());
    };
    let json = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let ocr: Vec<Option<OcrResult>> =
        serde_json::from_slice(&json).with_context(|| format!("parsing {}", path.display()))?;
    if ocr.len() != inputs {
        bail!(
            "{} has {} entries for {inputs} inputs",
            path.display(),
            ocr.len()
        );
    }
    Ok(ocr)
}

fn merge(
    engine: &ScannerEngine,
    inputs: &[PathBuf],
    output: &Path,
    protection: &ProtectionArgs,
) -> Result<()> {
    let files = inputs
        .iter()
        .map(|path| fs::read(path).with_context(|| format!("reading {}", path.display())))
        .collect::<Result<Vec<_>>>()?;
    let slices: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let merged = protection.apply(engine, engine.merge_pdfs(&slices)?)?;
    fs::write(output, merged).with_context(|| format!("writing {}", output.display()))?;
    eprintln!("{} files -> {}", inputs.len(), output.display());
    Ok(())
}

fn split(
    engine: &ScannerEngine,
    input: &Path,
    ranges: &[PageRange],
    output: &Path,
    protection: &ProtectionArgs,
) -> Result<()> {
    let pdf = fs::read(input).with_context(|| format!("reading {}", input.display()))?;
    let parts = engine.split_pdf(&pdf, ranges)?;
    let stem = input
        .file_stem()
        .map_or_else(|| "split".into(), |s| s.to_string_lossy());
    fs::create_dir_all(output).with_context(|| format!("creating {}", output.display()))?;
    for (range, part) in ranges.iter().zip(parts) {
        let path = output.join(format!("{stem}-{}-{}.pdf", range.first, range.last));
        let part = protection.apply(engine, part)?;
        fs::write(&path, part).with_context(|| format!("writing {}", path.display()))?;
        eprintln!("pages {}-{} -> {}", range.first, range.last, path.display());
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_corners_in_any_order() {
        let q = parse_corners("100,0, 0,0, 100,50, 0,50").unwrap();
        assert_eq!(q, Quadrilateral::full_frame(100.0, 50.0));
        assert!(parse_corners("1,2,3").is_err());
    }

    #[test]
    fn parses_page_sizes() {
        assert_eq!(
            parse_page_size("400x1400"),
            Ok(PageSize {
                width: 400.0,
                height: 1400.0
            })
        );
        assert!(parse_page_size("400").is_err());
        assert!(parse_page_size("0x10").is_err());
    }

    #[test]
    fn rejects_odd_rotation() {
        assert_eq!(parse_rotation("270"), Ok(Rotation::CounterClockwise90));
        assert!(parse_rotation("45").is_err());
    }

    #[test]
    fn picks_format_from_extension() {
        assert_eq!(
            output_format(Path::new("a.JPG"), 70).unwrap(),
            EncodeFormat::Jpeg { quality: 70 }
        );
        assert!(output_format(Path::new("a.gif"), 70).is_err());
    }

    /// Scan options parsed from `fastscan scan in.jpg -o out.jpg` plus `extra`.
    fn scan_args(extra: &[&str]) -> Option<ScanOptions> {
        let base = ["fastscan", "scan", "in.jpg", "-o", "out.jpg"];
        match Cli::try_parse_from(base.iter().chain(extra)).ok()?.command {
            Command::Scan { page, .. } => Some(page.scan_options()),
            _ => None,
        }
    }

    #[test]
    fn clahe_is_off_unless_asked() {
        assert_eq!(scan_args(&[]).unwrap().enhancement.clahe, None);
        assert_eq!(
            scan_args(&["--clahe"]).unwrap().enhancement.clahe,
            Some(ClaheParams::default())
        );
        let tuned = scan_args(&["--clahe", "--clahe-grid", "4", "--clahe-clip", "3"]).unwrap();
        assert_eq!(
            tuned.enhancement.clahe,
            Some(ClaheParams {
                tile_grid: 4,
                clip_limit: 3.0
            })
        );
        assert!(scan_args(&["--clahe-grid", "4"]).is_none());
    }

    #[test]
    fn dewarp_is_off_unless_asked() {
        assert_eq!(scan_args(&[]).unwrap().dewarp, Dewarp::Off);
        assert_eq!(
            scan_args(&["--dewarp", "auto"]).unwrap().dewarp,
            Dewarp::Auto
        );
        assert_eq!(scan_args(&["--dewarp", "on"]).unwrap().dewarp, Dewarp::On);
        assert!(scan_args(&["--dewarp", "maybe"]).is_none());
    }

    #[test]
    fn parses_page_ranges() {
        assert_eq!(
            parse_ranges("1-2, 3,4-7").unwrap(),
            [
                PageRange::new(1, 2),
                PageRange::new(3, 3),
                PageRange::new(4, 7)
            ]
        );
        assert!(parse_ranges("1-x").is_err());
    }

    #[test]
    fn pdfa_conflicts_with_password() {
        let parsed = Cli::try_parse_from([
            "fastscan",
            "pdf",
            "a.jpg",
            "-o",
            "a.pdf",
            "--pdfa",
            "--password",
            "x",
        ]);
        assert!(parsed.is_err());
    }

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
