//! Full public datasets: the download manifest and the importers that turn
//! a downloaded dataset into a fixture manifest.
//!
//! `fixtures/real/datasets.json` lists each archive with its URL, byte size
//! and SHA-256 digest, like the OCR model manifest. The archives are not in
//! git; `fastscan-eval fetch` downloads, checks and unpacks them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::fixture::{Clip, FixtureSet, Frame, Sample, VERSION};

/// The bundled download manifest.
pub const BUNDLED: &str = include_str!("../../../fixtures/real/datasets.json");

/// Time between SmartDoc frames. The clips have a variable frame rate and
/// no timestamps; about 15 frames per second matches their length.
pub const SMARTDOC_FRAME_INTERVAL_MS: u64 = 67;

/// One downloadable archive.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasetFile {
    /// File name in the dataset directory; a plain name.
    pub file: String,
    /// Download URL.
    pub url: String,
    /// Size in bytes.
    pub size: u64,
    /// Lowercase hexadecimal SHA-256 digest.
    pub sha256: String,
}

/// One dataset.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dataset {
    /// Dataset name.
    pub name: String,
    /// Licence of the data, as the publisher states it.
    pub licence: String,
    /// Archives to download.
    pub files: Vec<DatasetFile>,
}

/// The download manifest.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasetManifest {
    /// Format version; must be 1.
    pub version: u32,
    /// The datasets.
    pub datasets: Vec<Dataset>,
}

/// A dataset cannot be used.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DatasetError {
    /// The manifest is not valid.
    #[error("invalid dataset manifest: {0}")]
    Manifest(String),
    /// A file cannot be read.
    #[error("{path}: {source}")]
    Io {
        /// File path.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// A file does not match the manifest.
    #[error("{file}: expected {expected}, got {actual}")]
    Mismatch {
        /// File name.
        file: String,
        /// Size or digest in the manifest.
        expected: String,
        /// Size or digest of the file.
        actual: String,
    },
    /// A metadata file does not have the expected content.
    #[error("{0}")]
    Format(String),
}

fn io_error(path: &Path) -> impl FnOnce(std::io::Error) -> DatasetError + '_ {
    move |source| DatasetError::Io {
        path: path.to_owned(),
        source,
    }
}

impl DatasetManifest {
    /// Parses and checks a manifest.
    ///
    /// # Errors
    ///
    /// [`DatasetError::Manifest`] for bad JSON, another version, a file name
    /// that is a path or a malformed digest.
    pub fn parse(json: &str) -> Result<Self, DatasetError> {
        let manifest: Self =
            serde_json::from_str(json).map_err(|e| DatasetError::Manifest(e.to_string()))?;
        if manifest.version != 1 {
            return Err(DatasetError::Manifest(format!(
                "unsupported version {}",
                manifest.version
            )));
        }
        for file in manifest.datasets.iter().flat_map(|d| &d.files) {
            let plain = !file.file.is_empty()
                && !file.file.starts_with('.')
                && !file.file.contains(['/', '\\']);
            let digest = file.sha256.len() == 64
                && file
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            if !plain || !digest {
                return Err(DatasetError::Manifest(format!("bad entry {}", file.file)));
            }
        }
        Ok(manifest)
    }

    /// The dataset called `name`.
    #[must_use]
    pub fn dataset(&self, name: &str) -> Option<&Dataset> {
        self.datasets.iter().find(|d| d.name == name)
    }
}

impl DatasetFile {
    /// Checks the size and the SHA-256 digest of the file at `path`, reading it in chunks.
    ///
    /// # Errors
    ///
    /// [`DatasetError::Io`] if it cannot be read, [`DatasetError::Mismatch`]
    /// if the size or the digest differ.
    pub fn verify(&self, path: &Path) -> Result<(), DatasetError> {
        let size = std::fs::metadata(path).map_err(io_error(path))?.len();
        if size != self.size {
            return Err(DatasetError::Mismatch {
                file: self.file.clone(),
                expected: format!("{} bytes", self.size),
                actual: format!("{size} bytes"),
            });
        }
        let mut file = std::fs::File::open(path).map_err(io_error(path))?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0_u8; 1 << 20];
        loop {
            let read = file.read(&mut buffer).map_err(io_error(path))?;
            let Some(chunk) = buffer.get(..read).filter(|c| !c.is_empty()) else {
                break;
            };
            hasher.update(chunk);
        }
        let digest = hasher
            .finalize()
            .iter()
            .fold(String::with_capacity(64), |mut hex, byte| {
                // Writing to a String does not fail.
                let _ = write!(hex, "{byte:02x}");
                hex
            });
        if digest != self.sha256 {
            return Err(DatasetError::Mismatch {
                file: self.file.clone(),
                expected: self.sha256.clone(),
                actual: digest,
            });
        }
        Ok(())
    }
}

