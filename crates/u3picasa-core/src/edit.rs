//! Non-destructive photo editing recipes and undo/redo history.
//!
//! Inspired by Google Picasa 3, **originals on disk are never overwritten** during editing.
//! Instead, every adjustment is stored as a lightweight JSON-serializable [`EditParams`]
//! recipe in the SQLite catalog and rendered on-the-fly for preview or full-resolution export.

use serde::{Deserialize, Serialize};

/// Normalized crop rectangle with coordinates in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CropRect {
    /// Left edge as a fraction of image width (`0.0..1.0`).
    pub x: f32,
    /// Top edge as a fraction of image height (`0.0..1.0`).
    pub y: f32,
    /// Width fraction (`0.01..=1.0`).
    pub w: f32,
    /// Height fraction (`0.01..=1.0`).
    pub h: f32,
}

impl CropRect {
    /// Full uncropped image (`0, 0, 1, 1`).
    pub const FULL: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };

    /// Creates a safely clamped crop rectangle guaranteeing non-zero area inside `[0, 1]`.
    pub fn clamped(x: f32, y: f32, w: f32, h: f32) -> Self {
        let x = x.clamp(0.0, 0.98);
        let y = y.clamp(0.0, 0.98);
        let w = w.clamp(0.02, 1.0 - x);
        let h = h.clamp(0.02, 1.0 - y);
        Self { x, y, w, h }
    }

    /// Computes a centered crop matching the requested target aspect ratio (`target_w / target_h`)
    /// relative to an image whose current aspect ratio is `image_aspect`.
    pub fn centered_aspect(image_aspect: f32, target_aspect: f32) -> Self {
        if image_aspect <= 0.0 || target_aspect <= 0.0 {
            return Self::FULL;
        }
        if image_aspect > target_aspect {
            let w = (target_aspect / image_aspect).clamp(0.05, 1.0);
            Self::clamped((1.0 - w) * 0.5, 0.0, w, 1.0)
        } else {
            let h = (image_aspect / target_aspect).clamp(0.05, 1.0);
            Self::clamped(0.0, (1.0 - h) * 0.5, 1.0, h)
        }
    }

    /// Returns `true` if this crop effectively covers the entire image.
    pub fn is_full(&self) -> bool {
        self.x <= 1e-4 && self.y <= 1e-4 && self.w >= 0.999 && self.h >= 0.999
    }
}

/// Classic Picasa-inspired color grading effects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorEffect {
    /// Natural color (no effect applied).
    #[default]
    None,
    /// Classic luminance-weighted Black & White.
    BlackAndWhite,
    /// Punchy high-contrast film Black & White.
    HighContrastBw,
    /// Vintage warm Sepia tone.
    Sepia,
    /// Picasa-style golden Warmify boost.
    Warmify,
    /// Crisp cool blue/cyan tint.
    CoolTone,
    /// Negative color inversion.
    Invert,
}

impl ColorEffect {
    /// All selectable effects in UI order.
    pub const ALL: &'static [Self] = &[
        Self::None,
        Self::BlackAndWhite,
        Self::HighContrastBw,
        Self::Sepia,
        Self::Warmify,
        Self::CoolTone,
        Self::Invert,
    ];

    /// Human-readable label for the editor UI.
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None (Original)",
            Self::BlackAndWhite => "Black & White",
            Self::HighContrastBw => "High-Contrast B&W",
            Self::Sepia => "Sepia",
            Self::Warmify => "Warmify",
            Self::CoolTone => "Cool Tone",
            Self::Invert => "Invert",
        }
    }
}

/// Complete non-destructive edit recipe for a single photo.
///
/// All parameters default to neutral values where [`EditParams::is_identity`] returns `true`.
///
/// ```rust
/// use u3picasa_core::edit::EditParams;
///
/// let mut p = EditParams::default();
/// assert!(p.is_identity());
/// p.rotate_cw();
/// assert_eq!(p.rotation_quarters, 1);
/// assert!(!p.is_identity());
/// p.reset();
/// assert!(p.is_identity());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditParams {
    /// Exposure shift in photographic stops (`-2.0..=2.0`, default `0.0`).
    pub exposure: f32,
    /// S-curve / linear contrast adjustment (`-1.0..=1.0`, default `0.0`).
    pub contrast: f32,
    /// Highlight recovery / boost (`-1.0..=1.0`, default `0.0`).
    pub highlights: f32,
    /// Picasa "Fill Light" / shadow lift (`-1.0..=1.0`, default `0.0`).
    pub shadows: f32,
    /// Color saturation adjustment (`-1.0..=1.0`, default `0.0`, `-1.0` = grayscale).
    pub saturation: f32,
    /// Color temperature warm/cool shift (`-1.0..=1.0`, default `0.0`).
    pub temperature: f32,
    /// Green/magenta white-balance tint (`-1.0..=1.0`, default `0.0`).
    pub tint: f32,
    /// Unsharp-mask sharpening intensity (`0.0..=1.0`, default `0.0`).
    pub sharpen: f32,
    /// Radial corner darkening vignette (`0.0..=1.0`, default `0.0`).
    pub vignette: f32,
    /// Number of 90-degree clockwise rotations (`0..4`).
    pub rotation_quarters: u8,
    /// Mirror horizontally.
    pub flip_horizontal: bool,
    /// Mirror vertically.
    pub flip_vertical: bool,
    /// Fine horizon straighten angle in degrees (`-15.0..=15.0`).
    pub straighten_deg: f32,
    /// Optional normalized crop rectangle applied after rotation/straighten.
    pub crop: Option<CropRect>,
    /// Stylized color effect preset.
    pub effect: ColorEffect,
}

