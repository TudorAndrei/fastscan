//! Changes to existing PDFs with `lopdf`: merge, split and password protection.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{
    Dictionary, Document, EncryptionState, EncryptionVersion, LoadOptions, Object, ObjectId,
    Permissions,
};
use scanner_core::ScannerError;

use crate::{PRODUCER, PdfPassword};

/// Largest decompressed stream accepted from an input PDF (64 MiB).
const MAX_DECOMPRESSED_SIZE: usize = 64 * 1024 * 1024;

/// Longest password that AES-256 (revision 6) uses, in UTF-8 bytes.
const MAX_PASSWORD_BYTES: usize = 127;

/// Name of the AES-256 crypt filter.
const CRYPT_FILTER: &[u8] = b"StdCF";

/// Page-tree attributes that a page can inherit from its parents.
const INHERITED: [&[u8]; 4] = [b"MediaBox", b"CropBox", b"Resources", b"Rotate"];

/// An inclusive, 1-based page range, for example pages 2 to 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct PageRange {
    /// First page, counted from 1.
    pub first: u32,
    /// Last page, included.
    pub last: u32,
}

impl PageRange {
    /// Creates the range `first..=last`.
    #[must_use]
    pub const fn new(first: u32, last: u32) -> Self {
        Self { first, last }
    }

    /// Returns `true` if `page` is in the range.
    #[must_use]
    pub const fn contains(self, page: u32) -> bool {
        self.first <= page && page <= self.last
    }
}

/// Reads an unencrypted PDF with bounded decompression.
///
/// Every page in the page tree must be a dictionary. A tree that refers to a missing object
/// gives a page count that a split or merge cannot keep.
fn load(bytes: &[u8]) -> Result<Document, ScannerError> {
    let options = LoadOptions::with_max_decompressed_size(MAX_DECOMPRESSED_SIZE);
    let doc =
        Document::load_mem_with_options(bytes, options).map_err(|_| ScannerError::InvalidPdf)?;
    let pages = doc.get_pages();
    if doc.is_encrypted() || doc.was_encrypted() || pages.is_empty() {
        return Err(ScannerError::InvalidPdf);
    }
    if !pages.values().all(|id| doc.get_dictionary(*id).is_ok()) {
        return Err(ScannerError::InvalidPdf);
    }
    Ok(doc)
}

fn save(doc: &mut Document) -> Result<Vec<u8>, ScannerError> {
    let mut out = Vec::new();
    doc.save_to(&mut out)
        .map_err(|_| ScannerError::PdfGenerationFailed)?;
    Ok(out)
}

/// Returns the number of pages of a PDF.
///
/// # Errors
///
/// [`ScannerError::InvalidPdf`] if `pdf` is malformed, encrypted or has no pages.
pub fn page_count(pdf: &[u8]) -> Result<usize, ScannerError> {
    Ok(load(pdf)?.get_pages().len())
}

/// Looks up `key` on `page_id` or the nearest page-tree node above it.
fn inherited(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut current = page_id;
    let mut seen = HashSet::new();
    while seen.insert(current) {
        let node = doc.get_dictionary(current).ok()?;
        if let Ok(value) = node.get(key) {
            return Some(value.clone());
        }
        current = node.get(b"Parent").and_then(Object::as_reference).ok()?;
    }
    None
}

/// Merges PDFs into one document, keeping the page order of `inputs`.
///
/// Pages, their content and resources are kept; document-level parts such
/// as outlines, forms and metadata of the inputs are dropped.
///
/// # Errors
///
/// - [`ScannerError::InvalidPdf`] if an input is malformed, encrypted or has no pages.
/// - [`ScannerError::PdfGenerationFailed`] if `inputs` is empty or the result cannot be written.
pub fn merge_pdfs(inputs: &[&[u8]]) -> Result<Vec<u8>, ScannerError> {
    if inputs.is_empty() {
        return Err(ScannerError::PdfGenerationFailed);
    }
    let mut merged = Document::with_version("1.7");
    let pages_id = merged
        .try_new_object_id()
        .map_err(|_| ScannerError::PdfGenerationFailed)?;
    let mut kids = Vec::new();
    for bytes in inputs {
        let mut doc = load(bytes)?;
        let start = merged
            .max_id
            .checked_add(1)
            .ok_or(ScannerError::PdfGenerationFailed)?;
        doc.renumber_objects_with(start);
        merged.max_id = merged.max_id.max(doc.max_id);
        let mut pages: BTreeMap<ObjectId, Dictionary> = BTreeMap::new();
        for page_id in doc.get_pages().into_values() {
            let mut page = doc
                .get_dictionary(page_id)
                .map_err(|_| ScannerError::InvalidPdf)?
                .clone();
            for key in INHERITED {
                if let Some(value) = inherited(&doc, page_id, key) {
                    page.set(key, value);
                }
            }
            page.set("Parent", pages_id);
            pages.insert(page_id, page);
            kids.push(Object::Reference(page_id));
        }
        for (id, object) in doc.objects {
            if let Some(page) = pages.remove(&id) {
                merged.objects.insert(id, Object::Dictionary(page));
                continue;
            }
            let kind = object.as_dict().and_then(|d| d.get(b"Type")).ok();
            let is_tree =
                matches!(kind, Some(Object::Name(name)) if name == b"Catalog" || name == b"Pages");
            if !is_tree {
                merged.objects.insert(id, object);
            }
        }
    }
    let count = i64::try_from(kids.len()).map_err(|_| ScannerError::PdfGenerationFailed)?;
    let mut tree = Dictionary::new();
    tree.set("Type", Object::Name(b"Pages".to_vec()));
    tree.set("Kids", Object::Array(kids));
    tree.set("Count", count);
    merged.objects.insert(pages_id, Object::Dictionary(tree));
    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", pages_id);
    let catalog_id = merged.add_object(catalog);
    merged.trailer.set("Root", catalog_id);
    let mut info = Dictionary::new();
    info.set("Producer", Object::string_literal(PRODUCER));
    let info_id = merged.add_object(info);
    merged.trailer.set("Info", info_id);
    merged.prune_objects();
    merged.renumber_objects();
    save(&mut merged)
}

