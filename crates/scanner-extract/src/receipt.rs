//! Receipt data extraction.
//!
//! A receipt has a header (merchant, address, tax id, date), an item list,
//! a total block (subtotal, total, taxes) and a payment block. The rules
//! below find these parts by label words in the six supported languages and
//! read the values next to them:
//!
//! - **Total**: the largest amount on a row labeled `TOTAL`, `SUMME`,
//!   `TOTALE`, `MONTANT`… that is not a subtotal, tax or change row; if the
//!   row has no amount, the amount on the next row.
//! - **Taxes**: rows labeled `TVA`, `IVA`, `MwSt`, `VAT`… with an amount,
//!   and, after the total, rows with a rate (`19%`) and at least two
//!   amounts (a VAT table). In a table row, the tax is the amount that
//!   equals the rate applied to another amount on the row.
//! - **Items**: rows above the total block that end with an amount. A
//!   quantity is read from `2 x 3,50` or `2,000 BUC x 3,50`, on the item
//!   row or on the row above it (Romanian fiscal printers).
//! - **Header fields**: the first text row is the merchant; dates, times,
//!   currencies, tax ids and payment words are found anywhere.
//!
//! Each value keeps the boxes of the words it came from and a confidence:
//! the mean recognition confidence of those words, times a factor below 1
//! when a rule had to guess (for example a computed item amount).

use scanner_core::num::usize_to_f32;
use scanner_ocr::OcrResult;

use crate::number::{Decimal, Money};
use crate::text::{Row, Token, key, rows};
use crate::{Currency, Date, Field, LineItem, PaymentMethod, ReceiptData, Source, TaxLine, Time};

const TOTAL: &[&str] = &[
    "total",
    "total lei",
    "total de plata",
    "suma",
    "summe",
    "gesamt",
    "gesamtbetrag",
    "gesamtsumme",
    "zu zahlen",
    "total a pagar",
    "importe",
    "totale",
    "totale complessivo",
    "importo",
    "montant",
    "net a payer",
    "a payer",
    "total ttc",
    "amount due",
    "balance due",
    "grand total",
    "total due",
];
const SUBTOTAL: &[&str] = &[
    "subtotal",
    "sub total",
    "zwischensumme",
    "sous total",
    "subtotale",
    "total partial",
];
const TAX: &[&str] = &[
    "tva", "iva", "mwst", "ust", "vat", "tax", "taxe", "steuer", "impuesto", "imposta",
];
const TAX_ID_LABELS: &[&str] = &[
    "cif",
    "cui",
    "cod fiscal",
    "cod identificare fiscala",
    "ust idnr",
    "vat no",
    "vat number",
    "vat reg",
    "p iva",
    "partita iva",
    "nif",
    "cif nif",
    "steuernummer",
    "st nr",
    "uid",
    "tva intracom",
    "siret",
    "cod fiscale",
];
const CHANGE: &[&str] = &[
    "rest",
    "change",
    "rueckgeld",
    "ruckgeld",
    "wechselgeld",
    "rendu",
    "cambio",
    "resto",
    "monnaie",
];
const CASH: &[&str] = &[
    "numerar",
    "cash",
    "bar",
    "bargeld",
    "especes",
    "efectivo",
    "contacting",
    "contante",
];
const CARD: &[&str] = &[
    "card",
    "carte",
    "karte",
    "ec karte",
    "girocard",
    "tarjeta",
    "carta",
    "visa",
    "mastercard",
    "maestro",
    "contactless",
    "cb",
    "carte bancaire",
    "kartenzahlung",
    "bancomat",
];
const DATE_LABELS: &[&str] = &[
    "data", "date", "datum", "fecha", "ora", "time", "uhrzeit", "heure",
];
/// Header words: a row with one of them is not an item.
const HEADER: &[&str] = &[
    "str",
    "strada",
    "tel",
    "telefon",
    "phone",
    "bon fiscal",
    "receipt",
    "casa",
    "casier",
    "operator",
    "nr bon",
    "bon nr",
    "kasse",
    "bediener",
    "caisse",
    "caissier",
    "cajero",
    "cassa",
    "cassiere",
    "www",
    "fax",
    "articole",
    "artikel",
];
/// Unit words printed between a quantity and `x`.
const UNITS: &[&str] = &[
    "buc", "st", "stk", "stuck", "pcs", "pc", "kg", "g", "l", "pz", "ud", "uds", "u", "un", "unit",
    "m",
];

