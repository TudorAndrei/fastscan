use scanner_engine::core::{ImageBuffer, ImageView, PixelFormat};
use wasm_bindgen::prelude::*;

/// An image held in WASM memory, so pipeline stages do not copy through JS.
#[wasm_bindgen]
#[derive(Debug, Clone)]
pub struct RasterImage {
    inner: ImageBuffer,
}

impl RasterImage {
    /// Borrows the pixels for the engine.
    #[must_use]
    pub const fn view(&self) -> ImageView<'_> {
        self.inner.view()
    }
}

impl From<ImageBuffer> for RasterImage {
    fn from(inner: ImageBuffer) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl RasterImage {
    /// Copies RGBA pixels, for example from canvas `ImageData`.
    ///
    /// # Errors
    ///
    /// Throws if `rgba` is shorter than `width * height * 4`.
    #[wasm_bindgen(js_name = fromRgba)]
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, JsError> {
        ImageBuffer::try_new(width, height, PixelFormat::Rgba8, rgba)
            .map(Self::from)
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// Width in pixels.
    #[wasm_bindgen(getter)]
    #[must_use]
    #[expect(
        clippy::missing_const_for_fn,
        reason = "wasm_bindgen cannot export const fn"
    )]
    pub fn width(&self) -> u32 {
        self.inner.width()
    }

    /// Height in pixels.
    #[wasm_bindgen(getter)]
    #[must_use]
    #[expect(
        clippy::missing_const_for_fn,
        reason = "wasm_bindgen cannot export const fn"
    )]
    pub fn height(&self) -> u32 {
        self.inner.height()
    }

    /// Pixel layout: `"gray8"`, `"rgb8"` or `"rgba8"`.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn format(&self) -> String {
        match self.inner.format() {
            PixelFormat::Gray8 => "gray8",
            PixelFormat::Rgb8 => "rgb8",
            PixelFormat::Rgba8 => "rgba8",
        }
        .to_owned()
    }

    /// Copies the pixels in their own format.
    #[must_use]
    pub fn data(&self) -> Vec<u8> {
        self.inner.data().to_vec()
    }

    /// Copies the pixels as RGBA, ready for `new ImageData(...)`.
    #[wasm_bindgen(js_name = toRgba)]
    #[must_use]
    pub fn to_rgba(&self) -> Vec<u8> {
        self.inner.view().convert(PixelFormat::Rgba8).into_data()
    }
}
