//! Property tests: generated receipts in every locale format, and arbitrary text.
#![expect(
    clippy::arithmetic_side_effects,
    reason = "generated amounts are small"
)]

use proptest::prelude::*;
use scanner_extract::{Money, PageSize, classify, extract_receipt};
use scanner_testkit::ocr::OcrPage;

/// Number format of a locale: decimal separator and thousands separator.
const FORMATS: [(char, Option<char>); 5] = [
    (',', Some('.')),
    ('.', Some(',')),
    ('.', Some('\'')),
    (',', None),
    ('.', None),
];

/// Total labels of the six languages, with the currency word they print.
const TOTALS: [&str; 6] = [
    "TOTAL LEI",
    "SUMME EUR",
    "TOTAL TTC",
    "TOTAL",
    "TOTALE",
    "TOTAL GBP",
];

const PRODUCTS: [&str; 10] = [
    "PAINE", "LAPTE", "BROT", "MILCH", "BAGUETTE", "LECHE", "PASTA", "COFFEE", "SUGAR", "APPLES",
];

fn printed(minor: i64, (decimal, group): (char, Option<char>)) -> String {
    let int = (minor / 100).to_string();
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if let Some(g) = group
            && i > 0
            && (int.len() - i).is_multiple_of(3)
        {
            out.push(g);
        }
        out.push(c);
    }
    format!("{out}{decimal}{:02}", minor % 100)
}

proptest! {
    #[test]
    fn reads_items_and_total_of_generated_receipts(
        items in prop::collection::vec((0..PRODUCTS.len(), 1_i64..500_000), 1..12),
        format in 0..FORMATS.len(),
        label in 0..TOTALS.len(),
    ) {
        let format = FORMATS[format];
        let mut page = OcrPage::new(576.0).line("SHOP NAME");
        let mut total = 0;
        for &(product, minor) in &items {
            page = page.columns(PRODUCTS[product], &printed(minor, format));
            total += minor;
        }
        page = page.columns(TOTALS[label], &printed(total, format));
        let data = extract_receipt(&page.build());
        prop_assert_eq!(data.total.map(|t| t.value), Some(Money::from_minor(total)));
        let amounts: Vec<Money> = data.items.iter().map(|i| i.amount.value).collect();
        let want: Vec<Money> = items.iter().map(|&(_, m)| Money::from_minor(m)).collect();
        prop_assert_eq!(amounts, want);
    }

    #[test]
    fn arbitrary_text_never_panics_and_confidences_stay_in_range(
        rows in prop::collection::vec(("\\PC{0,30}", prop::option::of("\\PC{0,12}")), 0..20),
        confidence in 0.0_f32..=1.0,
        width in 1.0_f32..3000.0,
        height in 1.0_f32..3000.0,
    ) {
        let mut page = OcrPage::new(800.0).confidence(confidence);
        for (left, right) in &rows {
            page = match right {
                Some(right) => page.columns(left, right),
                None => page.line(left),
            };
        }
        let ocr = page.build();
        let class = classify(std::slice::from_ref(&ocr), Some(PageSize { width, height }));
        prop_assert!((0.0..=1.0).contains(&class.confidence));
        let data = extract_receipt(&ocr);
        let mut confidences = Vec::new();
        confidences.extend(data.total.iter().map(|f| f.confidence));
        confidences.extend(data.merchant.iter().map(|f| f.confidence));
        confidences.extend(data.items.iter().map(|i| i.amount.confidence));
        confidences.extend(data.taxes.iter().map(|t| t.amount.confidence));
        prop_assert!(confidences.iter().all(|c| (0.0..=1.0).contains(c)));
    }
}
