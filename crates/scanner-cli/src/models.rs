//! OCR model files: the cache directory, download and verification.
//!
//! Files are listed in `models/manifest.json`. A download goes to a `.part`
//! file and becomes the model file only after its size and SHA-256 digest
//! match the manifest. A stored file that does not match is deleted.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use anyhow::{Context, Result, bail};
use scanner_ocr_paddle::PaddleOcrEngine;
use scanner_ocr_paddle::manifest::{ModelEntry, ModelManifest, ModelRole};

/// Environment variable that overrides the model directory.
pub const MODELS_DIR_ENV: &str = "FASTSCAN_MODELS_DIR";

/// Returns the model directory: `explicit`, else `$FASTSCAN_MODELS_DIR`, else
/// the platform cache directory.
pub fn models_dir(explicit: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(dir) = explicit.or_else(|| env::var_os(MODELS_DIR_ENV).map(PathBuf::from)) {
        return Ok(dir);
    }
    let cache = if cfg!(target_os = "macos") {
        env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Caches"))
    } else if cfg!(windows) {
        env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
    };
    let cache =
        cache.context("no cache directory; pass --models-dir or set FASTSCAN_MODELS_DIR")?;
    Ok(cache.join("fastscan").join("models"))
}

/// Reads a stored model file and checks it. A file that does not match the
/// manifest is deleted.
fn read_verified(dir: &Path, entry: &ModelEntry) -> Result<Vec<u8>> {
    let path = dir.join(&entry.file);
    let bytes = fs::read(&path).with_context(|| {
        format!(
            "reading {}; run `fastscan models download` first",
            path.display()
        )
    })?;
    if let Err(err) = entry.verify(&bytes) {
        fs::remove_file(&path).with_context(|| format!("deleting {}", path.display()))?;
        bail!("{err}; the file was deleted, run `fastscan models download` again");
    }
    Ok(bytes)
}

/// Downloads every model file that is missing or does not match the manifest.
pub fn download(dir: &Path) -> Result<()> {
    let manifest = ModelManifest::bundled()?;
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    for entry in &manifest.models {
        let path = dir.join(&entry.file);
        if fs::read(&path).is_ok_and(|bytes| entry.verify(&bytes).is_ok()) {
            eprintln!("{}: up to date", entry.file);
            continue;
        }
        eprintln!("{}: downloading {} bytes", entry.file, entry.size);
        let part = dir.join(format!("{}.part", entry.file));
        let status = Command::new("curl")
            .args(["--fail", "--location", "--silent", "--show-error"])
            .args(["--proto", "=https", "--tlsv1.2", "--output"])
            .arg(&part)
            .arg(&entry.url)
            .status()
            .context("running curl; the download needs curl on PATH")?;
        if !status.success() {
            let _ = fs::remove_file(&part);
            bail!("downloading {} failed ({status})", entry.url);
        }
        let bytes = fs::read(&part).with_context(|| format!("reading {}", part.display()))?;
        if let Err(err) = entry.verify(&bytes) {
            fs::remove_file(&part).with_context(|| format!("deleting {}", part.display()))?;
            bail!("{err}; the download was deleted");
        }
        fs::rename(&part, &path).with_context(|| format!("writing {}", path.display()))?;
    }
    eprintln!("models in {}", dir.display());
    Ok(())
}

/// Loads the OCR engine from verified model files.
pub fn load_engine(dir: &Path) -> Result<PaddleOcrEngine> {
    let manifest = ModelManifest::bundled()?;
    let read = |role| {
        let entry = manifest
            .model(role)
            .with_context(|| format!("the manifest has no {role:?} file"))?;
        read_verified(dir, entry)
    };
    let detection = read(ModelRole::Detection)?;
    let recognition = read(ModelRole::Recognition)?;
    let dictionary = String::from_utf8(read(ModelRole::Dictionary)?)
        .context("the OCR dictionary is not UTF-8")?;
    Ok(PaddleOcrEngine::from_model_bytes(
        detection,
        recognition,
        &dictionary,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_directory_wins() {
        let dir = models_dir(Some(PathBuf::from("/tmp/m"))).unwrap();
        assert_eq!(dir, PathBuf::from("/tmp/m"));
    }

    #[test]
    fn mismatched_file_is_deleted() {
        let dir = env::temp_dir().join(format!("fastscan-models-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let entry = ModelEntry {
            name: ModelRole::Dictionary,
            version: "1".to_owned(),
            file: "dict.txt".to_owned(),
            url: "https://example.invalid/dict.txt".to_owned(),
            size: 3,
            // SHA-256 of "abc".
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_owned(),
        };
        fs::write(dir.join("dict.txt"), b"abc").unwrap();
        assert_eq!(read_verified(&dir, &entry).unwrap(), b"abc");

        fs::write(dir.join("dict.txt"), b"abx").unwrap();
        let err = read_verified(&dir, &entry).unwrap_err();
        assert!(err.to_string().contains("SHA-256"), "{err}");
        assert!(!dir.join("dict.txt").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
