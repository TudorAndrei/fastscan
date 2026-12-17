//! Runs the scenarios in `features/extraction`.
#![expect(
    clippy::needless_pass_by_ref_mut,
    reason = "cucumber passes the World to every step as `&mut`"
)]
#![expect(
    clippy::needless_pass_by_value,
    reason = "cucumber passes captured strings by value"
)]

use anyhow::{Context as _, ensure};
use cucumber::gherkin::Step;
use cucumber::{World as _, given, then, when};
use scanner_engine::ScannerEngine;
use scanner_engine::extract::{Classification, PageSize, ReceiptData};
use scanner_engine::ocr::OcrResult;
use scanner_features::StepResult;
use scanner_testkit::ocr::OcrPage;

#[derive(Debug, Default, cucumber::World)]
struct ExtractionWorld {
    engine: ScannerEngine,
    page: Option<OcrPage>,
    size: Option<PageSize>,
    classification: Option<Classification>,
    receipt: Option<ReceiptData>,
}

impl ExtractionWorld {
    fn ocr(&self) -> anyhow::Result<OcrResult> {
        Ok(self.page.as_ref().context("no page was given")?.build())
    }

    fn classification(&self) -> anyhow::Result<&Classification> {
        self.classification
            .as_ref()
            .context("the document was not classified")
    }

    fn receipt(&self) -> anyhow::Result<&ReceiptData> {
        self.receipt.as_ref().context("the receipt was not read")
    }
}

/// Rows of a data table: the left cell, and the right cell if it is not empty.
fn table_rows(step: &Step) -> anyhow::Result<Vec<(String, Option<String>)>> {
    let table = step.table.as_ref().context("the step has no table")?;
    Ok(table
        .rows
        .iter()
        .map(|row| {
            let left = row.first().cloned().unwrap_or_default();
            let right = row.get(1).filter(|r| !r.is_empty()).cloned();
            (left, right)
        })
        .collect())
}

/// Data table rows after the header row.
fn table_body(step: &Step) -> anyhow::Result<Vec<Vec<String>>> {
    let table = step.table.as_ref().context("the step has no table")?;
    Ok(table.rows.iter().skip(1).cloned().collect())
}

fn optional(cell: Option<&String>) -> Option<String> {
    cell.filter(|c| !c.is_empty()).cloned()
}

#[given("a recognized page with these rows:")]
fn page_with_rows(world: &mut ExtractionWorld, step: &Step) -> StepResult {
    let mut page = OcrPage::new(800.0);
    for (left, right) in table_rows(step)? {
        page = match right {
            Some(right) => page.columns(&left, &right),
            None => page.line(&left),
        };
    }
    world.page = Some(page);
    Ok(())
}

#[given("a recognized page without text")]
fn page_without_text(world: &mut ExtractionWorld) {
    world.page = Some(OcrPage::new(800.0));
}

#[given(expr = "the page is {float} by {float} pixels")]
const fn page_size(world: &mut ExtractionWorld, width: f32, height: f32) {
    world.size = Some(PageSize { width, height });
}

#[given(expr = "every word was recognized with confidence {float}")]
fn word_confidence(world: &mut ExtractionWorld, confidence: f32) -> StepResult {
    let page = world.page.take().context("no page was given")?;
    world.page = Some(page.confidence(confidence));
    Ok(())
}

#[when("the engine classifies the document")]
fn classify(world: &mut ExtractionWorld) -> StepResult {
    let ocr = world.ocr()?;
    world.classification = Some(world.engine.classify(&[ocr], world.size));
    Ok(())
}

#[when("the engine reads the receipt")]
fn read_receipt(world: &mut ExtractionWorld) -> StepResult {
    let ocr = world.ocr()?;
    world.receipt = Some(world.engine.extract_receipt(&[ocr]));
    Ok(())
}

/// The serialized name of a value, as the web app stores it.
fn name<T: serde::Serialize>(value: &T) -> anyhow::Result<String> {
    let json = serde_json::to_value(value)?;
    json.as_str()
        .map(str::to_owned)
        .context("the value is not a string")
}

#[then(expr = "the document type is {string}")]
fn document_type(world: &mut ExtractionWorld, want: String) -> StepResult {
    let got = world.classification()?;
    let got_name = name(&got.document_type)?;
    ensure!(
        got_name == want,
        "the type is {got_name}, signals: {:?}",
        got.signals
    );
    Ok(())
}

#[then(expr = "the signals include {string}")]
fn signals_include(world: &mut ExtractionWorld, cue: String) -> StepResult {
    let got = world.classification()?;
    ensure!(
        got.signals.iter().any(|s| s.cue == cue),
        "no signal {cue:?} in {:?}",
        got.signals
    );
    Ok(())
}

#[then(expr = "the classification confidence is {float}")]
fn classification_confidence(world: &mut ExtractionWorld, want: f32) -> StepResult {
    let got = world.classification()?.confidence;
    ensure!((got - want).abs() < 1e-6, "the confidence is {got}");
    Ok(())
}