/// Confidence factor for a value found without its label.
const UNLABELED: f32 = 0.8;
/// Confidence factor for a value computed instead of read.
const COMPUTED: f32 = 0.7;
/// Confidence factor when quantity × unit price does not match the amount.
const INCONSISTENT: f32 = 0.6;
/// Rows from the top in which the merchant name is looked for.
const MERCHANT_ROWS: usize = 5;

fn mean_confidence(tokens: &[&Token]) -> f32 {
    if tokens.is_empty() {
        return 0.0;
    }
    tokens.iter().map(|t| t.confidence).sum::<f32>() / usize_to_f32(tokens.len())
}

fn field<T>(value: T, tokens: &[&Token], factor: f32) -> Field<T> {
    Field {
        value,
        confidence: (mean_confidence(tokens) * factor).clamp(0.0, 1.0),
        sources: tokens
            .iter()
            .map(|t| Source {
                page: t.page,
                bounds: t.bounds,
            })
            .collect(),
    }
}

fn scale<T>(mut field: Field<T>, factor: f32) -> Field<T> {
    field.confidence = (field.confidence * factor).clamp(0.0, 1.0);
    field
}

/// A money token: an amount, not a rate (`19,00%`) or a date.
fn money(token: &Token) -> Option<Money> {
    if token.text.contains('%') || token.text.matches(['.', ',']).count() > 2 {
        return None;
    }
    Money::parse(&token.text)
}

/// Amounts on a row with their token index, left to right.
fn amounts(row: &Row) -> Vec<(usize, Money)> {
    row.tokens
        .iter()
        .enumerate()
        .filter_map(|(i, t)| money(t).map(|m| (i, m)))
        .collect()
}

fn rightmost_amount(row: &Row) -> Option<Field<Money>> {
    let (index, value) = amounts(row).pop()?;
    let token = row.tokens.get(index)?;
    Some(field(value, &[token], 1.0))
}

/// A row with only an amount (and maybe a currency or tax class).
fn lone_amount(row: &Row) -> Option<Field<Money>> {
    let letters = row
        .keys()
        .filter(|k| k.chars().any(|c| c.is_ascii_alphabetic()) && k.len() > 3)
        .count();
    if letters > 0 {
        return None;
    }
    rightmost_amount(row)
}

fn is_total_row(row: &Row) -> bool {
    row.has_phrase(TOTAL)
        && !row.has_phrase(SUBTOTAL)
        && !row.has_phrase(TAX)
        && !row.has_phrase(CHANGE)
}

/// The amount of a labeled row, or of the next row if the label stands alone.
fn labeled_amount(rows: &[Row], index: usize) -> Option<Field<Money>> {
    let row = rows.get(index)?;
    rightmost_amount(row).or_else(|| {
        let next = rows.get(index.checked_add(1)?)?;
        lone_amount(next).map(|f| scale(f, UNLABELED))
    })
}

fn find_total(rows: &[Row]) -> Option<Field<Money>> {
    rows.iter()
        .enumerate()
        .filter(|(_, r)| is_total_row(r))
        .filter_map(|(i, _)| labeled_amount(rows, i))
        // The largest labeled amount: a receipt may also print smaller
        // totals such as `TOTAL DISCOUNT`.
        .reduce(|best, f| if f.value > best.value { f } else { best })
}

fn find_subtotal(rows: &[Row]) -> Option<Field<Money>> {
    rows.iter()
        .enumerate()
        .filter(|(_, r)| r.has_phrase(SUBTOTAL))
        .find_map(|(i, _)| labeled_amount(rows, i))
}

/// Reads a rate such as `19%`, `19,00%`, `A=19,00%` or `19 %`. Returns the
/// rate, its token index and the tax class letter if one is attached.
fn rate(row: &Row) -> Option<(usize, Decimal, Option<String>)> {
    for (i, token) in row.tokens.iter().enumerate() {
        let (label, number) = match token.text.split_once('=') {
            Some((label, number)) => (Some(label), number),
            None => (None, token.text.as_str()),
        };
        let percent_next = row
            .tokens
            .get(i.saturating_add(1))
            .is_some_and(|t| t.text == "%");
        if !number.ends_with('%') && !percent_next {
            continue;
        }
        let Some(value) = Decimal::parse(number) else {
            continue;
        };
        if value.thousandths() > 100_000 {
            continue;
        }
        let label = label
            .map(key)
            .filter(|l| l.len() == 1)
            .map(|l| l.to_ascii_uppercase());
        return Some((i, value, label));
    }
    None
}

