//! Rule-based document classification.
//!
//! Each [`DocumentType`] gets a score from independent cues. A cue counts
//! once, however often it occurs, so a long document does not win on
//! repetition alone. The cues are:
//!
//! - **Words** in the six supported languages (en, ro, de, fr, es, it),
//!   matched as whole words after folding case and diacritics. Words that
//!   name the type (`BON FISCAL`, `Rechnung`, `Contract`) weigh most;
//!   words that many types share (`TOTAL`, `TVA`) weigh least and count for
//!   both receipts and invoices.
//! - **Patterns**: rows that end with an amount, e-mail addresses, phone
//!   numbers and web addresses, long prose rows, chapter headings.
//! - **Layout**: a page at least twice as tall as wide is a till roll; a
//!   landscape page with the aspect of a card (85 × 55 mm, 3.5 × 2 in) is a
//!   business card.
//! - **Recognition confidence**: the recognition model reads print. On
//!   handwriting it returns words with low confidence, so a low mean word
//!   confidence points to a handwritten note.
//!
//! The type with the highest score wins if the score is at least
//! [`MIN_SCORE`]; otherwise the document is [`DocumentType::Other`].
//! Weights were set by hand on synthetic examples; they are deterministic
//! and every match is reported in [`Classification::signals`].

use scanner_core::num::usize_to_f32;
use scanner_ocr::OcrResult;

use crate::number::Money;
use crate::text::{Row, rows};
use crate::{Classification, DocumentType, PageSize, Signal};

/// Lowest winning score; below it the document is `Other`.
pub const MIN_SCORE: f32 = 1.5;

