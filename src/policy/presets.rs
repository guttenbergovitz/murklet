//! Validated named transformation presets declared in `murklet.toml`.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::domain::{
    Axis, BackgroundColour, BlurSigma, Brightness, Contrast, Dimension, DomainError, Dpr, Duotone,
    FitMode, Flip, Gamma, Gravity, Hue, OutputFormat, Pixelate, Posterize, Quality, ResizeFilter,
    Rotation, Saturation, Sepia, SharpenSigma, Vignette, WatermarkOpacity, WatermarkScale,
    is_valid_watermark_name,
};
use crate::policy::error::PolicyError;

/// Raw TOML configuration for a single named preset (`[presets.<name>]`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetConfig {
    /// Optional target width (`1..=max_target_dimension`).
    pub width: Option<u32>,
    /// Optional target height (`1..=max_target_dimension`).
    pub height: Option<u32>,
    /// Optional lossy output quality (`1..=100`).
    pub quality: Option<u8>,
    /// Optional output format (`jpeg`, `png`, `gif`, `webp`, `avif`).
    pub format: Option<String>,
    /// Optional resampling filter.
    pub filter: Option<String>,
    /// Optional fit mode (`fill`, `contain`, `cover`, `scale-down`).
    pub fit: Option<String>,
    /// Optional crop gravity or focal point (`center`, `north`, `fp:0.5:0.2`, etc.).
    pub gravity: Option<String>,
    /// Optional clockwise rotation (`0`, `90`, `180`, `270`).
    pub rotate: Option<u16>,
    /// Optional device pixel ratio (`"1.0"`..=`"3.0"`).
    pub dpr: Option<String>,
    /// Optional RGB hex background colour for alpha flattening (for example `"ffffff"`).
    pub bg: Option<String>,
    /// Optional mirror flip (`h`, `v`, `hv`).
    pub flip: Option<String>,
    /// Optional greyscale conversion.
    pub grayscale: Option<bool>,
    /// Optional negative / colour inversion filter.
    pub invert: Option<bool>,
    /// Optional blur sigma (`"0.5"`..=`"20.0"`).
    pub blur: Option<String>,
    /// Optional sharpen sigma (`"0.5"`..=`"10.0"`).
    pub sharpen: Option<String>,
    /// Optional brightness adjustment (`-100..=100`).
    pub brightness: Option<i16>,
    /// Optional contrast adjustment (`-100..=100`).
    pub contrast: Option<i16>,
    /// Optional saturation adjustment (`-100..=100`).
    pub saturation: Option<i16>,
    /// Optional hue rotation (`-360..=360`).
    pub hue: Option<i32>,
    /// Optional tonal gamma (`"0.2"`..=`"5.0"`).
    pub gamma: Option<String>,
    /// Optional sepia intensity (`0..=100`).
    pub sepia: Option<u8>,
    /// Optional RGB hex brand monochrome tint colour (for example `"1a73e8"`).
    #[serde(alias = "mono", alias = "monochrome")]
    pub tint: Option<String>,
    /// Optional duotone colour pair (`"<dark_hex>:<light_hex>"`).
    pub duotone: Option<String>,
    /// Optional posterize level count (`2..=16`).
    pub posterize: Option<u8>,
    /// Optional binary luminance threshold (`0..=255`).
    pub threshold: Option<u8>,
    /// Optional block pixelation size (`2..=64`).
    pub pixelate: Option<u8>,
    /// Optional radial vignette strength (`0..=100`).
    pub vignette: Option<u8>,
    /// Optional logical watermark name declared in `[watermarks]`.
    #[serde(alias = "wm")]
    pub watermark: Option<String>,
    /// Optional watermark anchor position (`south-east`, `center`, `fp:0.5:0.5`, etc.).
    pub wm_pos: Option<String>,
    /// Optional watermark opacity percentage (`1..=100`).
    pub wm_opacity: Option<u8>,
    /// Optional watermark width scale percentage (`5..=100`).
    pub wm_scale: Option<u8>,
}

