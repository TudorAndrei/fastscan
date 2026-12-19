//! Test an optional page mask as a guide for low-confidence still-photo detection.
//! Usage: cargo run --release -p scanner-eval --example scene -- MODEL FIXTURES
use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use clap::Parser;
use image::{
    RgbImage,
    imageops::{FilterType, resize},
};
use rten::Model;
use rten_tensor::{NdTensor, prelude::*};
use scanner_core::{ImageView, PixelFormat, Quadrilateral, num::u32_to_f32};
use scanner_engine::{ScannerEngine, vision::refine_corners};
use scanner_eval::{
    fixture::FixtureSet,
    region::{document_iou, iou},
};

const SIDE: u32 = 96;
const LIMIT: f32 = 0.85;

#[derive(Parser)]
struct Args {
    /// Local `FastScan` scene model in ONNX format.
    model: PathBuf,
    /// SmartDoc fixture manifest. Only the held-out pages are scored.
    fixtures: PathBuf,
}

fn predict(model: &Model, photo: &ImageView<'_>) -> Result<Vec<u8>> {
    let rgb = RgbImage::from_raw(photo.width(), photo.height(), photo.to_rgb().into_data())
        .context("invalid RGB photo")?;
    let image = resize(&rgb, SIDE, SIDE, FilterType::Triangle);
    let data: Vec<f32> = (0..3)
        .flat_map(|channel| image.as_raw().iter().skip(channel).step_by(3))
        .map(|&v| f32::from(v) / 255.0)
        .collect();
    let input = NdTensor::from_data([1, 3, 96, 96], data);
    let [output] = model.run_n(
        vec![(model.node_id("image")?, input.view().into())],
        [model.node_id("regions")?],
        None,
    )?;
    let logits: NdTensor<f32, 4> = output.try_into()?;
    ensure!(
        logits.shape() == [1, 3, 96, 96],
        "unexpected region map size"
    );
    let values = logits.into_data();
    ensure!(values.iter().all(|v| v.is_finite()), "invalid model output");
    let (background, leaves) = values.split_at(96 * 96);
    let (left, right) = leaves.split_at(96 * 96);
    Ok(background
        .iter()
        .zip(left)
        .zip(right)
        .map(|((&bg, &l), &r)| if l.max(r) > bg { 255 } else { 0 })
        .collect())
}

/// Prefer a measured photo boundary when its region agrees with the mask.
fn guided(
    engine: &ScannerEngine,
    model: &Model,
    photo: &ImageView<'_>,
    candidates: &[scanner_core::DocumentCandidate],
) -> Result<Option<Quadrilateral>> {
    let base = candidates.first().map(|c| c.corners);
    if candidates.first().is_some_and(|c| c.confidence >= LIMIT) {
        return Ok(base);
    }
    let mask = predict(model, photo)?;
    let view = ImageView::try_new(SIDE, SIDE, PixelFormat::Gray8, &mask)?;
    let regions = engine.detect(&view)?;
    let Some(region) = regions.first() else {
        return Ok(base);
    };
    let width = u32_to_f32(photo.width());
    let height = u32_to_f32(photo.height());
    let guide = region
        .corners
        .scaled(width / u32_to_f32(SIDE), height / u32_to_f32(SIDE));
    let closest = candidates
        .iter()
        .map(|c| (iou(&c.corners, &guide), c.corners))
        .max_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((score, quad)) = closest
        && score >= 0.5
    {
        return Ok(Some(quad));
    }
    let refined = refine_corners(photo, &guide, width.max(height) / 32.0);
    Ok(if refined.is_within(width, height) && refined.is_convex() {
        Some(refined)
    } else {
        base
    })
}

fn main() -> Result<()> {
    let args = Args::parse();
    let set = FixtureSet::load(&args.fixtures)?;
    let model = Model::load_file(args.model)?;
    let engine = ScannerEngine::default();
    println!("sample,classical,guided");
    for sample in &set.samples {
        if sample.dataset != "smartdoc15-ch1"
            || !sample
                .id
                .split('-')
                .nth(2)
                .is_some_and(|page| page.ends_with("001"))
        {
            continue;
        }
        let photo = engine.decode(&std::fs::read(set.path(&sample.photo))?)?;
        let candidates = engine.detect_photo(&photo.view())?;
        let result = guided(&engine, &model, &photo.view(), &candidates)?;
        let truth = sample.truth().context("missing reference corners")?;
        let (w, h) = sample.page_size();
        let score = |q: Option<Quadrilateral>| {
            q.and_then(|q| document_iou(&q, &truth, w, h))
                .unwrap_or_default()
        };
        println!(
            "{},{:.6},{:.6}",
            sample.id,
            score(candidates.first().map(|c| c.corners)),
            score(result)
        );
    }
    Ok(())
}
