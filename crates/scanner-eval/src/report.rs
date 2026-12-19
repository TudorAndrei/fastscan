//! Summary of the measures per dataset, as JSON and as a Markdown table.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use scanner_core::num::usize_to_f64;
use serde::Serialize;

use crate::run::{ClipResult, SampleResult};

/// A page counts as detected correctly at this document-frame IoU or more.
pub const GOOD_IOU: f64 = 0.9;

/// Summary of one dataset. A field is `None` when no sample had the measure.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Dataset name.
    pub dataset: String,
    /// Samples.
    pub samples: usize,
    /// Samples whose steps failed.
    pub errors: usize,
    /// Fraction of samples where detection found a page.
    pub detection_rate: f64,
    /// Mean IoU in photo pixels.
    pub iou: Option<f64>,
    /// Mean document-frame IoU (SmartDoc measure).
    pub document_iou: Option<f64>,
    /// Fraction of samples with a document-frame IoU of at least [`GOOD_IOU`].
    pub good_detections: Option<f64>,
    /// Median normalized corner error.
    pub corner_error_median: Option<f64>,
    /// Mean SSIM against the reference, found corners.
    pub ssim: Option<f64>,
    /// Mean SSIM with curved page correction in auto mode.
    pub ssim_dewarp: Option<f64>,
    /// Fraction of pages where auto mode applied the curved page correction.
    pub dewarp_rate: Option<f64>,
    /// Mean SSIM against the reference, true corners.
    pub ssim_true_corners: Option<f64>,
    /// Mean CER, OCR on the scanned page.
    pub cer: Option<f64>,
    /// Mean WER, OCR on the scanned page.
    pub wer: Option<f64>,
    /// Mean CER, OCR on the photo.
    pub cer_photo: Option<f64>,
    /// Mean WER, OCR on the photo.
    pub wer_photo: Option<f64>,
    /// Median latency in milliseconds.
    pub latency_p50_ms: Option<f64>,
    /// 95th percentile latency in milliseconds.
    pub latency_p95_ms: Option<f64>,
    /// Largest peak heap in bytes.
    pub peak_bytes_max: Option<u64>,
}

/// Summary of the clips.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSummary {
    /// Clips played.
    pub clips: usize,
    /// Frames analysed.
    pub frames: usize,
    /// Automatic captures.
    pub captures: usize,
    /// Captures with a wrong page region.
    pub false_captures: usize,
    /// `false_captures / captures`; `None` without captures.
    pub false_capture_rate: Option<f64>,
}

/// The whole evaluation.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// One summary per dataset, sorted by name.
    pub summaries: Vec<Summary>,
    /// Automatic capture over the clips, if any.
    pub capture: Option<CaptureSummary>,
    /// The single results.
    pub samples: Vec<SampleResult>,
    /// The single clip results.
    pub clips: Vec<ClipResult>,
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / usize_to_f64(values.len()))
}

/// Nearest-rank percentile, `p` in `0.0..=1.0`.
fn percentile(values: &[f64], p: f64) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = (p * usize_to_f64(sorted.len())).ceil();
    let index = sorted
        .iter()
        .enumerate()
        .find(|(i, _)| usize_to_f64(i.saturating_add(1)) >= rank)
        .map(|(i, _)| i)?;
    sorted.get(index).copied()
}

fn fraction(count: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        usize_to_f64(count) / usize_to_f64(total)
    }
}

fn summarize(dataset: &str, results: &[&SampleResult]) -> Summary {
    let pick = |f: fn(&SampleResult) -> Option<f64>| -> Vec<f64> {
        results.iter().filter_map(|r| f(r)).collect()
    };
    let document = pick(|r| r.document_iou);
    let dewarp: Vec<bool> = results.iter().filter_map(|r| r.dewarp_applied).collect();
    let latency = pick(|r| r.latency_ms);
    Summary {
        dataset: dataset.to_owned(),
        samples: results.len(),
        errors: results.iter().filter(|r| r.error.is_some()).count(),
        detection_rate: fraction(results.iter().filter(|r| r.detected).count(), results.len()),
        iou: mean(&pick(|r| r.iou)),
        document_iou: mean(&document),
        good_detections: (!document.is_empty()).then(|| {
            fraction(
                document.iter().filter(|&&v| v >= GOOD_IOU).count(),
                document.len(),
            )
        }),
        corner_error_median: percentile(&pick(|r| r.corner_error), 0.5),
        ssim: mean(&pick(|r| r.ssim)),
        ssim_dewarp: mean(&pick(|r| r.ssim_dewarp)),
        dewarp_rate: (!dewarp.is_empty())
            .then(|| fraction(dewarp.iter().filter(|&&a| a).count(), dewarp.len())),
        ssim_true_corners: mean(&pick(|r| r.ssim_true_corners)),
        cer: mean(&pick(|r| r.cer)),
        wer: mean(&pick(|r| r.wer)),
        cer_photo: mean(&pick(|r| r.cer_photo)),
        wer_photo: mean(&pick(|r| r.wer_photo)),
        latency_p50_ms: percentile(&latency, 0.5),
        latency_p95_ms: percentile(&latency, 0.95),
        peak_bytes_max: results.iter().filter_map(|r| r.peak_bytes).max(),
    }
}

