//! UVDoc uses the same ONNX runtime as OCR. Its worker needs no OCR models.

use rten::{ModelOptions, op_registry};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use wasm_bindgen::prelude::*;

/// Predicts the normalized sampling grid for a single RGB page.
///
/// The caller verifies the exact model file before loading it. Both input and
/// output have planar channels. The second grid channel holds y coordinates.
///
/// # Errors
///
/// Returns an error for an invalid input, model, inference failure or grid.
#[wasm_bindgen(js_name = predictUvdoc)]
pub fn predict_uvdoc(weights: Vec<u8>, rgb: Vec<f32>) -> Result<Vec<f32>, JsError> {
    predict(weights, rgb).map_err(|message| JsError::new(&message))
}

fn predict(weights: Vec<u8>, rgb: Vec<f32>) -> Result<Vec<f32>, String> {
    if rgb.len() != 3 * 712 * 488 || !rgb.iter().all(|v| (0.0..=1.0).contains(v)) {
        return Err("UVDoc requires a 488 by 712 RGB image.".into());
    }
    let model = ModelOptions::with_ops(op_registry!(Add, Concat, Conv, PRelu, Pad, Relu))
        .load(weights)
        .map_err(|e| format!("Cannot load UVDoc: {e}"))?;
    let image = NdTensor::from_data([1, 3, 712, 488], rgb);
    let output = model
        .run_one(image.view().into(), None)
        .map_err(|e| format!("UVDoc inference failed: {e}"))?;
    let grid: NdTensor<f32, 4> = output.try_into().map_err(|_| "Invalid UVDoc output type")?;
    if grid.shape() != [1, 2, 45, 31] {
        return Err("Invalid UVDoc output dimensions".into());
    }
    let grid = grid.into_data();
    if !grid.iter().all(|v| v.is_finite()) {
        return Err("Invalid UVDoc coordinates".into());
    }
    Ok(grid)
}
