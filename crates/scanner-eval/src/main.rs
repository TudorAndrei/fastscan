//! `fastscan-eval`: run the scanner engine on real photos with expected
//! output and report the measures of specification section 16.3.

use std::alloc::{GlobalAlloc, Layout, System};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use scanner_engine::ScannerEngine;
use scanner_eval::datasets::{self, DatasetManifest};
use scanner_eval::fixture::FixtureSet;
use scanner_eval::report::Report;
use scanner_eval::run::{HeapProbe, evaluate_clip, evaluate_sample};
use scanner_ocr::OcrEngine;
use scanner_ocr_paddle::PaddleOcrEngine;
use scanner_ocr_paddle::manifest::{ModelManifest, ModelRole};

/// Bytes currently allocated.
static LIVE: AtomicUsize = AtomicUsize::new(0);
/// Highest value of [`LIVE`] since the last [`HeapProbe::start`].
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// Forwards to the system allocator and counts live and peak bytes.
struct Counting;

fn grow(size: usize) {
    let live = LIVE.fetch_add(size, Ordering::Relaxed).wrapping_add(size);
    PEAK.fetch_max(live, Ordering::Relaxed);
}

fn shrink(size: usize) {
    LIVE.fetch_sub(size, Ordering::Relaxed);
}

// SAFETY: every method forwards to `System` with the caller's arguments
// unchanged, so `System` upholds the `GlobalAlloc` contract; the counters
// only observe sizes.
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
        shrink(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller upholds `realloc`'s contract; `ptr` came from `System`.
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            shrink(layout.size());
            grow(new_size);
        }
        new
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Reads the counting allocator.
#[derive(Debug)]
struct AllocatorProbe;

impl HeapProbe for AllocatorProbe {
    fn start(&self) -> usize {
        let live = LIVE.load(Ordering::Relaxed);
        PEAK.store(live, Ordering::Relaxed);
        live
    }

    fn peak(&self) -> usize {
        PEAK.load(Ordering::Relaxed)
    }
}

/// Environment variable with the OCR model directory (as for `fastscan`).
const MODELS_DIR_ENV: &str = "FASTSCAN_MODELS_DIR";

#[derive(Debug, Parser)]
#[command(
    name = "fastscan-eval",
    version,
    about = "Measure the scanner engine on real photos with expected output"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Run the engine on a fixture manifest and report the measures.
    Run {
        /// Fixture manifest.
        #[arg(long, default_value = "fixtures/real/fixtures.json")]
        fixtures: PathBuf,
        /// OCR model directory; default `$FASTSCAN_MODELS_DIR`. Without
        /// models, pass --no-ocr.
        #[arg(long)]
        models_dir: Option<PathBuf>,
        /// Skip the OCR measures.
        #[arg(long)]
        no_ocr: bool,
        /// Also play the clips through the automatic capture.
        #[arg(long)]
        clips: bool,
        /// Write the Markdown report here (default: standard output).
        #[arg(long)]
        report: Option<PathBuf>,
        /// Also write every result as JSON here.
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// Download a full dataset, check it and write its fixture manifest.
    Fetch {
        /// Dataset to download.
        #[arg(value_enum)]
        dataset: DatasetName,
        /// Directory for the datasets (not in git).
        #[arg(long, default_value = "fixtures/datasets")]
        dir: PathBuf,
        /// SmartDoc: take every n-th frame of each clip as a sample.
        #[arg(long, default_value_t = 10)]
        stride: u32,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum DatasetName {
    /// SmartDoc 2015 challenge 1: 24,889 video frames with page corners (1.4 GB).
    Smartdoc,
    /// `UVDoc` benchmark: 50 composite images of deformed pages with flat references (775 MB).
    Uvdoc,
}

impl DatasetName {
    const fn manifest_name(self) -> &'static str {
        match self {
            Self::Smartdoc => "smartdoc15-ch1",
            Self::Uvdoc => "uvdoc-benchmark",
        }
    }
}

/// Loads the OCR engine from model files that match the bundled manifest.
fn load_ocr(dir: &Path) -> Result<PaddleOcrEngine> {
    let manifest = ModelManifest::bundled()?;
    let read = |role| -> Result<Vec<u8>> {
        let entry = manifest
            .model(role)
            .with_context(|| format!("the manifest has no {role:?} file"))?;
        let path = dir.join(&entry.file);
        let bytes = fs::read(&path).with_context(|| {
            format!(
                "reading {}; run `fastscan models download` first",
                path.display()
            )
        })?;
        entry.verify(&bytes)?;
        Ok(bytes)
    };
    let detection = read(ModelRole::Detection)?;
    let recognition = read(ModelRole::Recognition)?;
    let dictionary =
        String::from_utf8(read(ModelRole::Dictionary)?).context("the dictionary is not UTF-8")?;
    Ok(PaddleOcrEngine::from_model_bytes(
        detection,
        recognition,
        &dictionary,
    )?)
}

fn run_fixtures(
    fixtures: &Path,
    models_dir: Option<PathBuf>,
    no_ocr: bool,
    clips: bool,
    report: Option<&Path>,
    json: Option<&Path>,
) -> Result<()> {
    let set = FixtureSet::load(fixtures)?;
    let engine = ScannerEngine::default();
    let mut ocr = if no_ocr {
        None
    } else {
        let dir = models_dir
            .or_else(|| std::env::var_os(MODELS_DIR_ENV).map(PathBuf::from))
            .context(
                "no OCR models: pass --models-dir, set FASTSCAN_MODELS_DIR or pass --no-ocr",
            )?;
        Some(load_ocr(&dir)?)
    };
    let probe = AllocatorProbe;
    let mut samples = Vec::with_capacity(set.samples.len());
    for (index, sample) in set.samples.iter().enumerate() {
        let result = evaluate_sample(
            &engine,
            &set,
            sample,
            ocr.as_mut().map(|o| -> &mut dyn OcrEngine { o }),
            Some(&probe),
        );
        eprintln!(
            "[{}/{}] {}{}",
            index.saturating_add(1),
            set.samples.len(),
            result.id,
            result
                .error
                .as_deref()
                .map_or_else(String::new, |e| format!(": {e}"))
        );
        samples.push(result);
    }
    let clip_results = if clips {
        set.clips
            .iter()
            .map(|clip| {
                eprintln!("clip {}", clip.id);
                evaluate_clip(&engine, &set, clip)
            })
            .collect()
    } else {
        Vec::new()
    };
    let report_data = Report::new(samples, clip_results);
    let markdown = report_data.markdown();
    match report {
        Some(path) => {
            fs::write(path, &markdown).with_context(|| format!("writing {}", path.display()))?;
        }
        None => print!("{markdown}"),
    }
    if let Some(path) = json {
        let text = serde_json::to_string_pretty(&report_data)?;
        fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(())
}

/// Runs a tool and fails on a non-zero exit.
fn tool(command: &mut Command, what: &str) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("running {what}; it must be on PATH"))?;
    if !status.success() {
        bail!("{what} failed ({status})");
    }
    Ok(())
}