/// The tax class letter printed before the rate (`TVA A 19%`).
fn class_letter(row: &Row, before: usize) -> Option<String> {
    row.tokens
        .get(..before)?
        .iter()
        .rev()
        .find(|t| t.key.len() == 1 && t.key.chars().all(|c| matches!(c, 'a'..='e')))
        .map(|t| t.key.to_ascii_uppercase())
}

/// The tax amount on a row with a rate: an amount that is the rate applied
/// to another amount on the row (net) or included in it (gross).
fn tax_amount(row: &Row, rate: Decimal) -> Option<(usize, Money)> {
    let found = amounts(row);
    let matches = |tax: Money, other: Money| {
        let near = |m: Option<Money>| m.is_some_and(|m| m.distance(tax) <= 1);
        other != tax && (near(rate.percent_of(other)) || near(rate.included_in(other)))
    };
    found
        .iter()
        .find(|(_, tax)| found.iter().any(|(_, other)| matches(*tax, *other)))
        .copied()
        .or_else(|| found.last().copied())
}

fn tax_line(row: &Row) -> Option<TaxLine> {
    let tokens = &row.tokens;
    match rate(row) {
        Some((rate_index, value, label)) => {
            let (amount_index, amount) = tax_amount(row, value)?;
            let rate_token = tokens.get(rate_index)?;
            Some(TaxLine {
                label: label.or_else(|| class_letter(row, rate_index)),
                rate: Some(field(value, &[rate_token], 1.0)),
                amount: field(amount, &[tokens.get(amount_index)?], 1.0),
            })
        }
        None => Some(TaxLine {
            label: amounts(row).last().and_then(|&(i, _)| class_letter(row, i)),
            rate: None,
            amount: rightmost_amount(row)?,
        }),
    }
}

fn find_taxes(rows: &[Row], total_index: Option<usize>) -> Vec<TaxLine> {
    let after_total = |i: usize| total_index.is_some_and(|t| i > t);
    let mut lines: Vec<(bool, TaxLine)> = rows
        .iter()
        .enumerate()
        .filter(|(i, r)| {
            let labeled = r.has_phrase(TAX) && !is_tax_id_row(r);
            let table = after_total(*i) && rate(r).is_some() && amounts(r).len() >= 2;
            (labeled || table) && !r.has_phrase(SUBTOTAL)
        })
        .filter_map(|(_, r)| Some((r.has_phrase(&["total"]), tax_line(r)?)))
        .collect();
    // `TOTAL TVA` sums the rate lines; keep it only when there are none.
    if lines.iter().any(|(_, l)| l.rate.is_some()) {
        lines.retain(|(is_total, _)| !is_total);
    }
    lines.into_iter().map(|(_, l)| l).collect()
}

/// A token with at least six digits that is not an amount.
fn looks_like_id(token: &Token) -> bool {
    token.key.chars().filter(char::is_ascii_digit).count() >= 6
        && Money::parse(&token.text).is_none()
}

/// A tax id label followed by an id (`CIF: RO 6719278`). `DI CUI IVA` is
/// not one: Italian `cui` means "of which".
fn is_tax_id_row(row: &Row) -> bool {
    row.has_phrase(TAX_ID_LABELS) && row.tokens.iter().any(looks_like_id)
}

fn find_tax_id(rows: &[Row]) -> Option<Field<String>> {
    for row in rows.iter().filter(|r| is_tax_id_row(r)) {
        for (i, token) in row.tokens.iter().enumerate() {
            if looks_like_id(token) {
                // `RO 12345678`: a country prefix printed as its own word.
                let prefix = i
                    .checked_sub(1)
                    .and_then(|p| row.tokens.get(p))
                    .filter(|p| p.key.len() == 2 && p.key.chars().all(|c| c.is_ascii_alphabetic()))
                    .filter(|p| !p.text.ends_with(':'))
                    .filter(|_| token.key.chars().all(|c| c.is_ascii_digit()));
                let id = token.key.to_ascii_uppercase();
                let (value, used) = prefix.map_or_else(
                    || (id.clone(), vec![token]),
                    |p| {
                        (
                            format!("{}{id}", p.key.to_ascii_uppercase()),
                            vec![p, token],
                        )
                    },
                );
                return Some(field(value, &used, 1.0));
            }
        }
    }
    // A Romanian VAT id without its label.
    rows.iter().flat_map(|r| &r.tokens).find_map(|t| {
        let rest = t.key.strip_prefix("ro")?;
        (rest.len() >= 2 && rest.len() <= 10 && rest.chars().all(|c| c.is_ascii_digit()))
            .then(|| field(t.key.to_ascii_uppercase(), &[t], UNLABELED))
    })
}

