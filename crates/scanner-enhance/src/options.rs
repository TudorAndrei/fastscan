use crate::clahe::ClaheParams;

/// Enhancement preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub enum EnhanceMode {
    /// Keep the photo; only manual brightness and contrast apply.
    Original,
    /// Flatten lighting, whiten the background, stretch contrast, and sharpen.
    #[default]
    Auto,
    /// Like [`EnhanceMode::Auto`], in grayscale.
    Grayscale,
    /// High-contrast binary output with Sauvola adaptive thresholding.
    BlackAndWhite,
}

/// Parameters for [`enhance`](crate::enhance).
///
/// Store this with each page so the original can be reprocessed later.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(missing_as_null))]
pub struct EnhancementOptions {
    /// Preset pipeline.
    pub mode: EnhanceMode,
    /// Brightness offset in `-1.0..=1.0`; 0 leaves it unchanged.
    pub brightness: f32,
    /// Contrast change in `-1.0..=1.0`; 0 leaves it unchanged.
    pub contrast: f32,
    /// Unsharp-mask strength in `0.0..=2.0`; 0 turns sharpening off.
    pub sharpen: f32,
    /// Local contrast enhancement (CLAHE); `None` turns it off.
    ///
    /// `None` is left out when serialized, so records written before this
    /// option existed keep their shape.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    #[cfg_attr(feature = "ts", tsify(optional, type = "ClaheParams | null"))]
    pub clahe: Option<ClaheParams>,
}

impl EnhancementOptions {
    /// Default unsharp-mask strength for the automatic presets.
    pub const DEFAULT_SHARPEN: f32 = 0.5;

    /// Returns options for `mode` with default adjustments.
    #[must_use]
    pub const fn new(mode: EnhanceMode) -> Self {
        Self {
            mode,
            brightness: 0.0,
            contrast: 0.0,
            sharpen: match mode {
                EnhanceMode::Auto | EnhanceMode::Grayscale => Self::DEFAULT_SHARPEN,
                EnhanceMode::Original | EnhanceMode::BlackAndWhite => 0.0,
            },
            clahe: None,
        }
    }
}

impl Default for EnhancementOptions {
    fn default() -> Self {
        Self::new(EnhanceMode::default())
    }
}