/// Downloads every file of `name` that is missing or does not match.
fn download(name: &str, dir: &Path) -> Result<()> {
    let manifest = DatasetManifest::parse(datasets::BUNDLED)?;
    let dataset = manifest
        .dataset(name)
        .with_context(|| format!("no dataset {name} in the manifest"))?;
    eprintln!("{name}: licence {}", dataset.licence);
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    for file in &dataset.files {
        let path = dir.join(&file.file);
        if file.verify(&path).is_ok() {
            eprintln!("{}: up to date", file.file);
            continue;
        }
        eprintln!("{}: downloading {} bytes", file.file, file.size);
        let part = dir.join(format!("{}.part", file.file));
        tool(
            Command::new("curl")
                .args(["--fail", "--location", "--silent", "--show-error"])
                .args(["--proto", "=https", "--tlsv1.2", "--output"])
                .arg(&part)
                .arg(&file.url),
            "curl",
        )?;
        if let Err(err) = file.verify(&part) {
            fs::remove_file(&part).with_context(|| format!("deleting {}", part.display()))?;
            bail!("{err}; the download was deleted");
        }
        fs::rename(&part, &path).with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(())
}

fn fetch(dataset: DatasetName, dir: &Path, stride: u32) -> Result<()> {
    let name = dataset.manifest_name();
    let root = dir.join(name);
    download(name, &root)?;
    let set = match dataset {
        DatasetName::Smartdoc => {
            for archive in ["models.tar.gz", "frames.tar.gz"] {
                eprintln!("unpacking {archive}");
                tool(
                    Command::new("tar")
                        .arg("-xzf")
                        .arg(root.join(archive))
                        .arg("-C")
                        .arg(&root),
                    "tar",
                )?;
            }
            // Both archives hold a metadata.csv.gz; frames.tar.gz, unpacked
            // last, has the corners of every frame.
            let output = Command::new("gzip")
                .arg("-dc")
                .arg(root.join("metadata.csv.gz"))
                .output()
                .context("running gzip; it must be on PATH")?;
            if !output.status.success() {
                bail!("gzip failed ({})", output.status);
            }
            let csv = String::from_utf8(output.stdout).context("metadata.csv is not UTF-8")?;
            datasets::smartdoc(&csv, stride, true)?
        }
        DatasetName::Uvdoc => {
            eprintln!("unpacking UVDoc_benchmark.zip");
            tool(
                Command::new("unzip")
                    .args(["-q", "-o"])
                    .arg(root.join("UVDoc_benchmark.zip"))
                    .arg("-d")
                    .arg(&root),
                "unzip",
            )?;
            let mut set = datasets::uvdoc(&root.join("UVDoc_benchmark"))?;
            // Paths in the written manifest are relative to `root`.
            for sample in &mut set.samples {
                sample.photo = Path::new("UVDoc_benchmark").join(&sample.photo);
                sample.reference = sample
                    .reference
                    .as_ref()
                    .map(|r| Path::new("UVDoc_benchmark").join(r));
            }
            set
        }
    };
    let manifest = root.join("fixtures.json");
    fs::write(&manifest, set.to_json()?)
        .with_context(|| format!("writing {}", manifest.display()))?;
    eprintln!(
        "{} samples, {} clips: {}",
        set.samples.len(),
        set.clips.len(),
        manifest.display()
    );
    Ok(())
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Cmd::Run {
            fixtures,
            models_dir,
            no_ocr,
            clips,
            report,
            json,
        } => run_fixtures(
            &fixtures,
            models_dir,
            no_ocr,
            clips,
            report.as_deref(),
            json.as_deref(),
        ),
        Cmd::Fetch {
            dataset,
            dir,
            stride,
        } => fetch(dataset, &dir, stride),
    };
    match result {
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
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