fn check(field: &str, got: Option<String>, want: &str) -> StepResult {
    ensure!(
        got.as_deref() == Some(want),
        "the {field} is {got:?}, not {want:?}"
    );
    Ok(())
}

#[then(expr = "the merchant is {string}")]
fn merchant(world: &mut ExtractionWorld, want: String) -> StepResult {
    let got = world.receipt()?.merchant.as_ref().map(|f| f.value.clone());
    check("merchant", got, &want)
}

#[then(expr = "the tax id is {string}")]
fn tax_id(world: &mut ExtractionWorld, want: String) -> StepResult {
    let got = world.receipt()?.tax_id.as_ref().map(|f| f.value.clone());
    check("tax id", got, &want)
}

#[then(expr = "the date is {string}")]
fn date(world: &mut ExtractionWorld, want: String) -> StepResult {
    let got = world.receipt()?.date.as_ref().map(|f| f.value.to_string());
    check("date", got, &want)
}

#[then(expr = "the time is {string}")]
fn time(world: &mut ExtractionWorld, want: String) -> StepResult {
    let got = world.receipt()?.time.as_ref().map(|f| f.value.to_string());
    check("time", got, &want)
}

#[then(expr = "the currency is {string}")]
fn currency(world: &mut ExtractionWorld, want: String) -> StepResult {
    let got = world
        .receipt()?
        .currency
        .as_ref()
        .map(|f| name(&f.value))
        .transpose()?;
    check("currency", got, &want)
}

#[then(expr = "the subtotal is {string}")]
fn subtotal(world: &mut ExtractionWorld, want: String) -> StepResult {
    let got = world
        .receipt()?
        .subtotal
        .as_ref()
        .map(|f| f.value.to_string());
    check("subtotal", got, &want)
}

#[then(expr = "the total is {string}")]
fn total(world: &mut ExtractionWorld, want: String) -> StepResult {
    let got = world.receipt()?.total.as_ref().map(|f| f.value.to_string());
    check("total", got, &want)
}

#[then(expr = "the payment method is {string}")]
fn payment(world: &mut ExtractionWorld, want: String) -> StepResult {
    let got = world
        .receipt()?
        .payment_method
        .as_ref()
        .map(|f| name(&f.value))
        .transpose()?;
    check("payment method", got, &want)
}

#[then("the tax lines are:")]
fn tax_lines(world: &mut ExtractionWorld, step: &Step) -> StepResult {
    let got: Vec<Vec<Option<String>>> = world
        .receipt()?
        .taxes
        .iter()
        .map(|t| {
            vec![
                t.label.clone(),
                t.rate.as_ref().map(|r| r.value.to_string()),
                Some(t.amount.value.to_string()),
            ]
        })
        .collect();
    let want: Vec<Vec<Option<String>>> = table_body(step)?
        .iter()
        .map(|row| (0..3).map(|i| optional(row.get(i))).collect())
        .collect();
    ensure!(got == want, "the tax lines are {got:?}");
    Ok(())
}

#[then("the items are:")]
fn items(world: &mut ExtractionWorld, step: &Step) -> StepResult {
    let got: Vec<Vec<Option<String>>> = world
        .receipt()?
        .items
        .iter()
        .map(|i| {
            vec![
                Some(i.description.value.clone()),
                i.quantity.as_ref().map(|q| q.value.to_string()),
                i.unit_price.as_ref().map(|p| p.value.to_string()),
                Some(i.amount.value.to_string()),
            ]
        })
        .collect();
    let want: Vec<Vec<Option<String>>> = table_body(step)?
        .iter()
        .map(|row| (0..4).map(|i| optional(row.get(i))).collect())
        .collect();
    ensure!(got == want, "the items are {got:?}");
    Ok(())
}

#[then(expr = "the confidence of the first item amount is below {float}")]
fn first_item_confidence(world: &mut ExtractionWorld, limit: f32) -> StepResult {
    let item = world.receipt()?.items.first().context("no item was read")?;
    ensure!(
        item.amount.confidence < limit,
        "the confidence is {}",
        item.amount.confidence
    );
    Ok(())
}

#[then("the total and every item amount have a source box on the page")]
fn sources(world: &mut ExtractionWorld) -> StepResult {
    let receipt = world.receipt()?;
    let page = world.page.as_ref().context("no page was given")?;
    let total = receipt.total.as_ref().context("no total was read")?;
    let fields = std::iter::once(total).chain(receipt.items.iter().map(|i| &i.amount));
    for field in fields {
        ensure!(!field.sources.is_empty(), "{} has no source", field.value);
        for source in &field.sources {
            let b = source.bounds;
            ensure!(
                b.x >= 0.0
                    && b.y >= 0.0
                    && b.x + b.width <= page.width()
                    && b.y + b.height <= page.height(),
                "the box {b:?} is outside the page"
            );
        }
    }
    Ok(())
}

fn main() {
    if scanner_features::is_nextest_listing(std::env::args()) {
        return;
    }
    futures::executor::block_on(
        ExtractionWorld::cucumber()
            .fail_on_skipped()
            .run_and_exit(concat!(env!("CARGO_MANIFEST_DIR"), "/features/extraction")),
    );
}