fn find_date(rows: &[Row]) -> Option<Field<Date>> {
    let mut unlabeled = None;
    for row in rows {
        let labeled = row.has_phrase(DATE_LABELS);
        for token in &row.tokens {
            if let Some(date) = Date::parse(&token.text) {
                if labeled {
                    return Some(field(date, &[token], 1.0));
                }
                unlabeled.get_or_insert_with(|| field(date, &[token], 0.9));
            }
        }
    }
    unlabeled
}

fn find_time(rows: &[Row]) -> Option<Field<Time>> {
    rows.iter()
        .flat_map(|r| &r.tokens)
        .find_map(|t| Time::parse(&t.text).map(|time| field(time, &[t], 1.0)))
}

fn currency_of(token: &Token) -> Option<Currency> {
    match token.key.as_str() {
        "ron" | "lei" | "leu" => return Some(Currency::Ron),
        "eur" | "euro" | "euros" => return Some(Currency::Eur),
        "usd" => return Some(Currency::Usd),
        "gbp" => return Some(Currency::Gbp),
        "chf" => return Some(Currency::Chf),
        _ => {}
    }
    let text = token.text.as_str();
    if text.contains('€') {
        Some(Currency::Eur)
    } else if text.contains('£') {
        Some(Currency::Gbp)
    } else if text.contains('$') {
        Some(Currency::Usd)
    } else {
        None
    }
}

/// The most frequent currency; a tie goes to the one on the total row, then
/// to the first one printed. A Romanian fiscal receipt without a currency
/// word is in lei.
fn find_currency(rows: &[Row], total_index: Option<usize>) -> Option<Field<Currency>> {
    let mut found: Vec<(Currency, Vec<&Token>)> = Vec::new();
    for token in rows.iter().flat_map(|r| &r.tokens) {
        if let Some(currency) = currency_of(token) {
            match found.iter_mut().find(|(c, _)| *c == currency) {
                Some((_, tokens)) => tokens.push(token),
                None => found.push((currency, vec![token])),
            }
        }
    }
    let on_total = total_index
        .and_then(|i| rows.get(i))
        .and_then(|r| r.tokens.iter().find_map(currency_of));
    let best = found
        .iter()
        .enumerate()
        .max_by_key(|(order, (currency, tokens))| {
            (
                tokens.len(),
                Some(*currency) == on_total,
                usize::MAX.saturating_sub(*order),
            )
        })
        .map(|(_, entry)| entry);
    if let Some((currency, tokens)) = best {
        let factor = if found.len() > 1 { UNLABELED } else { 1.0 };
        return Some(field(*currency, tokens, factor));
    }
    let fiscal = rows.iter().find(|r| r.has_phrase(&["bon fiscal"]))?;
    let sources: Vec<&Token> = fiscal.tokens.iter().collect();
    Some(field(Currency::Ron, &sources, 0.5))
}

fn find_payment(rows: &[Row], total_index: Option<usize>) -> Option<Field<PaymentMethod>> {
    let start = total_index.unwrap_or(0);
    let search = |from: usize| {
        rows.iter().skip(from).find_map(|row| {
            let method = if row.has_phrase(CASH) {
                PaymentMethod::Cash
            } else if row.has_phrase(CARD) {
                PaymentMethod::Card
            } else {
                return None;
            };
            let label: Vec<&Token> = row
                .tokens
                .iter()
                .filter(|t| CASH.contains(&t.key.as_str()) || CARD.contains(&t.key.as_str()))
                .collect();
            Some(field(method, &label, 1.0))
        })
    };
    search(start).or_else(|| search(0).map(|f| scale(f, UNLABELED)))
}

fn is_text_row(row: &Row) -> bool {
    let keys: Vec<&str> = row.keys().collect();
    let letters: usize = keys
        .iter()
        .map(|k| k.chars().filter(char::is_ascii_alphabetic).count())
        .sum();
    let chars: usize = keys.iter().map(|k| k.len()).sum();
    letters >= 3 && letters.saturating_mul(2) >= chars
}

fn has_date_or_time(row: &Row) -> bool {
    row.tokens
        .iter()
        .any(|t| Date::parse(&t.text).is_some() || Time::parse(&t.text).is_some())
}