impl Default for EditParams {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            saturation: 0.0,
            temperature: 0.0,
            tint: 0.0,
            sharpen: 0.0,
            vignette: 0.0,
            rotation_quarters: 0,
            flip_horizontal: false,
            flip_vertical: false,
            straighten_deg: 0.0,
            crop: None,
            effect: ColorEffect::None,
        }
    }
}

impl EditParams {
    /// Returns `true` if applying this recipe produces the exact original image.
    pub fn is_identity(&self) -> bool {
        let eps = 1e-4;
        self.exposure.abs() < eps
            && self.contrast.abs() < eps
            && self.highlights.abs() < eps
            && self.shadows.abs() < eps
            && self.saturation.abs() < eps
            && self.temperature.abs() < eps
            && self.tint.abs() < eps
            && self.sharpen.abs() < eps
            && self.vignette.abs() < eps
            && (self.rotation_quarters % 4) == 0
            && !self.flip_horizontal
            && !self.flip_vertical
            && self.straighten_deg.abs() < eps
            && self.crop.as_ref().is_none_or(CropRect::is_full)
            && self.effect == ColorEffect::None
    }

    /// Resets all parameters back to their neutral defaults.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Rotates 90 degrees clockwise.
    pub fn rotate_cw(&mut self) {
        self.rotation_quarters = (self.rotation_quarters + 1) % 4;
    }

    /// Rotates 90 degrees counter-clockwise.
    pub fn rotate_ccw(&mut self) {
        self.rotation_quarters = (self.rotation_quarters + 3) % 4;
    }

    /// Clamps every floating-point slider parameter into its valid range.
    pub fn clamp(&mut self) {
        self.exposure = self.exposure.clamp(-2.0, 2.0);
        self.contrast = self.contrast.clamp(-1.0, 1.0);
        self.highlights = self.highlights.clamp(-1.0, 1.0);
        self.shadows = self.shadows.clamp(-1.0, 1.0);
        self.saturation = self.saturation.clamp(-1.0, 1.0);
        self.temperature = self.temperature.clamp(-1.0, 1.0);
        self.tint = self.tint.clamp(-1.0, 1.0);
        self.sharpen = self.sharpen.clamp(0.0, 1.0);
        self.vignette = self.vignette.clamp(0.0, 1.0);
        self.rotation_quarters %= 4;
        self.straighten_deg = self.straighten_deg.clamp(-15.0, 15.0);
        if let Some(c) = self.crop {
            let clamped = CropRect::clamped(c.x, c.y, c.w, c.h);
            self.crop = if clamped.is_full() {
                None
            } else {
                Some(clamped)
            };
        }
    }
}

/// Bounded Undo/Redo history stack for interactive non-destructive editing.
#[derive(Debug, Clone)]
pub struct EditHistory {
    states: Vec<EditParams>,
    cursor: usize,
    max_entries: usize,
}

impl EditHistory {
    /// Creates a new history initialized with `initial` state.
    pub fn new(initial: EditParams) -> Self {
        Self {
            states: vec![initial],
            cursor: 0,
            max_entries: 64,
        }
    }

    /// Returns a reference to the current active edit recipe.
    pub fn current(&self) -> &EditParams {
        &self.states[self.cursor]
    }

    /// Pushes a new committed state if it differs from the current state, truncating redo history.
    pub fn push(&mut self, next: EditParams) {
        if self.states[self.cursor] == next {
            return;
        }
        self.states.truncate(self.cursor + 1);
        self.states.push(next);
        if self.states.len() > self.max_entries {
            self.states.remove(0);
        }
        self.cursor = self.states.len() - 1;
    }

    /// Returns `true` if an undo step is available.
    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    /// Returns `true` if a redo step is available.
    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.states.len()
    }

    /// Moves one step back in history and returns the restored [`EditParams`].
    pub fn undo(&mut self) -> Option<EditParams> {
        if self.can_undo() {
            self.cursor -= 1;
            Some(self.states[self.cursor].clone())
        } else {
            None
        }
    }

    /// Moves one step forward in history and returns the restored [`EditParams`].
    pub fn redo(&mut self) -> Option<EditParams> {
        if self.can_redo() {
            self.cursor += 1;
            Some(self.states[self.cursor].clone())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_history_undo_redo_and_branching() {
        let mut h = EditHistory::new(EditParams::default());
        assert!(!h.can_undo());
        assert!(!h.can_redo());

        let step1 = EditParams {
            exposure: 0.5,
            ..Default::default()
        };
        h.push(step1.clone());

        let mut step2 = step1.clone();
        step2.contrast = 0.25;
        h.push(step2.clone());

        assert!(h.can_undo());
        assert_eq!(h.undo(), Some(step1.clone()));
        assert!(h.can_redo());
        assert_eq!(h.redo(), Some(step2));

        // Branching after undo discards previous redo branch
        h.undo();
        let mut step3 = step1;
        step3.effect = ColorEffect::Sepia;
        h.push(step3.clone());
        assert!(!h.can_redo());
        assert_eq!(h.current(), &step3);
    }

    #[test]
    fn crop_rect_centered_aspect_preserves_ratio() {
        let crop = CropRect::centered_aspect(16.0 / 9.0, 1.0);
        assert!((crop.w - 9.0 / 16.0).abs() < 1e-4);
        assert!((crop.h - 1.0).abs() < 1e-4);
        assert!((crop.x - (1.0 - crop.w) * 0.5).abs() < 1e-4);
    }
}