impl Report {
    /// Builds the summaries from single results.
    #[must_use]
    pub fn new(samples: Vec<SampleResult>, clips: Vec<ClipResult>) -> Self {
        let mut by_dataset: BTreeMap<&str, Vec<&SampleResult>> = BTreeMap::new();
        for result in &samples {
            by_dataset.entry(&result.dataset).or_default().push(result);
        }
        let summaries = by_dataset
            .iter()
            .map(|(dataset, results)| summarize(dataset, results))
            .collect();
        let capture = (!clips.is_empty()).then(|| {
            let captures = clips.iter().map(|c| c.captures).sum::<usize>();
            let false_captures = clips.iter().map(|c| c.false_captures).sum::<usize>();
            CaptureSummary {
                clips: clips.len(),
                frames: clips.iter().map(|c| c.frames).sum(),
                captures,
                false_captures,
                false_capture_rate: (captures > 0).then(|| fraction(false_captures, captures)),
            }
        });
        Self {
            summaries,
            capture,
            samples,
            clips,
        }
    }

    /// The summary of `dataset`.
    #[must_use]
    pub fn summary(&self, dataset: &str) -> Option<&Summary> {
        self.summaries.iter().find(|s| s.dataset == dataset)
    }

    /// The summaries and the single results as Markdown tables.
    #[must_use]
    pub fn markdown(&self) -> String {
        let mut out = String::new();
        let n = |v: Option<f64>| v.map_or_else(|| "—".to_owned(), |v| format!("{v:.3}"));
        let ms = |v: Option<f64>| v.map_or_else(|| "—".to_owned(), |v| format!("{v:.0}"));
        let mib = |v: Option<u64>| {
            v.map_or_else(
                || "—".to_owned(),
                |v| {
                    format!(
                        "{:.0}",
                        usize_to_f64(usize::try_from(v).unwrap_or(usize::MAX)) / 1_048_576.0
                    )
                },
            )
        };
        out.push_str(
            "# Evaluation results\n\nWritten by `fastscan-eval run`; specification section 16.3\n\
             defines the measures. Latency and peak heap cover `detect_photo` and `scan`\n\
             (auto enhancement), native release build.\n\n",
        );
        out.push_str("| Dataset | Samples | Errors | Detected | IoU | Doc IoU | Doc IoU ≥ 0.9 | Corner error (median) | SSIM | SSIM, dewarp auto | Dewarp applied | SSIM, true corners | CER page | WER page | CER photo | WER photo | Latency P50 ms | Latency P95 ms | Peak heap MiB |\n");
        out.push_str("| --- | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: |\n");
        for s in &self.summaries {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {:.3} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                s.dataset,
                s.samples,
                s.errors,
                s.detection_rate,
                n(s.iou),
                n(s.document_iou),
                n(s.good_detections),
                n(s.corner_error_median),
                n(s.ssim),
                n(s.ssim_dewarp),
                n(s.dewarp_rate),
                n(s.ssim_true_corners),
                n(s.cer),
                n(s.wer),
                n(s.cer_photo),
                n(s.wer_photo),
                ms(s.latency_p50_ms),
                ms(s.latency_p95_ms),
                mib(s.peak_bytes_max),
            );
        }
        if let Some(c) = &self.capture {
            let _ = writeln!(
                out,
                "\nAutomatic capture: {} clips, {} frames, {} captures, {} false (rate {}).",
                c.clips,
                c.frames,
                c.captures,
                c.false_captures,
                n(c.false_capture_rate)
            );
        }
        out.push_str("\n| Sample | Detected | Doc IoU | Corner error | SSIM | SSIM, dewarp auto | SSIM, true corners | CER page | CER photo | Latency ms | Error |\n");
        out.push_str("| --- | --- | --: | --: | --: | --: | --: | --: | --: | --: | --- |\n");
        for r in &self.samples {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                r.id,
                if r.detected { "yes" } else { "no" },
                n(r.document_iou),
                n(r.corner_error),
                n(r.ssim),
                n(r.ssim_dewarp),
                n(r.ssim_true_corners),
                n(r.cer),
                n(r.cer_photo),
                ms(r.latency_ms),
                r.error.as_deref().unwrap_or(""),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_use_the_nearest_rank() {
        let values = [5.0, 1.0, 4.0, 2.0, 3.0];
        assert_eq!(percentile(&values, 0.5), Some(3.0));
        assert_eq!(percentile(&values, 0.95), Some(5.0));
        assert_eq!(percentile(&[], 0.5), None);
    }

    #[test]
    fn summaries_group_by_dataset() {
        let result = |dataset: &str, iou: f64| SampleResult {
            dataset: dataset.to_owned(),
            detected: true,
            document_iou: Some(iou),
            ..SampleResult::default()
        };
        let report = Report::new(
            vec![result("a", 0.95), result("a", 0.5), result("b", 1.0)],
            Vec::new(),
        );
        let a = report.summary("a").unwrap();
        assert_eq!(a.samples, 2);
        assert_eq!(a.good_detections, Some(0.5));
        assert!((a.document_iou.unwrap() - 0.725).abs() < 1e-12);
        assert_eq!(report.summary("b").unwrap().samples, 1);
    }
}