/// One row of the SmartDoc `metadata.csv`.
struct SmartDocRow {
    background: String,
    model: String,
    model_type: String,
    image_path: String,
    frame: u32,
    page: [f32; 2],
    corners: [[f32; 2]; 4],
}

fn parse_smartdoc(csv: &str) -> Result<Vec<SmartDocRow>, DatasetError> {
    let mut lines = csv.lines();
    let header: Vec<&str> = lines
        .next()
        .ok_or_else(|| DatasetError::Format("empty SmartDoc metadata".to_owned()))?
        .split(',')
        .collect();
    let column = |name: &str| {
        header
            .iter()
            .position(|h| *h == name)
            .ok_or_else(|| DatasetError::Format(format!("SmartDoc metadata has no {name}")))
    };
    let names = [
        "bg_name",
        "model_name",
        "modeltype_name",
        "image_path",
        "frame_index",
        "model_width",
        "model_height",
        "tl_x",
        "tl_y",
        "tr_x",
        "tr_y",
        "br_x",
        "br_y",
        "bl_x",
        "bl_y",
    ];
    let columns = names.map(column);
    let mut indices = [0_usize; 15];
    for (slot, found) in indices.iter_mut().zip(columns) {
        *slot = found?;
    }
    let mut rows = Vec::new();
    for line in lines.filter(|l| !l.trim().is_empty()) {
        let fields: Vec<&str> = line.split(',').collect();
        let field = |i: usize| {
            indices
                .get(i)
                .and_then(|&c| fields.get(c))
                .copied()
                .ok_or_else(|| DatasetError::Format(format!("short SmartDoc row: {line}")))
        };
        let number = |i: usize| -> Result<f32, DatasetError> {
            field(i)?
                .parse::<f32>()
                .map_err(|e| DatasetError::Format(format!("{e}: {line}")))
        };
        let frame = field(4)?
            .parse::<u32>()
            .map_err(|e| DatasetError::Format(format!("{e}: {line}")))?;
        rows.push(SmartDocRow {
            background: field(0)?.to_owned(),
            model: field(1)?.to_owned(),
            model_type: field(2)?.to_owned(),
            image_path: field(3)?.to_owned(),
            frame,
            page: [number(5)?, number(6)?],
            corners: [
                [number(7)?, number(8)?],
                [number(9)?, number(10)?],
                [number(11)?, number(12)?],
                [number(13)?, number(14)?],
            ],
        });
    }
    Ok(rows)
}