fn find_merchant(rows: &[Row]) -> Option<(usize, Field<String>)> {
    rows.iter()
        .enumerate()
        .take(MERCHANT_ROWS)
        .filter(|(_, r)| r.tokens.first().is_some_and(|t| t.page == 0))
        .find(|(_, r)| {
            is_text_row(r)
                && amounts(r).is_empty()
                && !has_date_or_time(r)
                && !r.has_phrase(HEADER)
                && !is_tax_id_row(r)
        })
        .map(|(i, r)| {
            let tokens: Vec<&Token> = r.tokens.iter().collect();
            (i, field(r.text(), &tokens, UNLABELED))
        })
}

/// A quantity read from `2 x 3,50`.
#[derive(Debug, Clone)]
struct Quantity {
    quantity: Field<Decimal>,
    unit_price: Field<Money>,
}

/// What one row of the item list holds.
#[derive(Debug)]
enum ItemRow {
    /// Description and amount, maybe a quantity.
    Item(Field<String>, Option<Quantity>, Field<Money>),
    /// Quantity without a description, maybe with the amount.
    Quantity(Quantity, Option<Field<Money>>),
    /// Description without an amount.
    Description(Field<String>),
    /// Amount without a description.
    Amount(Field<Money>),
}

fn is_times(token: &Token) -> bool {
    matches!(token.text.as_str(), "x" | "X" | "*" | "×")
}

/// Splits `2x3,50`, `2x` and `x3,50` into separate tokens around the `x`.
fn split_times(tokens: &[Token]) -> Vec<Token> {
    let mut out = Vec::with_capacity(tokens.len());
    for token in tokens {
        let parts = token.text.find(['x', 'X', '*', '×']).and_then(|i| {
            let (left, right) = token.text.split_at(i);
            let sep = right.chars().next()?;
            let right = right.get(sep.len_utf8()..)?;
            let numeric =
                |s: &str| s.is_empty() || Decimal::parse(s).is_some() || Money::parse(s).is_some();
            (numeric(left) && numeric(right) && !(left.is_empty() && right.is_empty()))
                .then(|| [left.to_owned(), sep.to_string(), right.to_owned()])
        });
        match parts {
            Some(parts) => {
                for part in parts.into_iter().filter(|p| !p.is_empty()) {
                    out.push(Token {
                        key: key(&part),
                        text: part,
                        ..token.clone()
                    });
                }
            }
            None => out.push(token.clone()),
        }
    }
    out
}

/// Finds `qty [unit] x price` and returns the quantity, its first token index
/// and the index of the unit price token.
fn quantity(tokens: &[Token]) -> Option<(usize, usize, Quantity)> {
    let times = tokens.iter().position(is_times)?;
    let price_index = times.checked_add(1)?;
    let price_token = tokens.get(price_index)?;
    let unit_price = Money::parse(&price_token.text)?;
    let mut qty_index = times.checked_sub(1)?;
    if tokens
        .get(qty_index)
        .is_some_and(|t| UNITS.contains(&t.key.as_str()))
    {
        qty_index = qty_index.checked_sub(1)?;
    }
    let qty_token = tokens.get(qty_index)?;
    let value = Decimal::parse(&qty_token.text)?;
    Some((
        qty_index,
        price_index,
        Quantity {
            quantity: field(value, &[qty_token], 1.0),
            unit_price: field(unit_price, &[price_token], 1.0),
        },
    ))
}

fn description(tokens: &[Token]) -> Option<Field<String>> {
    let words: Vec<&Token> = tokens.iter().filter(|t| !t.key.is_empty()).collect();
    let letters: usize = words
        .iter()
        .map(|t| t.key.chars().filter(char::is_ascii_alphabetic).count())
        .sum();
    if letters < 2 {
        return None;
    }
    let text: Vec<&str> = words.iter().map(|t| t.text.as_str()).collect();
    Some(field(text.join(" "), &words, 1.0))
}

fn item_row(row: &Row) -> Option<ItemRow> {
    let tokens = split_times(&row.tokens);
    let qty = quantity(&tokens);
    let amount = tokens
        .iter()
        .enumerate()
        .rev()
        .find(|(i, t)| qty.as_ref().is_none_or(|q| *i > q.1) && money(t).is_some())
        .and_then(|(i, t)| Some((i, field(money(t)?, &[t], 1.0))));
    let desc_end = match (&qty, &amount) {
        (Some((start, _, _)), _) => *start,
        (None, Some((i, _))) => *i,
        (None, None) => tokens.len(),
    };
    let desc = description(tokens.get(..desc_end)?);
    let qty = qty.map(|(_, _, q)| q);
    let amount = amount.map(|(_, f)| f);
    Some(match (desc, qty, amount) {
        (Some(d), q, Some(a)) => ItemRow::Item(d, q, a),
        (_, Some(q), a) => ItemRow::Quantity(q, a),
        (Some(d), None, None) => ItemRow::Description(d),
        (None, None, Some(a)) => ItemRow::Amount(a),
        (None, None, None) => return None,
    })
}

