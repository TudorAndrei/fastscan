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
use scanner_engine::enhance::{EnhanceMode, EnhancementOptions};
use scanner_engine::geometry::{Interpolation, PageAspect, RectifyOptions, Rotation};
use scanner_engine::pdf::{ImageCompression, PdfOptions, PdfPage, PdfPageSize};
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
    /// Print ranked document candidates as JSON.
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

#[derive(Debug, clap::Args)]
struct PageArgs {
    /// Enhancement preset.
    #[arg(long, value_enum, default_value_t = Mode::Auto)]
    mode: Mode,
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
            rotation: self.rotate,
            enhancement: EnhancementOptions::new(self.mode.into()),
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

fn run(cli: Cli) -> Result<()> {
    let engine = ScannerEngine::default();
    match cli.command {
        Command::Detect { input } => {
            let image = read_image(&engine, &input)?;
            print_json(&engine.detect(&image.view())?)
        }
        Command::Quality { input } => {
            let image = read_image(&engine, &input)?;
            print_json(&engine.assess_quality(&image.view())?)
        }
        Command::Scan {
            input,
            output,
            page,
        } => {
            let format = output_format(&output, page.quality)?;
            let image = read_image(&engine, &input)?;
            let scanned = engine
                .scan(&image.view(), &page.scan_options())
                .with_context(|| format!("scanning {}", input.display()))?;
            let bytes = scanner_engine::codecs::encode(&scanned.image.view(), format)?;
            fs::write(&output, bytes).with_context(|| format!("writing {}", output.display()))?;
            eprintln!(
                "{} -> {} ({}x{})",
                input.display(),
                output.display(),
                scanned.image.width(),
                scanned.image.height()
            );
            Ok(())
        }
        Command::Pdf {
            inputs,
            output,
            page,
            paper,
            margin,
            title,
        } => {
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
                ..PdfOptions::default()
            };
            let pages: Vec<PdfPage<'_>> = scanned
                .iter()
                .map(|img| PdfPage::Image(img.view()))
                .collect();
            let pdf = engine.export_pdf(&pages, &pdf_options)?;
            fs::write(&output, pdf).with_context(|| format!("writing {}", output.display()))?;
            eprintln!("{} pages -> {}", pages.len(), output.display());
            Ok(())
        }
        Command::Ocr {
            input,
            json,
            lang,
            models_dir,
        } => run_ocr(&engine, &input, json, lang, models_dir),
        Command::Models { command } => match command {
            ModelsCommand::Download { dir } => models::download(&models::models_dir(dir)?),
            ModelsCommand::Dir => {
                println!("{}", models::models_dir(None)?.display());
                Ok(())
            }
        },
    }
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

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
