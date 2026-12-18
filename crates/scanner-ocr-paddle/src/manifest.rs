//! The OCR model manifest and model file verification.
//!
//! `models/manifest.json` (in the repository root) lists each model file with its
//! version, URL, byte size and SHA-256 digest. A model file is used only when
//! both its size and its digest match the manifest.

use std::fmt::Write as _;

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The manifest that ships with this build.
///
/// The web app imports the same file, so both verify against one list.
pub const BUNDLED_MANIFEST: &str = include_str!("../../../models/manifest.json");

/// The job of a model in the OCR pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelRole {
    /// Finds words in the page image.
    Detection,
    /// Reads the text of each line.
    Recognition,
    /// The characters of the recognition model, one per line.
    Dictionary,
}

impl ModelRole {
    /// Every role; a manifest has one file for each.
    pub const ALL: [Self; 3] = [Self::Detection, Self::Recognition, Self::Dictionary];
}

/// One model file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ModelEntry {
    /// The job of the model.
    pub name: ModelRole,
    /// Model version.
    pub version: String,
    /// File name in the model directory; a plain name, never a path.
    pub file: String,
    /// Download URL.
    pub url: String,
    /// File size in bytes.
    pub size: u64,
    /// Lowercase hexadecimal SHA-256 digest of the file.
    pub sha256: String,
}

/// The list of OCR model files.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ModelManifest {
    /// Manifest format version.
    pub version: u32,
    /// The models.
    pub models: Vec<ModelEntry>,
}

/// The manifest is not valid.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum ManifestError {
    /// The JSON does not match the manifest format.
    #[error("invalid model manifest: {0}")]
    Format(String),
    /// A file name contains a path separator or is a relative path element.
    #[error("invalid model file name: {0:?}")]
    FileName(String),
    /// A digest is not 64 lowercase hexadecimal characters.
    #[error("invalid SHA-256 digest for {0}")]
    Digest(String),
    /// A model role is missing.
    #[error("the manifest has no {0:?} model")]
    Missing(ModelRole),
}

/// A model file does not match its manifest entry.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum IntegrityError {
    /// The file has the wrong size.
    #[error("{file}: expected {expected} bytes, got {actual}")]
    Size {
        /// File name.
        file: String,
        /// Size in the manifest.
        expected: u64,
        /// Size of the file.
        actual: u64,
    },
    /// The file has the wrong SHA-256 digest.
    #[error("{file}: SHA-256 digest {actual} does not match {expected}")]
    Digest {
        /// File name.
        file: String,
        /// Digest in the manifest.
        expected: String,
        /// Digest of the file.
        actual: String,
    },
}

fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
        && !name.starts_with('.')
}

fn is_sha256_hex(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl ModelManifest {
    /// Parses and checks a manifest.
    ///
    /// # Errors
    ///
    /// Returns [`ManifestError`] if the JSON is malformed, a file name is a
    /// path, a digest is malformed, or a model role is missing.
    pub fn parse(json: &str) -> Result<Self, ManifestError> {
        let manifest: Self =
            serde_json::from_str(json).map_err(|e| ManifestError::Format(e.to_string()))?;
        for entry in &manifest.models {
            if !is_plain_file_name(&entry.file) {
                return Err(ManifestError::FileName(entry.file.clone()));
            }
            if !is_sha256_hex(&entry.sha256) {
                return Err(ManifestError::Digest(entry.file.clone()));
            }
        }
        for role in ModelRole::ALL {
            if manifest.model(role).is_none() {
                return Err(ManifestError::Missing(role));
            }
        }
        Ok(manifest)
    }

    /// Returns the manifest that ships with this build.
    ///
    /// # Errors
    ///
    /// Returns [`ManifestError`] if the bundled file is not valid.
    pub fn bundled() -> Result<Self, ManifestError> {
        Self::parse(BUNDLED_MANIFEST)
    }

    /// Returns the model for `role`.
    #[must_use]
    pub fn model(&self, role: ModelRole) -> Option<&ModelEntry> {
        self.models.iter().find(|m| m.name == role)
    }
}

/// Returns the lowercase hexadecimal SHA-256 digest of `bytes`.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        // Writing to a String does not fail.
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

impl ModelEntry {
    /// Checks the size and the SHA-256 digest of a model file.
    ///
    /// # Errors
    ///
    /// Returns [`IntegrityError`] on the first mismatch. The size is checked
    /// first, so a truncated download fails without hashing.
    pub fn verify(&self, bytes: &[u8]) -> Result<(), IntegrityError> {
        let actual = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if actual != self.size {
            return Err(IntegrityError::Size {
                file: self.file.clone(),
                expected: self.size,
                actual,
            });
        }
        let digest = sha256_hex(bytes);
        if digest != self.sha256 {
            return Err(IntegrityError::Digest {
                file: self.file.clone(),
                expected: self.sha256.clone(),
                actual: digest,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SHA-256 of the three bytes "abc" (FIPS 180-2 test vector).
    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn entry() -> ModelEntry {
        ModelEntry {
            name: ModelRole::Detection,
            version: "1".to_owned(),
            file: "model.onnx".to_owned(),
            url: "https://example.invalid/model.onnx".to_owned(),
            size: 3,
            sha256: ABC_SHA256.to_owned(),
        }
    }

    #[test]
    fn bundled_manifest_lists_every_file() {
        let manifest = ModelManifest::bundled().unwrap();
        for role in ModelRole::ALL {
            assert!(manifest.model(role).is_some(), "{role:?}");
        }
    }

    #[test]
    fn accepts_a_matching_file() {
        assert_eq!(entry().verify(b"abc"), Ok(()));
    }

    #[test]
    fn rejects_a_file_with_the_wrong_size() {
        let err = entry().verify(b"abcd").unwrap_err();
        assert!(
            matches!(err, IntegrityError::Size { actual: 4, .. }),
            "{err}"
        );
    }

    #[test]
    fn rejects_a_file_with_the_wrong_digest() {
        let err = entry().verify(b"abx").unwrap_err();
        assert!(matches!(err, IntegrityError::Digest { .. }), "{err}");
    }

    #[test]
    fn rejects_path_file_names_and_bad_digests() {
        let json = |file: &str, digest: &str| {
            format!(
                r#"{{"version":1,"models":[
                {{"name":"detection","version":"1","file":"{file}","url":"u","size":1,"sha256":"{digest}"}},
                {{"name":"recognition","version":"1","file":"r.onnx","url":"u","size":1,"sha256":"{ABC_SHA256}"}},
                {{"name":"dictionary","version":"1","file":"d.txt","url":"u","size":1,"sha256":"{ABC_SHA256}"}}]}}"#
            )
        };
        assert!(ModelManifest::parse(&json("d.onnx", ABC_SHA256)).is_ok());
        assert_eq!(
            ModelManifest::parse(&json("../d.onnx", ABC_SHA256)),
            Err(ManifestError::FileName("../d.onnx".to_owned()))
        );
        assert_eq!(
            ModelManifest::parse(&json("d.onnx", "ABC")),
            Err(ManifestError::Digest("d.onnx".to_owned()))
        );
    }

    #[test]
    fn rejects_a_manifest_without_a_recognition_model() {
        let json = format!(
            r#"{{"version":1,"models":[{{"name":"detection","version":"1","file":"d","url":"u","size":1,"sha256":"{ABC_SHA256}"}}]}}"#
        );
        assert_eq!(
            ModelManifest::parse(&json),
            Err(ManifestError::Missing(ModelRole::Recognition))
        );
    }
}