/// A word cue: folded phrase, the type it points to, and its weight.
type WordCue = (&'static str, DocumentType, f32);

use DocumentType::{Book, BusinessCard, Contract, HandwrittenNote, Invoice, Receipt};

/// Word cues. Phrases are folded: lowercase ASCII, words separated by one
/// space, punctuation removed (`C.I.F.` is `cif`).
const WORD_CUES: &[WordCue] = &[
    // Receipts: names of the document.
    ("bon fiscal", Receipt, 3.0),
    ("receipt", Receipt, 2.0),
    ("kassenbon", Receipt, 3.0),
    ("kassenbeleg", Receipt, 3.0),
    ("ticket de caisse", Receipt, 3.0),
    ("scontrino", Receipt, 3.0),
    ("documento commerciale", Receipt, 3.0),
    ("factura simplificada", Receipt, 4.0),
    ("ticket", Receipt, 1.0),
    ("recibo", Receipt, 2.0),
    ("ricevuta", Receipt, 2.0),
    ("quittung", Receipt, 2.0),
    ("chitanta", Receipt, 2.0),
    // Receipts: payment and change.
    ("total lei", Receipt, 1.5),
    ("numerar", Receipt, 1.0),
    ("rest", Receipt, 0.5),
    ("cash", Receipt, 1.0),
    ("change", Receipt, 0.5),
    ("bar", Receipt, 0.5),
    ("bargeld", Receipt, 1.0),
    ("rueckgeld", Receipt, 1.0),
    ("ruckgeld", Receipt, 1.0),
    ("wechselgeld", Receipt, 1.0),
    ("especes", Receipt, 1.0),
    ("rendu", Receipt, 0.5),
    ("efectivo", Receipt, 1.0),
    ("cambio", Receipt, 0.5),
    ("contacting", Receipt, 1.0),
    ("resto", Receipt, 0.5),
    ("subtotal", Receipt, 1.0),
    ("zwischensumme", Receipt, 1.0),
    ("sous total", Receipt, 1.0),
    ("subtotale", Receipt, 1.0),
    ("thank you", Receipt, 0.5),
    ("multumim", Receipt, 0.5),
    ("danke", Receipt, 0.5),
    ("merci", Receipt, 0.5),
    ("gracias", Receipt, 0.5),
    ("grazie", Receipt, 0.5),
    ("nr bon", Receipt, 1.0),
    ("casa", Receipt, 0.5),
    // Shared by receipts and invoices.
    ("total", Receipt, 0.5),
    ("total", Invoice, 0.5),
    ("tva", Receipt, 0.5),
    ("tva", Invoice, 0.5),
    ("iva", Receipt, 0.5),
    ("iva", Invoice, 0.5),
    ("mwst", Receipt, 0.5),
    ("mwst", Invoice, 0.5),
    ("vat", Receipt, 0.5),
    ("vat", Invoice, 0.5),
    ("cif", Receipt, 0.5),
    ("cif", Invoice, 0.5),
    ("cui", Receipt, 0.5),
    ("cui", Invoice, 0.5),
    // Invoices.
    ("invoice", Invoice, 3.0),
    ("factura", Invoice, 3.0),
    ("facture", Invoice, 3.0),
    ("rechnung", Invoice, 3.0),
    ("fattura", Invoice, 3.0),
    ("proforma", Invoice, 1.0),
    ("invoice number", Invoice, 1.0),
    ("rechnungsnummer", Invoice, 1.0),
    ("due date", Invoice, 1.0),
    ("bill to", Invoice, 1.0),
    ("scadenta", Invoice, 1.0),
    ("furnizor", Invoice, 1.5),
    ("cumparator", Invoice, 1.5),
    ("beneficiar", Invoice, 1.0),
    ("faelligkeit", Invoice, 1.0),
    ("falligkeit", Invoice, 1.0),
    ("zahlungsziel", Invoice, 1.0),
    ("echeance", Invoice, 1.0),
    ("vencimiento", Invoice, 1.0),
    ("scadenza", Invoice, 1.0),
    ("iban", Invoice, 1.0),
    ("swift", Invoice, 0.5),
    ("ust idnr", Invoice, 1.0),
    ("partita iva", Invoice, 1.0),
    ("p iva", Invoice, 1.0),
    ("rechnungsdatum", Invoice, 1.0),
    ("numero fattura", Invoice, 1.0),
    ("numero de factura", Invoice, 1.0),
    ("nif", Invoice, 0.5),
    ("siret", Invoice, 1.0),
    ("unit price", Invoice, 0.5),
    ("pret unitar", Invoice, 1.0),
    ("einzelpreis", Invoice, 1.0),
    ("prix unitaire", Invoice, 1.0),
    ("precio unitario", Invoice, 1.0),
    ("prezzo unitario", Invoice, 1.0),
    // Contracts.
    ("contract", Contract, 3.0),
    ("agreement", Contract, 3.0),
    ("contrat", Contract, 3.0),
    ("vertrag", Contract, 3.0),
    ("contrato", Contract, 3.0),
    ("contratto", Contract, 3.0),
    ("article", Contract, 1.0),
    ("articolul", Contract, 1.0),
    ("artikel", Contract, 1.0),
    ("articulo", Contract, 1.0),
    ("articolo", Contract, 1.0),
    ("clause", Contract, 1.0),
    ("clauza", Contract, 1.0),
    ("clausula", Contract, 1.0),
    ("clausola", Contract, 1.0),
    ("parties", Contract, 1.0),
    ("partile", Contract, 1.0),
    ("parteien", Contract, 1.0),
    ("les parties", Contract, 1.0),
    ("las partes", Contract, 1.0),
    ("le parti", Contract, 1.0),
    ("hereby", Contract, 1.0),
    ("whereas", Contract, 1.0),
    ("prezentul", Contract, 1.0),
    ("termination", Contract, 1.0),
    ("reziliere", Contract, 1.0),
    ("kundigung", Contract, 1.0),
    ("resiliation", Contract, 1.0),
    ("rescision", Contract, 1.0),
    ("recesso", Contract, 1.0),
    ("obligations", Contract, 1.0),
    ("obligatiile", Contract, 1.0),
    ("pflichten", Contract, 1.0),
    ("obligaciones", Contract, 1.0),
    ("obblighi", Contract, 1.0),
    ("signature", Contract, 0.5),
    ("semnatura", Contract, 0.5),
    ("unterschrift", Contract, 0.5),
    ("firma", Contract, 0.5),
    // Business cards: job titles.
    ("manager", BusinessCard, 0.5),
    ("director", BusinessCard, 0.5),
    ("ceo", BusinessCard, 0.5),
    ("engineer", BusinessCard, 0.5),
    ("inginer", BusinessCard, 0.5),
    ("geschaftsfuhrer", BusinessCard, 0.5),
    ("directeur", BusinessCard, 0.5),
    ("gerente", BusinessCard, 0.5),
    ("direttore", BusinessCard, 0.5),
    ("consultant", BusinessCard, 0.5),
    // Books: chapter headings.
    ("chapter", Book, 1.5),
    ("capitolul", Book, 1.5),
    ("kapitel", Book, 1.5),
    ("chapitre", Book, 1.5),
    ("capitol", Book, 1.5),
    ("capitolo", Book, 1.5),
];

/// German compound nouns end with the word that names the document
/// (`Mietvertrag`, `Stromrechnung`), so these cues match the end of a word.
const SUFFIX_CUES: &[WordCue] = &[
    ("vertrag", Contract, 3.0),
    ("rechnung", Invoice, 3.0),
    ("vereinbarung", Contract, 2.0),
];

/// Words that label a phone number.
const PHONE_LABELS: &[&str] = &[
    "tel", "phone", "mobil", "mobile", "telefon", "fax", "mob", "t", "m",
];

/// Page aspect (long side / short side) at or above which a page is a till roll.
const RECEIPT_ASPECT: f32 = 2.0;
/// Aspect range of business cards: ISO 7810 ID-1 is 1.586, 90 × 50 mm is 1.8.
const CARD_ASPECT: std::ops::RangeInclusive<f32> = 1.45..=1.95;
/// Mean word confidence below which the text is probably handwritten.
const HANDWRITING_CONFIDENCE: f32 = 0.6;
/// Mean word confidence below which handwriting is possible.
const UNSURE_CONFIDENCE: f32 = 0.75;
/// Words on a page of continuous prose.
const BOOK_WORDS: usize = 150;
/// Words a business card has at most.
const CARD_WORDS: usize = 40;

#[derive(Debug, Default)]
struct Scores {
    signals: Vec<Signal>,
}

impl Scores {
    fn add(&mut self, cue: &str, document_type: DocumentType, weight: f32) {
        self.signals.push(Signal {
            cue: cue.to_owned(),
            document_type,
            weight,
        });
    }

    fn score(&self, document_type: DocumentType) -> f32 {
        self.signals
            .iter()
            .filter(|s| s.document_type == document_type)
            .map(|s| s.weight)
            .sum()
    }
}

fn has_email(row: &Row) -> bool {
    row.tokens.iter().any(|t| {
        t.text
            .split_once('@')
            .is_some_and(|(user, domain)| !user.is_empty() && domain.contains('.'))
    })
}

fn has_url(row: &Row) -> bool {
    row.tokens.iter().any(|t| {
        let lower = t.text.to_ascii_lowercase();
        lower.starts_with("www.") || lower.starts_with("http")
    })
}

/// A row that, after an optional label, has only phone characters and
/// 9 to 15 digits.
fn has_phone(row: &Row) -> bool {
    let rest: Vec<&str> = row
        .tokens
        .iter()
        .filter(|t| !PHONE_LABELS.contains(&t.key.as_str()))
        .map(|t| t.text.as_str())
        .collect();
    let text = rest.concat();
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let phone_chars = text
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '(' | ')' | '-' | '.' | '/'));
    phone_chars && (9..=15).contains(&digits) && !text.contains(',')
}

