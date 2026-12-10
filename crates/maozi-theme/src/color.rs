//! UI-agnostic color primitives, Yazi color parsing, and syntax palettes.

/// Unmultiplied 8-bit RGBA color independent of any UI toolkit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaColor {
    /// Opaque black (`#000000`).
    pub const BLACK: Self = Self::from_rgb(0, 0, 0);

    /// Opaque white (`#ffffff`).
    pub const WHITE: Self = Self::from_rgb(255, 255, 255);

    /// Constructs an opaque color from RGB channels.
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Constructs a color from unmultiplied RGBA channels.
    pub const fn from_rgba_unmultiplied(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// Color tokens used for code/syntax highlighting in preview panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyntaxPalette {
    pub normal: RgbaColor,
    pub keyword: RgbaColor,
    pub string: RgbaColor,
    pub number: RgbaColor,
    pub comment: RgbaColor,
    pub key: RgbaColor,
    pub ty: RgbaColor,
}

/// Parses a Yazi TOML color literal (`#rrggbb`, `#rgb`, or named ANSI color).
pub fn parse_yazi_color(raw: &str) -> Option<RgbaColor> {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("reset") {
        return None;
    }
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some(RgbaColor::from_rgb(r, g, b));
        }
        if hex.len() == 3 {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            return Some(RgbaColor::from_rgb(r, g, b));
        }
        return None;
    }
    match s.to_ascii_lowercase().as_str() {
        "black" => Some(RgbaColor::from_rgb(20, 22, 26)),
        "red" => Some(RgbaColor::from_rgb(217, 130, 137)),
        "green" => Some(RgbaColor::from_rgb(145, 184, 138)),
        "yellow" => Some(RgbaColor::from_rgb(208, 179, 124)),
        "blue" => Some(RgbaColor::from_rgb(127, 166, 213)),
        "magenta" => Some(RgbaColor::from_rgb(186, 154, 205)),
        "cyan" => Some(RgbaColor::from_rgb(128, 185, 187)),
        "white" => Some(RgbaColor::from_rgb(210, 214, 224)),
        "gray" | "darkgray" | "darkgrey" => Some(RgbaColor::from_rgb(119, 125, 141)),
        _ => None,
    }
}

/// Linearly blends the RGB channels of `a` and `b` using factor `t` clamped to `[0.0, 1.0]`.
pub fn blend_color(a: RgbaColor, b: RgbaColor, t: f32) -> RgbaColor {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { ((x as f32) * (1.0 - t) + (y as f32) * t).round() as u8 };
    RgbaColor::from_rgb(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b))
}

/// Computes approximate relative luminance in `[0.0, 1.0]` for an sRGB color.
pub fn color_luminance(c: RgbaColor) -> f32 {
    (0.2126 * f32::from(c.r) + 0.7152 * f32::from(c.g) + 0.0722 * f32::from(c.b)) / 255.0
}

/// Picks a high-contrast foreground color for text rendered over `bg`.
pub fn contrast_ink(bg: RgbaColor) -> RgbaColor {
    if color_luminance(bg) > 0.55 {
        RgbaColor::from_rgb(18, 20, 24)
    } else {
        RgbaColor::from_rgb(236, 239, 246)
    }
}