/// Builds an item; computes a missing amount and checks a printed one.
fn make_item(
    description: Field<String>,
    quantity: Option<Quantity>,
    amount: Option<Field<Money>>,
) -> Option<LineItem> {
    let computed = quantity
        .as_ref()
        .and_then(|q| q.unit_price.value.times(q.quantity.value));
    let amount = match (amount, computed) {
        (Some(a), Some(c)) if a.value.distance(c) > 1 => scale(a, INCONSISTENT),
        (Some(a), _) => a,
        (None, Some(c)) => {
            let q = quantity.as_ref()?;
            let mut sources = q.quantity.sources.clone();
            sources.extend(q.unit_price.sources.iter().copied());
            Field {
                value: c,
                confidence: (q.quantity.confidence.min(q.unit_price.confidence) * COMPUTED)
                    .clamp(0.0, 1.0),
                sources,
            }
        }
        (None, None) => return None,
    };
    Some(LineItem {
        description,
        quantity: quantity.as_ref().map(|q| q.quantity.clone()),
        unit_price: quantity.map(|q| q.unit_price),
        amount,
    })
}

fn is_item_candidate(row: &Row) -> bool {
    !row.has_phrase(HEADER)
        && !row.has_phrase(TAX)
        && !is_tax_id_row(row)
        && !row.has_phrase(TOTAL)
        && !row.has_phrase(SUBTOTAL)
        && !row.has_phrase(CHANGE)
        && !has_date_or_time(row)
}

fn find_items(rows: &[Row], skip: Option<usize>) -> Vec<LineItem> {
    let mut items = Vec::new();
    let mut pending_desc: Option<Field<String>> = None;
    let mut pending_qty: Option<(Quantity, Option<Field<Money>>)> = None;
    for (index, row) in rows.iter().enumerate() {
        if Some(index) == skip || !is_item_candidate(row) {
            pending_desc = None;
            pending_qty = None;
            continue;
        }
        let Some(kind) = item_row(row) else {
            continue;
        };
        match kind {
            ItemRow::Item(d, q, a) => {
                let q = q.or_else(|| pending_qty.take().map(|(q, _)| q));
                items.extend(make_item(d, q, Some(a)));
                pending_desc = None;
                pending_qty = None;
            }
            ItemRow::Quantity(q, a) => match pending_desc.take() {
                Some(d) => items.extend(make_item(d, Some(q), a)),
                None => pending_qty = Some((q, a)),
            },
            ItemRow::Description(d) => match pending_qty.take() {
                Some((q, a)) => items.extend(make_item(d, Some(q), a)),
                None => pending_desc = Some(d),
            },
            ItemRow::Amount(a) => {
                if let Some(d) = pending_desc.take() {
                    items.extend(make_item(d, None, Some(a)));
                }
            }
        }
    }
    items
}

/// Extracts receipt fields from the OCR result of one page.
#[must_use]
pub fn extract_receipt(ocr: &OcrResult) -> ReceiptData {
    extract_receipt_pages(std::slice::from_ref(ocr))
}

/// Extracts receipt fields from a receipt scanned as several pages, in
/// order (a long till roll). Sources carry the page index.
#[must_use]
pub fn extract_receipt_pages(pages: &[OcrResult]) -> ReceiptData {
    let rows = rows(pages);
    let total_index = rows.iter().position(is_total_row);
    let items_end = rows
        .iter()
        .position(|r| is_total_row(r) || r.has_phrase(SUBTOTAL))
        .unwrap_or(rows.len());
    let merchant = find_merchant(&rows);
    let items = find_items(
        rows.get(..items_end).unwrap_or_default(),
        merchant.as_ref().map(|(i, _)| *i),
    );
    ReceiptData {
        merchant: merchant.map(|(_, f)| f),
        tax_id: find_tax_id(&rows),
        date: find_date(&rows),
        time: find_time(&rows),
        currency: find_currency(&rows, total_index),
        subtotal: find_subtotal(&rows),
        total: find_total(&rows),
        taxes: find_taxes(&rows, total_index),
        payment_method: find_payment(&rows, total_index),
        items,
    }
}