fn has_money(row: &Row) -> bool {
    row.tokens.iter().any(|t| Money::parse(&t.text).is_some())
}

/// Prose: six or more words, most of them letters, and no amount.
fn is_prose(row: &Row) -> bool {
    let words = row.keys().count();
    let letters = row
        .keys()
        .filter(|k| k.chars().any(|c| c.is_ascii_alphabetic()))
        .count();
    words >= 6 && letters.saturating_mul(10) >= words.saturating_mul(8) && !has_money(row)
}

fn word_cues(rows: &[Row], scores: &mut Scores) {
    let keys: Vec<Vec<&str>> = rows.iter().map(|r| r.keys().collect()).collect();
    for &(phrase, document_type, weight) in WORD_CUES {
        if keys.iter().any(|k| crate::text::contains_phrase(k, phrase)) {
            scores.add(phrase, document_type, weight);
        }
    }
    for &(suffix, document_type, weight) in SUFFIX_CUES {
        let matched = keys
            .iter()
            .flatten()
            .any(|k| k.len() > suffix.len() && k.ends_with(suffix));
        if matched {
            scores.add(&format!("…{suffix}"), document_type, weight);
        }
    }
    if rows
        .iter()
        .any(|r| r.tokens.iter().any(|t| t.text.contains('§')))
    {
        scores.add("§", Contract, 1.0);
    }
    if rows
        .iter()
        .filter_map(|r| r.tokens.first())
        .filter(|t| matches!(t.key.as_str(), "art" | "articolul" | "article" | "artikel"))
        .count()
        >= 2
    {
        scores.add("numbered articles", Contract, 1.5);
    }
}