/// A validated named preset whose fields already uphold all domain invariants.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidatedPreset {
    /// Optional target width (pre-DPR).
    pub width: Option<Dimension>,
    /// Optional target height (pre-DPR).
    pub height: Option<Dimension>,
    /// Optional lossy quality.
    pub quality: Option<Quality>,
    /// Optional output format.
    pub format: Option<OutputFormat>,
    /// Optional resampling filter.
    pub filter: Option<ResizeFilter>,
    /// Optional fit mode.
    pub fit: Option<FitMode>,
    /// Optional crop gravity.
    pub gravity: Option<Gravity>,
    /// Optional rotation.
    pub rotation: Option<Rotation>,
    /// Optional device pixel ratio.
    pub dpr: Option<Dpr>,
    /// Optional RGB background colour.
    pub background: Option<BackgroundColour>,
    /// Optional mirror flip.
    pub flip: Option<Flip>,
    /// Optional greyscale flag.
    pub grayscale: Option<bool>,
    /// Optional negative/invert flag.
    pub invert: Option<bool>,
    /// Optional blur sigma.
    pub blur: Option<BlurSigma>,
    /// Optional sharpen sigma.
    pub sharpen: Option<SharpenSigma>,
    /// Optional brightness offset.
    pub brightness: Option<Brightness>,
    /// Optional contrast offset.
    pub contrast: Option<Contrast>,
    /// Optional saturation offset.
    pub saturation: Option<Saturation>,
    /// Optional hue rotation.
    pub hue: Option<Hue>,
    /// Optional tonal gamma.
    pub gamma: Option<Gamma>,
    /// Optional sepia intensity.
    pub sepia: Option<Sepia>,
    /// Optional monochrome tint colour.
    pub tint: Option<BackgroundColour>,
    /// Optional duotone colour pair.
    pub duotone: Option<Duotone>,
    /// Optional posterize level count.
    pub posterize: Option<Posterize>,
    /// Optional binary threshold.
    pub threshold: Option<u8>,
    /// Optional pixelation block size.
    pub pixelate: Option<Pixelate>,
    /// Optional radial vignette strength.
    pub vignette: Option<Vignette>,
    /// Optional logical watermark name.
    pub watermark: Option<String>,
    /// Optional watermark anchor position.
    pub wm_pos: Option<Gravity>,
    /// Optional watermark opacity percentage.
    pub wm_opacity: Option<WatermarkOpacity>,
    /// Optional watermark width scale percentage.
    pub wm_scale: Option<WatermarkScale>,
}

/// Immutable registry of validated named presets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresetRegistry {
    presets: BTreeMap<String, ValidatedPreset>,
}

impl PresetRegistry {
    /// Creates an empty preset registry.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            presets: BTreeMap::new(),
        }
    }

    /// Validates all raw preset entries against `max_target_dimension` and domain bounds.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError::Validation`] if any preset name or field value is invalid.
    pub fn from_config(
        raw: &BTreeMap<String, PresetConfig>,
        max_target_dimension: u32,
    ) -> Result<Self, PolicyError> {
        let mut presets = BTreeMap::new();

        for (name, cfg) in raw {
            let validated = validate_single_preset(name, cfg, max_target_dimension)?;
            presets.insert(name.clone(), validated);
        }

        Ok(Self { presets })
    }

    /// Looks up a validated preset by exact name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&ValidatedPreset> {
        self.presets.get(name)
    }

    /// Iterates over configured preset names in sorted order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.presets.keys().map(String::as_str)
    }

    /// Returns the number of configured presets.
    #[must_use]
    pub fn len(&self) -> usize {
        self.presets.len()
    }

    /// Reports whether no presets are configured.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.presets.is_empty()
    }
}

fn validate_single_preset(
    name: &str,
    cfg: &PresetConfig,
    max_target_dimension: u32,
) -> Result<ValidatedPreset, PolicyError> {
    if !is_valid_preset_name(name) {
        return Err(PolicyError::Validation(format!(
            "preset name '{name}' must be non-empty ASCII letters, digits, '-' or '_'"
        )));
    }

    let wrap = |err: DomainError| PolicyError::Validation(format!("preset '{name}': {err}"));

    let mut preset = ValidatedPreset {
        width: cfg
            .width
            .map(|v| Dimension::new(Axis::Width, v, max_target_dimension))
            .transpose()
            .map_err(wrap)?,
        height: cfg
            .height
            .map(|v| Dimension::new(Axis::Height, v, max_target_dimension))
            .transpose()
            .map_err(wrap)?,
        quality: cfg.quality.map(Quality::new).transpose().map_err(wrap)?,
        format: cfg
            .format
            .as_deref()
            .map(str::parse::<OutputFormat>)
            .transpose()
            .map_err(wrap)?,
        filter: cfg
            .filter
            .as_deref()
            .map(str::parse::<ResizeFilter>)
            .transpose()
            .map_err(wrap)?,
        fit: cfg
            .fit
            .as_deref()
            .map(str::parse::<FitMode>)
            .transpose()
            .map_err(wrap)?,
        gravity: cfg
            .gravity
            .as_deref()
            .map(str::parse::<Gravity>)
            .transpose()
            .map_err(wrap)?,
        rotation: cfg
            .rotate
            .map(Rotation::from_degrees)
            .transpose()
            .map_err(wrap)?,
        dpr: cfg
            .dpr
            .as_deref()
            .map(str::parse::<Dpr>)
            .transpose()
            .map_err(wrap)?,
        background: cfg
            .bg
            .as_deref()
            .map(str::parse::<BackgroundColour>)
            .transpose()
            .map_err(wrap)?,
        ..ValidatedPreset::default()
    };

    populate_preset_filters(name, cfg, &mut preset)?;
    Ok(preset)
}

