//! Receipt extraction on synthetic receipts in the six supported languages.

use scanner_extract::{Currency, PaymentMethod, ReceiptData, extract_receipt};
use scanner_testkit::ocr::OcrPage;

/// What a receipt must give; `None` means "not checked".
#[derive(Debug, Default)]
struct Expected {
    merchant: Option<&'static str>,
    tax_id: Option<&'static str>,
    date: Option<&'static str>,
    time: Option<&'static str>,
    currency: Option<Currency>,
    subtotal: Option<&'static str>,
    total: &'static str,
    /// (label, rate, amount)
    taxes: &'static [(Option<&'static str>, Option<&'static str>, &'static str)],
    payment: Option<PaymentMethod>,
    /// (description, quantity, unit price, amount)
    items: &'static [(
        &'static str,
        Option<&'static str>,
        Option<&'static str>,
        &'static str,
    )],
}

fn romanian() -> OcrPage {
    OcrPage::new(576.0)
        .line("MEGA IMAGE SRL")
        .line("STR. AVIATORILOR 10, BUCURESTI")
        .line("CIF: RO 6719278")
        .line("BON FISCAL")
        .line("2,000 BUC x 4,50")
        .columns("PAINE ALBA", "9,00 A")
        .columns("LAPTE 1.5%", "6,49 B")
        .columns("SUBTOTAL", "15,49")
        .columns("TOTAL LEI", "15,49")
        .columns("TOTAL TVA", "1,98")
        .columns("TVA A 19,00%", "1,44")
        .columns("TVA B 9,00%", "0,54")
        .columns("CARD", "15,49")
        .line("DATA: 18.12.2026 ORA: 14:05")
}

fn german() -> OcrPage {
    OcrPage::new(576.0)
        .line("REWE Markt GmbH")
        .line("Hauptstr. 5, 10115 Berlin")
        .line("USt-IdNr.: DE123456789")
        .columns("Brot 2 x 1,50", "3,00 A")
        .columns("Milch", "1,19 B")
        .columns("SUMME EUR", "4,19")
        .columns("Geg. Bar EUR", "5,00")
        .columns("Rückgeld EUR", "0,81")
        .line("MwSt Netto Steuer Brutto")
        .line("A 19% 2,52 0,48 3,00")
        .line("B 7% 1,11 0,08 1,19")
        .line("18.12.2026 14:05")
}

fn french() -> OcrPage {
    OcrPage::new(576.0)
        .line("CARREFOUR MARKET")
        .line("TICKET DE CAISSE")
        .line("TVA intracom FR12345678901")
        .columns("BAGUETTE", "1,20")
        .columns("FROMAGE 0,345 kg x 18,90", "6,52")
        .columns("SOUS-TOTAL", "7,72")
        .columns("TOTAL TTC €", "7,72")
        .columns("CB", "7,72")
        .columns("TVA 5,5%", "0,40")
        .line("18/12/2026 14:05:33")
}

fn spanish() -> OcrPage {
    OcrPage::new(576.0)
        .line("MERCADONA S.A.")
        .line("NIF A-46103834")
        .line("FACTURA SIMPLIFICADA")
        .columns("LECHE ENTERA 2 x 0,85", "1,70")
        .columns("PAN", "1,10")
        .columns("TOTAL (€)", "2,80")
        .columns("EFECTIVO", "5,00")
        .columns("CAMBIO", "2,20")
        .line("IVA 10% BASE 2,55 CUOTA 0,25")
        .line("FECHA: 18/12/2026 HORA: 10:30")
}

fn italian() -> OcrPage {
    OcrPage::new(576.0)
        .line("ESSELUNGA S.P.A.")
        .line("P.IVA 04916380159")
        .line("DOCUMENTO COMMERCIALE")
        .columns("ACQUA NATURALE", "0,39")
        .columns("PASTA 3 x 0,89", "2,67")
        .columns("TOTALE COMPLESSIVO", "3,06")
        .columns("PAGAMENTO CONTANTE", "3,06")
        .columns("DI CUI IVA", "0,33")
        .line("18-12-2026 18:45")
}

fn english() -> OcrPage {
    OcrPage::new(576.0)
        .line("TESCO STORES LTD")
        .line("VAT No: GB220430231")
        .columns("MILK", "1.15")
        .columns("BANANAS 0.950 kg x 0.75", "0.71")
        .columns("SUBTOTAL", "1.86")
        .columns("TOTAL £", "1.86")
        .columns("VISA DEBIT", "1.86")
        .columns("CHANGE DUE", "0.00")
        .line("18/12/2026 09:12")
}