fn pattern_cues(rows: &[Row], words: usize, scores: &mut Scores) {
    let money_rows = rows.iter().filter(|r| has_money(r)).count();
    if money_rows >= 3 && money_rows.saturating_mul(10) >= rows.len().saturating_mul(3) {
        scores.add("amount column", Receipt, 1.0);
        scores.add("amount column", Invoice, 0.5);
    }
    let email = rows.iter().any(has_email);
    let phone = rows.iter().any(has_phone);
    let url = rows.iter().any(has_url);
    if email {
        scores.add("e-mail address", BusinessCard, 1.5);
    }
    if phone {
        scores.add("phone number", BusinessCard, 1.0);
    }
    if url {
        scores.add("web address", BusinessCard, 0.5);
    }
    if (email || phone) && words <= CARD_WORDS && money_rows == 0 {
        scores.add("short contact text", BusinessCard, 1.5);
    }
    let prose = rows.iter().filter(|r| is_prose(r)).count();
    if words >= BOOK_WORDS && prose.saturating_mul(10) >= rows.len().saturating_mul(6) {
        scores.add("continuous prose", Book, 2.0);
    }
    let page_number = |row: Option<&Row>| {
        row.is_some_and(|r| {
            r.tokens.len() == 1
                && r.tokens.first().is_some_and(|t| {
                    (1..=4).contains(&t.text.len()) && t.text.chars().all(|c| c.is_ascii_digit())
                })
        })
    };
    if words >= BOOK_WORDS && (page_number(rows.first()) || page_number(rows.last())) {
        scores.add("page number", Book, 0.5);
    }
}

fn layout_cues(size: PageSize, words: usize, scores: &mut Scores) {
    if size.width <= 0.0 || size.height <= 0.0 {
        return;
    }
    let (long, short) = if size.height >= size.width {
        (size.height, size.width)
    } else {
        (size.width, size.height)
    };
    let aspect = long / short;
    if size.height > size.width && aspect >= RECEIPT_ASPECT {
        scores.add("narrow tall page", Receipt, 2.0);
    }
    if size.width > size.height && CARD_ASPECT.contains(&aspect) && words <= CARD_WORDS {
        scores.add("card-sized page", BusinessCard, 1.5);
    }
}

fn confidence_cues(rows: &[Row], scores: &mut Scores) {
    let confidences: Vec<f32> = rows
        .iter()
        .flat_map(|r| &r.tokens)
        .filter(|t| !t.key.is_empty())
        .map(|t| t.confidence)
        .collect();
    if confidences.len() < 3 {
        return;
    }
    let mean = confidences.iter().sum::<f32>() / usize_to_f32(confidences.len());
    if mean < HANDWRITING_CONFIDENCE {
        scores.add("low recognition confidence", HandwrittenNote, 2.5);
    } else if mean < UNSURE_CONFIDENCE {
        scores.add("uneven recognition confidence", HandwrittenNote, 1.0);
    }
}

/// Classifies a document from the OCR results of its pages.
///
/// `size` is the size of the first page in pixels, if known; it adds the
/// layout cues. A document without recognized text is
/// [`DocumentType::Other`] with confidence 0.
#[must_use]
pub fn classify(pages: &[OcrResult], size: Option<PageSize>) -> Classification {
    let rows = rows(pages);
    let words = rows.iter().map(|r| r.keys().count()).sum::<usize>();
    if words == 0 {
        return Classification {
            document_type: DocumentType::Other,
            confidence: 0.0,
            signals: Vec::new(),
        };
    }
    let mut scores = Scores::default();
    word_cues(&rows, &mut scores);
    pattern_cues(&rows, words, &mut scores);
    if let Some(size) = size {
        layout_cues(size, words, &mut scores);
    }
    confidence_cues(&rows, &mut scores);

    let mut ranked: Vec<(DocumentType, f32)> = DocumentType::CLASSIFIED
        .iter()
        .map(|&t| (t, scores.score(t)))
        .collect();
    // Stable sort: equal scores keep the order of `CLASSIFIED`.
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (best_type, best) = ranked
        .first()
        .copied()
        .unwrap_or((DocumentType::Other, 0.0));
    let second = ranked.get(1).map_or(0.0, |r| r.1);
    let (document_type, confidence) = if best >= MIN_SCORE {
        // The margin over the runner-up, damped so that one strong cue
        // alone does not give certainty.
        (best_type, best / (best + second + 1.0))
    } else {
        (DocumentType::Other, (MIN_SCORE - best) / MIN_SCORE * 0.5)
    };
    Classification {
        document_type,
        confidence: confidence.clamp(0.0, 1.0),
        signals: scores.signals,
    }
}