fn populate_preset_filters(
    name: &str,
    cfg: &PresetConfig,
    preset: &mut ValidatedPreset,
) -> Result<(), PolicyError> {
    let wrap = |err: DomainError| PolicyError::Validation(format!("preset '{name}': {err}"));

    preset.flip = cfg
        .flip
        .as_deref()
        .map(str::parse::<Flip>)
        .transpose()
        .map_err(wrap)?;
    preset.grayscale = cfg.grayscale;
    preset.invert = cfg.invert;
    preset.blur = cfg
        .blur
        .as_deref()
        .map(str::parse::<BlurSigma>)
        .transpose()
        .map_err(wrap)?;
    preset.sharpen = cfg
        .sharpen
        .as_deref()
        .map(str::parse::<SharpenSigma>)
        .transpose()
        .map_err(wrap)?;
    preset.brightness = cfg
        .brightness
        .map(Brightness::new)
        .transpose()
        .map_err(wrap)?;
    preset.contrast = cfg.contrast.map(Contrast::new).transpose().map_err(wrap)?;
    preset.saturation = cfg
        .saturation
        .map(Saturation::new)
        .transpose()
        .map_err(wrap)?;
    preset.hue = cfg.hue.map(Hue::new).transpose().map_err(wrap)?;
    preset.gamma = cfg
        .gamma
        .as_deref()
        .map(str::parse::<Gamma>)
        .transpose()
        .map_err(wrap)?;
    preset.sepia = cfg.sepia.map(Sepia::new).transpose().map_err(wrap)?;
    preset.tint = cfg
        .tint
        .as_deref()
        .map(|raw| {
            raw.parse::<BackgroundColour>()
                .map_err(|_| DomainError::InvalidTint(raw.to_owned()))
        })
        .transpose()
        .map_err(wrap)?;
    preset.duotone = cfg
        .duotone
        .as_deref()
        .map(str::parse::<Duotone>)
        .transpose()
        .map_err(wrap)?;
    preset.posterize = cfg
        .posterize
        .map(Posterize::new)
        .transpose()
        .map_err(wrap)?;
    preset.threshold = cfg.threshold;
    preset.pixelate = cfg.pixelate.map(Pixelate::new).transpose().map_err(wrap)?;
    preset.vignette = cfg.vignette.map(Vignette::new).transpose().map_err(wrap)?;
    if let Some(ref wm_name) = cfg.watermark {
        if !is_valid_watermark_name(wm_name) {
            return Err(wrap(DomainError::InvalidWatermarkName(wm_name.clone())));
        }
        preset.watermark = Some(wm_name.clone());
    }
    preset.wm_pos = cfg
        .wm_pos
        .as_deref()
        .map(str::parse::<Gravity>)
        .transpose()
        .map_err(wrap)?;
    preset.wm_opacity = cfg
        .wm_opacity
        .map(WatermarkOpacity::new)
        .transpose()
        .map_err(wrap)?;
    preset.wm_scale = cfg
        .wm_scale
        .map(WatermarkScale::new)
        .transpose()
        .map_err(wrap)?;
    Ok(())
}

fn is_valid_preset_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::DEFAULT_MAX_DIMENSION;

    #[test]
    fn validates_presets_and_rejects_invalid_names_or_bounds() {
        let mut raw = BTreeMap::new();
        raw.insert(
            "thumb".to_owned(),
            PresetConfig {
                width: Some(300),
                height: None,
                quality: Some(80),
                format: Some("webp".to_owned()),
                filter: Some("lanczos".to_owned()),
                ..PresetConfig::default()
            },
        );

        let registry = PresetRegistry::from_config(&raw, DEFAULT_MAX_DIMENSION).unwrap();
        let thumb = registry.get("thumb").unwrap();
        assert_eq!(thumb.width.unwrap().get(), 300);
        assert_eq!(thumb.quality.unwrap().get(), 80);
        assert_eq!(thumb.format, Some(OutputFormat::Webp));
        assert_eq!(thumb.filter, Some(ResizeFilter::Lanczos));

        let mut bad_name = BTreeMap::new();
        bad_name.insert("bad name!".to_owned(), PresetConfig::default());
        assert!(matches!(
            PresetRegistry::from_config(&bad_name, DEFAULT_MAX_DIMENSION),
            Err(PolicyError::Validation(_))
        ));

        let mut bad_dim = BTreeMap::new();
        bad_dim.insert(
            "huge".to_owned(),
            PresetConfig {
                width: Some(99_999),
                ..PresetConfig::default()
            },
        );
        assert!(matches!(
            PresetRegistry::from_config(&bad_dim, DEFAULT_MAX_DIMENSION),
            Err(PolicyError::Validation(_))
        ));
    }
}