#[expect(clippy::too_many_lines, reason = "one table row per language")]
fn cases() -> Vec<(&'static str, OcrPage, Expected)> {
    vec![
        (
            "ro",
            romanian(),
            Expected {
                merchant: Some("MEGA IMAGE SRL"),
                tax_id: Some("RO6719278"),
                date: Some("2026-12-18"),
                time: Some("14:05"),
                currency: Some(Currency::Ron),
                subtotal: Some("15.49"),
                total: "15.49",
                taxes: &[
                    (Some("A"), Some("19"), "1.44"),
                    (Some("B"), Some("9"), "0.54"),
                ],
                payment: Some(PaymentMethod::Card),
                items: &[
                    ("PAINE ALBA", Some("2"), Some("4.50"), "9.00"),
                    ("LAPTE 1.5%", None, None, "6.49"),
                ],
            },
        ),
        (
            "de",
            german(),
            Expected {
                merchant: Some("REWE Markt GmbH"),
                tax_id: Some("DE123456789"),
                date: Some("2026-12-18"),
                time: Some("14:05"),
                currency: Some(Currency::Eur),
                total: "4.19",
                taxes: &[
                    (Some("A"), Some("19"), "0.48"),
                    (Some("B"), Some("7"), "0.08"),
                ],
                payment: Some(PaymentMethod::Cash),
                items: &[
                    ("Brot", Some("2"), Some("1.50"), "3.00"),
                    ("Milch", None, None, "1.19"),
                ],
                ..Expected::default()
            },
        ),
        (
            "fr",
            french(),
            Expected {
                merchant: Some("CARREFOUR MARKET"),
                tax_id: Some("FR12345678901"),
                date: Some("2026-12-18"),
                time: Some("14:05:33"),
                currency: Some(Currency::Eur),
                subtotal: Some("7.72"),
                total: "7.72",
                taxes: &[(None, Some("5.5"), "0.40")],
                payment: Some(PaymentMethod::Card),
                items: &[
                    ("BAGUETTE", None, None, "1.20"),
                    ("FROMAGE", Some("0.345"), Some("18.90"), "6.52"),
                ],
            },
        ),
        (
            "es",
            spanish(),
            Expected {
                merchant: Some("MERCADONA S.A."),
                tax_id: Some("A46103834"),
                date: Some("2026-12-18"),
                time: Some("10:30"),
                currency: Some(Currency::Eur),
                total: "2.80",
                taxes: &[(None, Some("10"), "0.25")],
                payment: Some(PaymentMethod::Cash),
                items: &[
                    ("LECHE ENTERA", Some("2"), Some("0.85"), "1.70"),
                    ("PAN", None, None, "1.10"),
                ],
                ..Expected::default()
            },
        ),
        (
            "it",
            italian(),
            Expected {
                merchant: Some("ESSELUNGA S.P.A."),
                tax_id: Some("04916380159"),
                date: Some("2026-12-18"),
                time: Some("18:45"),
                total: "3.06",
                taxes: &[(None, None, "0.33")],
                payment: Some(PaymentMethod::Cash),
                items: &[
                    ("ACQUA NATURALE", None, None, "0.39"),
                    ("PASTA", Some("3"), Some("0.89"), "2.67"),
                ],
                ..Expected::default()
            },
        ),
        (
            "en",
            english(),
            Expected {
                merchant: Some("TESCO STORES LTD"),
                tax_id: Some("GB220430231"),
                date: Some("2026-12-18"),
                time: Some("09:12"),
                currency: Some(Currency::Gbp),
                subtotal: Some("1.86"),
                total: "1.86",
                payment: Some(PaymentMethod::Card),
                items: &[
                    ("MILK", None, None, "1.15"),
                    ("BANANAS", Some("0.95"), Some("0.75"), "0.71"),
                ],
                ..Expected::default()
            },
        ),
    ]
}

