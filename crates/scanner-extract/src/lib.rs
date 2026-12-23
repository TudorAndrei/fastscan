//! Document classification and receipt data extraction from OCR results.
//!
//! Everything here runs on the device, is deterministic and uses no model:
//! [`classify`] scores word, pattern, layout and confidence cues, and
//! [`extract_receipt`] reads receipt fields with locale-aware number, date
//! and currency rules. Both work on the [`OcrResult`] of `scanner-ocr`, so
//! they do not depend on an OCR backend.
//!
//! # Examples
//!
//! ```
//! use scanner_core::BoundingBox;
//! use scanner_extract::{DocumentType, classify, extract_receipt};
//! use scanner_ocr::{OcrResult, TextBlock, TextLine};
//!
//! let line = |text: &str, y: f32| TextLine {
//!     text: text.to_owned(),
//!     bounds: BoundingBox { x: 10.0, y, width: 300.0, height: 20.0 },
//!     words: Vec::new(),
//! };
//! let page = OcrResult {
//!     blocks: vec![TextBlock {
//!         lines: vec![
//!             line("MEGA SHOP SRL", 10.0),
//!             line("BON FISCAL", 40.0),
//!             line("PAINE 4,50 A", 70.0),
//!             line("TOTAL LEI 4,50", 100.0),
//!         ],
//!         ..TextBlock::default()
//!     }],
//!     ..OcrResult::default()
//! };
//! assert_eq!(classify(std::slice::from_ref(&page), None).document_type, DocumentType::Receipt);
//! let receipt = extract_receipt(&page);
//! assert_eq!(receipt.total.map(|t| t.value.to_string()).as_deref(), Some("4.50"));
//! ```

mod classify;
mod datetime;
mod number;
mod receipt;
mod text;

use scanner_core::BoundingBox;
pub use scanner_ocr::OcrResult;

pub use classify::{MIN_SCORE, classify};
pub use datetime::{Date, Time};
pub use number::{Decimal, Money, ParseNumberError};
pub use receipt::{extract_receipt, extract_receipt_pages};

/// Kinds of document that classification assigns (spec section 13.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum DocumentType {
    /// A till receipt.
    Receipt,
    /// An invoice.
    Invoice,
    /// A contract or agreement.
    Contract,
    /// A business card.
    BusinessCard,
    /// A book or other continuous prose.
    Book,
    /// A handwritten note.
    HandwrittenNote,
    /// Anything else.
    Other,
}

impl DocumentType {
    /// The types that have cues, in tie-break order.
    pub const CLASSIFIED: [Self; 6] = [
        Self::Receipt,
        Self::Invoice,
        Self::Contract,
        Self::BusinessCard,
        Self::Book,
        Self::HandwrittenNote,
    ];
}

/// Page size in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct PageSize {
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// One cue that matched, and what it added to a type's score.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct Signal {
    /// What matched: a folded phrase such as `bon fiscal`, or a pattern
    /// name such as `narrow tall page`.
    pub cue: String,
    /// The type the cue points to.
    pub document_type: DocumentType,
    /// Score added.
    pub weight: f32,
}

/// Result of [`classify`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct Classification {
    /// The most likely type.
    pub document_type: DocumentType,
    /// Confidence in `0.0..=1.0`.
    pub confidence: f32,
    /// Every cue that matched, for every type.
    pub signals: Vec<Signal>,
}

/// Where a value was read: a word box on a page.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct Source {
    /// Page index, from 0.
    pub page: u32,
    /// Word box in page pixels.
    pub bounds: BoundingBox,
}

/// An extracted value with its confidence and source words.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct Field<T> {
    /// The value.
    pub value: T,
    /// Confidence in `0.0..=1.0`: the recognition confidence of the source
    /// words, lowered when a rule had to guess.
    pub confidence: f32,
    /// Words the value was read from.
    pub sources: Vec<Source>,
}

/// A currency that receipts in the supported languages use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "UPPERCASE")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum Currency {
    /// Romanian leu (`RON`, `lei`).
    Ron,
    /// Euro (`EUR`, `€`).
    Eur,
    /// US dollar (`USD`, `$`).
    Usd,
    /// Pound sterling (`GBP`, `£`).
    Gbp,
    /// Swiss franc (`CHF`).
    Chf,
}

/// How a receipt was paid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum PaymentMethod {
    /// Cash.
    Cash,
    /// Bank card.
    Card,
}

/// One tax (VAT) line.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct TaxLine {
    /// Tax class letter, such as `A` on Romanian and German receipts.
    pub label: Option<String>,
    /// Rate in percent.
    pub rate: Option<Field<Decimal>>,
    /// Tax amount.
    pub amount: Field<Money>,
}

/// One purchased item.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct LineItem {
    /// Item text as printed.
    pub description: Field<String>,
    /// Quantity, if printed.
    pub quantity: Option<Field<Decimal>>,
    /// Price of one unit, if printed.
    pub unit_price: Option<Field<Money>>,
    /// Line amount; negative for a discount.
    pub amount: Field<Money>,
}

/// Fields read from a receipt. Every field is optional: a field that is
/// not found is `None` (or empty), never a guess without a source.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct ReceiptData {
    /// Shop or company name.
    pub merchant: Option<Field<String>>,
    /// Merchant tax id, such as the Romanian CIF/CUI.
    pub tax_id: Option<Field<String>>,
    /// Purchase date.
    pub date: Option<Field<Date>>,
    /// Purchase time.
    pub time: Option<Field<Time>>,
    /// Currency of the amounts.
    pub currency: Option<Field<Currency>>,
    /// Amount before tax or before discounts, if printed.
    pub subtotal: Option<Field<Money>>,
    /// Amount paid.
    pub total: Option<Field<Money>>,
    /// Tax lines.
    pub taxes: Vec<TaxLine>,
    /// Payment method.
    pub payment_method: Option<Field<PaymentMethod>>,
    /// Purchased items, in printed order.
    pub items: Vec<LineItem>,
}