/// Splits a PDF into one document per range, in the order of `ranges`.
///
/// # Errors
///
/// - [`ScannerError::InvalidPdf`] if `pdf` is malformed, encrypted or has no pages.
/// - [`ScannerError::InvalidOptions`] if `ranges` is empty, or a range is
///   empty, starts at 0 or ends after the last page.
pub fn split_pdf(pdf: &[u8], ranges: &[PageRange]) -> Result<Vec<Vec<u8>>, ScannerError> {
    let doc = load(pdf)?;
    let count = u32::try_from(doc.get_pages().len()).map_err(|_| ScannerError::InvalidPdf)?;
    if ranges.is_empty() {
        return Err(ScannerError::InvalidOptions("no page range"));
    }
    if ranges
        .iter()
        .any(|r| r.first == 0 || r.first > r.last || r.last > count)
    {
        return Err(ScannerError::InvalidOptions("page range out of bounds"));
    }
    ranges
        .iter()
        .map(|range| {
            let mut part = doc.clone();
            let drop: Vec<u32> = (1..=count).filter(|p| !range.contains(*p)).collect();
            part.delete_pages(&drop);
            part.prune_objects();
            part.renumber_objects();
            save(&mut part)
        })
        .collect()
}

/// Checks a password before encryption.
pub fn validate_password(password: &PdfPassword) -> Result<(), ScannerError> {
    if password.user.is_empty() {
        return Err(ScannerError::InvalidOptions("empty user password"));
    }
    let owner_len = password.owner.as_ref().map_or(0, String::len);
    if password.user.len() > MAX_PASSWORD_BYTES || owner_len > MAX_PASSWORD_BYTES {
        return Err(ScannerError::InvalidOptions(
            "password longer than 127 bytes",
        ));
    }
    Ok(())
}

/// Encrypts a PDF with AES-256 (PDF 2.0 security handler, revision 6).
///
/// Opening the file needs `password.user` (or the owner password). All
/// permissions stay granted; the owner password, if any, only controls
/// changes to the security settings. Without an owner password the user
/// password is used for both.
///
/// # Errors
///
/// - [`ScannerError::InvalidOptions`] if the user password is empty or a
///   password is longer than 127 bytes.
/// - [`ScannerError::InvalidPdf`] if `pdf` is malformed or already encrypted.
/// - [`ScannerError::PdfGenerationFailed`] if no random key is available or
///   the result cannot be written.
pub fn protect_pdf(pdf: &[u8], password: &PdfPassword) -> Result<Vec<u8>, ScannerError> {
    validate_password(password)?;
    let mut doc = load(pdf)?;
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).map_err(|_| ScannerError::PdfGenerationFailed)?;
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let version = EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(CRYPT_FILTER.to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: CRYPT_FILTER.to_vec(),
        string_filter: CRYPT_FILTER.to_vec(),
        owner_password: password.owner.as_deref().unwrap_or(&password.user),
        user_password: &password.user,
        permissions: Permissions::all(),
    };
    let state =
        EncryptionState::try_from(version).map_err(|_| ScannerError::PdfGenerationFailed)?;
    // AES-256 revision 6 is PDF 2.0; for 1.7 readers it is Adobe extension level 8.
    let mut adobe = Dictionary::new();
    adobe.set("BaseVersion", Object::Name(b"1.7".to_vec()));
    adobe.set("ExtensionLevel", 8);
    let mut extensions = Dictionary::new();
    extensions.set("ADBE", adobe);
    doc.catalog_mut()
        .map_err(|_| ScannerError::InvalidPdf)?
        .set("Extensions", extensions);
    doc.encrypt(&state)
        .map_err(|_| ScannerError::PdfGenerationFailed)?;
    save(&mut doc)
}