fn check(lang: &str, data: &ReceiptData, want: &Expected) {
    if let Some(merchant) = want.merchant {
        assert_eq!(
            data.merchant.as_ref().map(|f| f.value.as_str()),
            Some(merchant),
            "{lang} merchant"
        );
    }
    if let Some(tax_id) = want.tax_id {
        assert_eq!(
            data.tax_id.as_ref().map(|f| f.value.as_str()),
            Some(tax_id),
            "{lang} tax id"
        );
    }
    if let Some(date) = want.date {
        assert_eq!(
            data.date.as_ref().map(|f| f.value.to_string()).as_deref(),
            Some(date),
            "{lang} date"
        );
    }
    if let Some(time) = want.time {
        assert_eq!(
            data.time.as_ref().map(|f| f.value.to_string()).as_deref(),
            Some(time),
            "{lang} time"
        );
    }
    if let Some(currency) = want.currency {
        assert_eq!(
            data.currency.as_ref().map(|f| f.value),
            Some(currency),
            "{lang} currency"
        );
    }
    if let Some(subtotal) = want.subtotal {
        assert_eq!(
            data.subtotal
                .as_ref()
                .map(|f| f.value.to_string())
                .as_deref(),
            Some(subtotal),
            "{lang} subtotal"
        );
    }
    assert_eq!(
        data.total.as_ref().map(|f| f.value.to_string()).as_deref(),
        Some(want.total),
        "{lang} total"
    );
    let taxes: Vec<(Option<String>, Option<String>, String)> = data
        .taxes
        .iter()
        .map(|t| {
            (
                t.label.clone(),
                t.rate.as_ref().map(|r| r.value.to_string()),
                t.amount.value.to_string(),
            )
        })
        .collect();
    let want_taxes: Vec<(Option<String>, Option<String>, String)> = want
        .taxes
        .iter()
        .map(|(l, r, a)| (l.map(str::to_owned), r.map(str::to_owned), (*a).to_owned()))
        .collect();
    assert_eq!(taxes, want_taxes, "{lang} taxes");
    if let Some(payment) = want.payment {
        assert_eq!(
            data.payment_method.as_ref().map(|f| f.value),
            Some(payment),
            "{lang} payment"
        );
    }
    let items: Vec<(String, Option<String>, Option<String>, String)> = data
        .items
        .iter()
        .map(|i| {
            (
                i.description.value.clone(),
                i.quantity.as_ref().map(|q| q.value.to_string()),
                i.unit_price.as_ref().map(|p| p.value.to_string()),
                i.amount.value.to_string(),
            )
        })
        .collect();
    let want_items: Vec<(String, Option<String>, Option<String>, String)> = want
        .items
        .iter()
        .map(|(d, q, p, a)| {
            (
                (*d).to_owned(),
                q.map(str::to_owned),
                p.map(str::to_owned),
                (*a).to_owned(),
            )
        })
        .collect();
    assert_eq!(items, want_items, "{lang} items");
}

#[test]
fn reads_receipts_in_every_supported_language() {
    for (lang, page, want) in cases() {
        let data = extract_receipt(&page.build());
        check(lang, &data, &want);
    }
}

#[test]
fn every_value_has_a_source_box_and_a_confidence() {
    for (lang, page, _) in cases() {
        let data = extract_receipt(&page.build());
        let total = data.total.as_ref().expect("total");
        assert!(!total.sources.is_empty(), "{lang}");
        assert!((0.0..=1.0).contains(&total.confidence), "{lang}");
        for item in &data.items {
            assert!(!item.amount.sources.is_empty(), "{lang}");
            assert!(!item.description.sources.is_empty(), "{lang}");
        }
    }
}

#[test]
fn computes_a_missing_item_amount_with_lower_confidence() {
    let page = OcrPage::new(576.0)
        .line("SHOP")
        .line("CAFEA")
        .line("3 x 2,00")
        .columns("TOTAL", "6,00")
        .build();
    let data = extract_receipt(&page);
    let item = data.items.first().expect("item");
    assert_eq!(item.amount.value.to_string(), "6.00");
    assert!(item.amount.confidence < 0.9);
}

#[test]
fn a_page_without_receipt_text_gives_empty_data() {
    let page = OcrPage::new(800.0)
        .line("Dear Ana,")
        .line("see you on Monday.")
        .build();
    let data = extract_receipt(&page);
    assert_eq!(data.total, None);
    assert_eq!(data.items.len(), 0);
    assert_eq!(data.taxes.len(), 0);
}

#[cfg(feature = "serde")]
#[test]
fn serializes_amounts_as_exact_decimal_strings() {
    let data = extract_receipt(&romanian().build());
    let json = serde_json::to_value(&data).expect("json");
    assert_eq!(json["total"]["value"], "15.49");
    assert_eq!(json["currency"]["value"], "RON");
    assert_eq!(json["date"]["value"], "2026-12-18");
    assert_eq!(json["paymentMethod"]["value"], "card");
    assert_eq!(json["items"][0]["unitPrice"]["value"], "4.50");
    let back: ReceiptData = serde_json::from_value(json).expect("round trip");
    assert_eq!(back, data);
}
