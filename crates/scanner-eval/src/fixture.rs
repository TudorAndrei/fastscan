//! The fixture manifest: real photos with their expected output.
//!
//! A manifest (`fixtures.json`) lists samples. Each sample is one photo and
//! the expected output that its dataset gives: the document corners, a flat
//! reference image of the page, the text, or several of these. Clips are
//! ordered video frames with corners, for the automatic capture measure.
//! Paths are relative to the manifest's directory.

use std::path::{Path, PathBuf};

use scanner_core::Quadrilateral;
use serde::{Deserialize, Serialize};

use crate::region::quad_from_pairs;

/// The only manifest format version.
pub const VERSION: u32 = 1;

/// One photo and its expected output.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sample {
    /// Unique name, for example `smartdoc-bg01-letter001`.
    pub id: String,
    /// Dataset the photo comes from.
    pub dataset: String,
    /// Document type, for example `receipt` or `letter`.
    pub category: String,
    /// Capture conditions, for example the background.
    #[serde(default)]
    pub conditions: Vec<String>,
    /// The photo.
    pub photo: PathBuf,
    /// True page corners in photo pixels: top-left, top-right, bottom-right,
    /// bottom-left of the page (not of the frame).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corners: Option<[[f32; 2]; 4]>,
    /// Page size in any unit, for the document-frame IoU; A4 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_size: Option<[f32; 2]>,
    /// Flat reference image of the page (the golden output).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<PathBuf>,
    /// UTF-8 file with the text of the page, one printed row per line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<PathBuf>,
}

impl Sample {
    /// The true corners as a quadrilateral.
    #[must_use]
    pub fn truth(&self) -> Option<Quadrilateral> {
        self.corners.map(quad_from_pairs)
    }

    /// Page size for the document-frame IoU: A4 in tenths of a millimetre by default.
    #[must_use]
    pub fn page_size(&self) -> (f32, f32) {
        self.page_size.unwrap_or([2100.0, 2970.0]).into()
    }
}

/// One frame of a clip.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Frame {
    /// The frame image.
    pub photo: PathBuf,
    /// True page corners, as in [`Sample::corners`].
    pub corners: [[f32; 2]; 4],
}

/// Ordered video frames of one document.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Clip {
    /// Unique name.
    pub id: String,
    /// Dataset the clip comes from.
    pub dataset: String,
    /// Time between frames in milliseconds.
    pub frame_interval_ms: u64,
    /// Page size, as in [`Sample::page_size`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_size: Option<[f32; 2]>,
    /// The frames in order.
    pub frames: Vec<Frame>,
}

/// A fixture manifest with the directory its paths are relative to.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FixtureSet {
    /// Format version; must be [`VERSION`].
    pub version: u32,
    /// Single photos.
    #[serde(default)]
    pub samples: Vec<Sample>,
    /// Video clips.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
    /// Directory of the manifest.
    #[serde(skip)]
    pub base: PathBuf,
}

/// The manifest cannot be used.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum FixtureError {
    /// The manifest file cannot be read.
    #[error("reading {path}: {source}")]
    Read {
        /// Manifest path.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// The JSON does not match the format.
    #[error("parsing {path}: {source}")]
    Parse {
        /// Manifest path.
        path: PathBuf,
        /// The JSON error.
        source: serde_json::Error,
    },
    /// The format version is not [`VERSION`].
    #[error("{path}: unsupported manifest version {version}")]
    Version {
        /// Manifest path.
        path: PathBuf,
        /// The version in the file.
        version: u32,
    },
}

impl FixtureSet {
    /// Reads and parses a manifest.
    ///
    /// # Errors
    ///
    /// [`FixtureError`] if the file cannot be read or parsed, or has another version.
    pub fn load(path: &Path) -> Result<Self, FixtureError> {
        let json = std::fs::read(path).map_err(|source| FixtureError::Read {
            path: path.to_owned(),
            source,
        })?;
        let mut set: Self =
            serde_json::from_slice(&json).map_err(|source| FixtureError::Parse {
                path: path.to_owned(),
                source,
            })?;
        if set.version != VERSION {
            return Err(FixtureError::Version {
                path: path.to_owned(),
                version: set.version,
            });
        }
        set.base = path.parent().map_or_default(Path::to_owned);
        Ok(set)
    }

    /// The manifest as pretty JSON, without the base directory.
    ///
    /// # Errors
    ///
    /// A [`serde_json::Error`] if a value cannot be written (does not happen
    /// for these types).
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// `relative` resolved against the manifest directory.
    #[must_use]
    pub fn path(&self, relative: &Path) -> PathBuf {
        self.base.join(relative)
    }
}