/// The SmartDoc 2015 challenge 1 fixtures from its `metadata.csv`.
///
/// Every `stride`-th frame of each clip (from the first) is a sample, with
/// its true corners and the corrected capture of its page
/// (`05-corrected-nexus-scaled33`) as the reference. With `clips`, every
/// clip is also listed with all its frames, for the automatic capture
/// measure.
///
/// # Errors
///
/// [`DatasetError::Format`] if the CSV lacks a column or has a bad value.
pub fn smartdoc(csv: &str, stride: u32, clips: bool) -> Result<FixtureSet, DatasetError> {
    let rows = parse_smartdoc(csv)?;
    let stride = stride.max(1);
    let mut samples = Vec::new();
    let mut by_clip: BTreeMap<(String, String), Vec<&SmartDocRow>> = BTreeMap::new();
    for row in &rows {
        if row.frame.saturating_sub(1).checked_rem(stride) == Some(0) {
            samples.push(Sample {
                id: format!(
                    "smartdoc-{}-{}-f{:04}",
                    row.background, row.model, row.frame
                ),
                dataset: "smartdoc15-ch1".to_owned(),
                category: row.model_type.clone(),
                conditions: vec![row.background.clone()],
                photo: PathBuf::from(&row.image_path),
                corners: Some(row.corners),
                page_size: Some(row.page),
                reference: Some(PathBuf::from(format!(
                    "05-corrected-nexus-scaled33/{}.png",
                    row.model
                ))),
                text: None,
            });
        }
        by_clip
            .entry((row.background.clone(), row.model.clone()))
            .or_default()
            .push(row);
    }
    let clips = if clips {
        by_clip
            .into_iter()
            .map(|((background, model), mut frames)| {
                frames.sort_by_key(|r| r.frame);
                Clip {
                    id: format!("smartdoc-{background}-{model}"),
                    dataset: "smartdoc15-ch1".to_owned(),
                    frame_interval_ms: SMARTDOC_FRAME_INTERVAL_MS,
                    page_size: frames.first().map(|r| r.page),
                    frames: frames
                        .iter()
                        .map(|r| Frame {
                            photo: PathBuf::from(&r.image_path),
                            corners: r.corners,
                        })
                        .collect(),
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(FixtureSet {
        version: VERSION,
        samples,
        clips,
        base: PathBuf::new(),
    })
}

/// `metadata_sample/<id>.json` of the `UVDoc` benchmark.
#[derive(Debug, Deserialize)]
struct UvDocMeta {
    sample_id: String,
}

/// The `UVDoc` benchmark fixtures from its unpacked directory
/// (`UVDoc_benchmark/`): each shaded composite with its flat texture.
///
/// This measures image quality including lighting. The upstream geometry
/// test applies the predicted warp to the unshaded `warped_textures/` image.
///
/// # Errors
///
/// [`DatasetError::Io`] or [`DatasetError::Format`] for a missing or bad
/// metadata file.
pub fn uvdoc(dir: &Path) -> Result<FixtureSet, DatasetError> {
    let meta_dir = dir.join("metadata_sample");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&meta_dir)
        .map_err(io_error(&meta_dir))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort();
    let mut samples = Vec::with_capacity(paths.len());
    for path in &paths {
        let json = std::fs::read(path).map_err(io_error(path))?;
        let meta: UvDocMeta = serde_json::from_slice(&json)
            .map_err(|e| DatasetError::Format(format!("{}: {e}", path.display())))?;
        let id = meta.sample_id;
        samples.push(Sample {
            id: format!("uvdoc-{id}"),
            dataset: "uvdoc-benchmark".to_owned(),
            category: "deformed page".to_owned(),
            conditions: Vec::new(),
            photo: PathBuf::from(format!("img/{id}.png")),
            corners: None,
            page_size: None,
            reference: Some(PathBuf::from(format!("texture_sample/{id}.png"))),
            text: None,
        });
    }
    Ok(FixtureSet {
        version: VERSION,
        samples,
        clips: Vec::new(),
        base: dir.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "bg_name,bg_id,model_name,model_id,modeltype_name,modeltype_id,model_subid,image_path,frame_index,model_width,model_height,tl_x,tl_y,bl_x,bl_y,br_x,br_y,tr_x,tr_y
background01,0,letter001,5,letter,1,0,background01/letter001/frame_0001.jpeg,1,2100.0,2970.0,1,2,3,4,5,6,7,8
background01,0,letter001,5,letter,1,0,background01/letter001/frame_0002.jpeg,2,2100.0,2970.0,1,2,3,4,5,6,7,8
background01,0,letter001,5,letter,1,0,background01/letter001/frame_0003.jpeg,3,2100.0,2970.0,1,2,3,4,5,6,7,8
";

    #[test]
    fn bundled_manifest_is_valid() {
        let manifest = DatasetManifest::parse(BUNDLED).unwrap();
        assert!(manifest.dataset("smartdoc15-ch1").is_some());
        assert!(manifest.dataset("uvdoc-benchmark").is_some());
    }

    #[test]
    fn smartdoc_corners_are_in_page_order() {
        let set = smartdoc(CSV, 2, true).unwrap();
        // Frames 1 and 3 with a stride of 2.
        assert_eq!(set.samples.len(), 2);
        let sample = set.samples.first().unwrap();
        // The CSV order is tl, bl, br, tr; the manifest order is tl, tr, br, bl.
        assert_eq!(
            sample.corners,
            Some([[1.0, 2.0], [7.0, 8.0], [5.0, 6.0], [3.0, 4.0]])
        );
        assert_eq!(sample.page_size, Some([2100.0, 2970.0]));
        assert_eq!(set.clips.len(), 1);
        assert_eq!(set.clips.first().unwrap().frames.len(), 3);
    }

    #[test]
    fn verify_checks_size_and_digest() {
        let dir = std::env::temp_dir().join(format!("fastscan-eval-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("abc");
        std::fs::write(&path, b"abc").unwrap();
        let mut file = DatasetFile {
            file: "abc".to_owned(),
            url: "https://example.invalid/abc".to_owned(),
            size: 3,
            // SHA-256 of "abc" (FIPS 180-2 test vector).
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_owned(),
        };
        assert!(file.verify(&path).is_ok());
        file.size = 4;
        assert!(file.verify(&path).is_err());
        file.size = 3;
        file.sha256 = "0".repeat(64);
        assert!(file.verify(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
