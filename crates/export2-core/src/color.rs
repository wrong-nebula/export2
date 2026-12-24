//! Color representation, parsing, sRGB/linear conversion, and perceptual hue-range matching.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{Error, Result};

/// An 8-bit sRGB color with alpha channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba {
    /// Red channel (`0..=255`).
    pub r: u8,
    /// Green channel (`0..=255`).
    pub g: u8,
    /// Blue channel (`0..=255`).
    pub b: u8,
    /// Alpha channel (`0..=255`).
    pub a: u8,
}

impl Rgba {
    /// Creates an opaque sRGB color.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Creates an sRGB color with explicit alpha.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Formats the color as lowercase `#rrggbb` (or `#rrggbbaa` when non-opaque).
    #[must_use]
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    /// Converts sRGB channels to normalized `[0.0..=1.0]` floats.
    #[must_use]
    pub fn to_srgb_f32(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        ]
    }

    /// Builds a color from normalized sRGB `[0.0..=1.0]` channels.
    #[must_use]
    pub fn from_srgb_f32(channels: [f32; 4]) -> Self {
        Self {
            r: float_to_u8(channels[0]),
            g: float_to_u8(channels[1]),
            b: float_to_u8(channels[2]),
            a: float_to_u8(channels[3]),
        }
    }

    /// Converts sRGB color to linear-space RGBA floats (used by glTF PBR materials).
    #[must_use]
    pub fn to_linear_f32(self) -> [f32; 4] {
        [
            srgb_to_linear(f32::from(self.r) / 255.0),
            srgb_to_linear(f32::from(self.g) / 255.0),
            srgb_to_linear(f32::from(self.b) / 255.0),
            f32::from(self.a) / 255.0,
        ]
    }

    /// Builds an sRGB color from linear-space RGBA floats (used by glTF PBR materials).
    #[must_use]
    pub fn from_linear_f32(channels: [f32; 4]) -> Self {
        Self {
            r: float_to_u8(linear_to_srgb(channels[0])),
            g: float_to_u8(linear_to_srgb(channels[1])),
            b: float_to_u8(linear_to_srgb(channels[2])),
            a: float_to_u8(channels[3]),
        }
    }

    /// Converts the RGB channels to `(hue_deg, saturation, lightness)` in `[0..360)`, `[0..1]`, `[0..1]`.
    #[must_use]
    pub fn to_hsl(self) -> (f32, f32, f32) {
        let red = f32::from(self.r) / 255.0;
        let green = f32::from(self.g) / 255.0;
        let blue = f32::from(self.b) / 255.0;

        let max = red.max(green).max(blue);
        let min = red.min(green).min(blue);
        let delta = max - min;
        let lightness = f32::midpoint(max, min);

        if delta <= 1e-6 {
            return (0.0, 0.0, lightness);
        }

        let saturation = if lightness > 0.5 {
            delta / (2.0 - max - min)
        } else {
            delta / (max + min)
        };

        let mut hue = if (max - red).abs() <= 1e-6 {
            ((green - blue) / delta) % 6.0
        } else if (max - green).abs() <= 1e-6 {
            (blue - red) / delta + 2.0
        } else {
            (red - green) / delta + 4.0
        };
        hue *= 60.0;
        if hue < 0.0 {
            hue += 360.0;
        }
        (hue, saturation.clamp(0.0, 1.0), lightness.clamp(0.0, 1.0))
    }

    /// Constructs a color from `(hue_deg, saturation, lightness)` plus alpha.
    #[must_use]
    pub fn from_hsl(hue: f32, saturation: f32, lightness: f32, alpha: u8) -> Self {
        let hue = hue.rem_euclid(360.0);
        let saturation = saturation.clamp(0.0, 1.0);
        let lightness = lightness.clamp(0.0, 1.0);

        let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
        let second = chroma * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
        let match_val = lightness - chroma * 0.5;

        let (r1, g1, b1) = match hue {
            h if h < 60.0 => (chroma, second, 0.0),
            h if h < 120.0 => (second, chroma, 0.0),
            h if h < 180.0 => (0.0, chroma, second),
            h if h < 240.0 => (0.0, second, chroma),
            h if h < 300.0 => (second, 0.0, chroma),
            _ => (chroma, 0.0, second),
        };

        Self {
            r: float_to_u8(r1 + match_val),
            g: float_to_u8(g1 + match_val),
            b: float_to_u8(b1 + match_val),
            a: alpha,
        }
    }

    /// Euclidean RGB distance normalized to `0.0..=1.0`.
    #[must_use]
    pub fn rgb_distance(self, other: Self) -> f32 {
        let dr = (f32::from(self.r) - f32::from(other.r)) / 255.0;
        let dg = (f32::from(self.g) - f32::from(other.g)) / 255.0;
        let db = (f32::from(self.b) - f32::from(other.b)) / 255.0;
        ((dr * dr + dg * dg + db * db) / 3.0).sqrt()
    }

    /// Checks whether `self` matches `target` within `tolerance` (`0.0..=1.0`).
    ///
    /// For chromatic targets (`saturation >= 0.15`), matches by circular hue proximity
    /// plus saturation floor so "turn red blue" catches shades of red cleanly.
    /// For near-neutral targets (white/gray/black), matches by Euclidean RGB distance.
    #[must_use]
    pub fn matches_with_tolerance(self, target: Self, tolerance: f32) -> bool {
        let tol = tolerance.clamp(0.0, 1.0);
        if tol <= 1e-4 {
            return self.r == target.r && self.g == target.g && self.b == target.b;
        }

        let (th, ts, tl) = target.to_hsl();
        if ts < 0.15 {
            return self.rgb_distance(target) <= tol;
        }

        let (sh, ss, sl) = self.to_hsl();
        if ss < 0.12 {
            return false;
        }
        let hue_diff = circular_hue_distance(sh, th);
        let max_hue_deg = 12.0 + tol * 60.0;
        let max_light_diff = 0.20 + tol * 0.55;
        hue_diff <= max_hue_deg && (sl - tl).abs() <= max_light_diff
    }

    /// Shifts a matching raster pixel from `from` toward `to` while preserving shading and anti-aliasing.
    #[must_use]
    pub fn shift_toward(self, from: Self, to: Self, tolerance: f32) -> Self {
        ColorShifter::new(from, to, tolerance).shift(self)
    }
}

/// Precomputed per-operation color shifter that hoists `from`/`to` HSL conversions
/// and tolerance bounds out of per-pixel raster loops.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ColorShifter {
    from: Rgba,
    to: Rgba,
    tol: f32,
    tol_sq_rgb: f32,
    is_neutral: bool,
    fh: f32,
    th: f32,
    ts: f32,
    max_hue_deg: f32,
    inner_hue: f32,
    hue_feather_span: f32,
    sat_scale: f32,
    luma_shift: f32,
}

impl ColorShifter {
    #[must_use]
    pub(crate) fn new(from: Rgba, to: Rgba, tolerance: f32) -> Self {
        let tol = tolerance.clamp(0.0, 1.0);
        let (fh, fs, fl) = from.to_hsl();
        let (th, ts, tl) = to.to_hsl();
        let max_hue_deg = 12.0 + tol * 60.0;
        let inner_hue = max_hue_deg * 0.65;
        Self {
            from,
            to,
            tol,
            tol_sq_rgb: tol * tol * 3.0,
            is_neutral: fs < 0.15,
            fh,
            th,
            ts,
            max_hue_deg,
            inner_hue,
            hue_feather_span: max_hue_deg - inner_hue,
            sat_scale: ts / fs.max(0.1),
            luma_shift: (tl - fl) * 0.45,
        }
    }

    #[inline]
    #[must_use]
    pub(crate) fn shift(&self, px: Rgba) -> Rgba {
        if px.a == 0 {
            return px;
        }
        if self.is_neutral {
            let dr = (f32::from(px.r) - f32::from(self.from.r)) / 255.0;
            let dg = (f32::from(px.g) - f32::from(self.from.g)) / 255.0;
            let db = (f32::from(px.b) - f32::from(self.from.b)) / 255.0;
            let dist_sq_3 = dr * dr + dg * dg + db * db;
            if dist_sq_3 > self.tol_sq_rgb {
                return px;
            }
            let dist = (dist_sq_3 / 3.0).sqrt();
            if dist > self.tol {
                return px;
            }
            let weight = if self.tol <= 1e-4 {
                1.0
            } else {
                (1.0 - dist / self.tol).clamp(0.0, 1.0)
            };
            return Rgba {
                r: lerp_u8(px.r, self.to.r, weight),
                g: lerp_u8(px.g, self.to.g, weight),
                b: lerp_u8(px.b, self.to.b, weight),
                a: px.a,
            };
        }

        let (sh, ss, sl) = px.to_hsl();
        if ss < 0.12 {
            return px;
        }

        let hue_diff = circular_hue_distance(sh, self.fh);
        if hue_diff > self.max_hue_deg {
            return px;
        }

        // Smooth feather across the outer 35% of the hue window for clean anti-aliased edges.
        let weight = if hue_diff <= self.inner_hue {
            1.0
        } else {
            1.0 - ((hue_diff - self.inner_hue) / self.hue_feather_span).clamp(0.0, 1.0)
        };

        let signed_hue_delta = signed_hue_offset(self.fh, sh);
        let target_h = (self.th + signed_hue_delta * 0.5).rem_euclid(360.0);
        let target_s = if self.ts < 0.05 {
            self.ts
        } else {
            (ss * self.sat_scale).clamp(0.0, 1.0)
        };
        let target_l = (sl + self.luma_shift).clamp(0.0, 1.0);

        let shifted = Rgba::from_hsl(target_h, target_s, target_l, px.a);
        Rgba {
            r: lerp_u8(px.r, shifted.r, weight),
            g: lerp_u8(px.g, shifted.g, weight),
            b: lerp_u8(px.b, shifted.b, weight),
            a: px.a,
        }
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl FromStr for Rgba {
    type Err = Error;

    fn from_str(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();

        if let Some(named) = parse_named_color(&lower) {
            return Ok(named);
        }

        if let Some(rgb_body) = lower.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
            return parse_rgb_fn(rgb_body, trimmed);
        }

        if let Some(rgba_body) = lower
            .strip_prefix("rgba(")
            .and_then(|s| s.strip_suffix(')'))
        {
            return parse_rgba_fn(rgba_body, trimmed);
        }

        let hex = lower.strip_prefix('#').unwrap_or(&lower);
        if !hex.is_ascii() {
            return Err(Error::InvalidColor {
                input: trimmed.to_owned(),
                reason: "hex color must be ASCII".to_owned(),
            });
        }
        match hex.len() {
            3 => {
                let r = parse_hex_nibble(&hex[0..1], trimmed)?;
                let g = parse_hex_nibble(&hex[1..2], trimmed)?;
                let b = parse_hex_nibble(&hex[2..3], trimmed)?;
                Ok(Self::rgb(r * 17, g * 17, b * 17))
            }
            4 => {
                let r = parse_hex_nibble(&hex[0..1], trimmed)?;
                let g = parse_hex_nibble(&hex[1..2], trimmed)?;
                let b = parse_hex_nibble(&hex[2..3], trimmed)?;
                let a = parse_hex_nibble(&hex[3..4], trimmed)?;
                Ok(Self::new(r * 17, g * 17, b * 17, a * 17))
            }
            6 => {
                let r = parse_hex_byte(&hex[0..2], trimmed)?;
                let g = parse_hex_byte(&hex[2..4], trimmed)?;
                let b = parse_hex_byte(&hex[4..6], trimmed)?;
                Ok(Self::rgb(r, g, b))
            }
            8 => {
                let r = parse_hex_byte(&hex[0..2], trimmed)?;
                let g = parse_hex_byte(&hex[2..4], trimmed)?;
                let b = parse_hex_byte(&hex[4..6], trimmed)?;
                let a = parse_hex_byte(&hex[6..8], trimmed)?;
                Ok(Self::new(r, g, b, a))
            }
            _ => Err(Error::InvalidColor {
                input: trimmed.to_owned(),
                reason: "expected CSS name, #RGB, #RRGGBB, #RRGGBBAA, or rgb(...)".to_owned(),
            }),
        }
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        raw.parse().map_err(serde::de::Error::custom)
    }
}

fn parse_named_color(name: &str) -> Option<Rgba> {
    let rgb = match name {
        "red" => (255, 0, 0),
        "blue" => (0, 0, 255),
        "green" => (0, 128, 0),
        "lime" => (0, 255, 0),
        "white" => (255, 255, 255),
        "black" => (0, 0, 0),
        "yellow" => (255, 255, 0),
        "cyan" | "aqua" => (0, 255, 255),
        "magenta" | "fuchsia" => (255, 0, 255),
        "orange" => (255, 165, 0),
        "purple" => (128, 0, 128),
        "pink" => (255, 192, 203),
        "gray" | "grey" => (128, 128, 128),
        "teal" => (0, 128, 128),
        "navy" => (0, 0, 128),
        "indigo" => (75, 0, 130),
        "coral" => (255, 127, 80),
        "crimson" => (220, 20, 60),
        "gold" => (255, 215, 0),
        "silver" => (192, 192, 192),
        "transparent" => return Some(Rgba::new(0, 0, 0, 0)),
        _ => return None,
    };
    Some(Rgba::rgb(rgb.0, rgb.1, rgb.2))
}

fn parse_rgb_fn(body: &str, original: &str) -> Result<Rgba> {
    let parts: Vec<&str> = body.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        return Err(Error::InvalidColor {
            input: original.to_owned(),
            reason: "rgb() expects 3 channels".to_owned(),
        });
    }
    let parse_ch = |s: &str| {
        s.parse::<u8>().map_err(|_| Error::InvalidColor {
            input: original.to_owned(),
            reason: format!("invalid rgb channel `{s}`"),
        })
    };
    Ok(Rgba::rgb(
        parse_ch(parts[0])?,
        parse_ch(parts[1])?,
        parse_ch(parts[2])?,
    ))
}

fn parse_rgba_fn(body: &str, original: &str) -> Result<Rgba> {
    let parts: Vec<&str> = body.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return Err(Error::InvalidColor {
            input: original.to_owned(),
            reason: "rgba() expects 4 channels".to_owned(),
        });
    }
    let parse_ch = |s: &str| {
        s.parse::<u8>().map_err(|_| Error::InvalidColor {
            input: original.to_owned(),
            reason: format!("invalid rgba channel `{s}`"),
        })
    };
    let alpha_f: f32 = parts[3].parse().map_err(|_| Error::InvalidColor {
        input: original.to_owned(),
        reason: format!("invalid alpha `{}`", parts[3]),
    })?;
    let a = if alpha_f <= 1.0 {
        float_to_u8(alpha_f)
    } else {
        float_to_u8(alpha_f / 255.0)
    };
    Ok(Rgba::new(
        parse_ch(parts[0])?,
        parse_ch(parts[1])?,
        parse_ch(parts[2])?,
        a,
    ))
}

fn parse_hex_nibble(s: &str, original: &str) -> Result<u8> {
    u8::from_str_radix(s, 16).map_err(|_| Error::InvalidColor {
        input: original.to_owned(),
        reason: format!("invalid hex digit `{s}`"),
    })
}

fn parse_hex_byte(s: &str, original: &str) -> Result<u8> {
    u8::from_str_radix(s, 16).map_err(|_| Error::InvalidColor {
        input: original.to_owned(),
        reason: format!("invalid hex byte `{s}`"),
    })
}

fn float_to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let af = f32::from(a);
    let bf = f32::from(b);
    (af + (bf - af) * t.clamp(0.0, 1.0)).round() as u8
}

fn circular_hue_distance(a: f32, b: f32) -> f32 {
    let diff = (a - b).abs() % 360.0;
    if diff > 180.0 { 360.0 - diff } else { diff }
}

fn signed_hue_offset(from: f32, to: f32) -> f32 {
    let mut diff = (to - from) % 360.0;
    if diff > 180.0 {
        diff -= 360.0;
    } else if diff < -180.0 {
        diff += 360.0;
    }
    diff
}

fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_named_hex_and_rgb_colors() {
        assert_eq!("red".parse::<Rgba>().unwrap(), Rgba::rgb(255, 0, 0));
        assert_eq!("#0055ff".parse::<Rgba>().unwrap(), Rgba::rgb(0, 85, 255));
        assert_eq!("#f0a".parse::<Rgba>().unwrap(), Rgba::rgb(255, 0, 170));
        assert_eq!(
            "rgb(12, 34, 56)".parse::<Rgba>().unwrap(),
            Rgba::rgb(12, 34, 56)
        );
    }

    #[test]
    fn shifts_red_pixel_to_blue_while_leaving_green_untouched() {
        let red = Rgba::rgb(220, 30, 30);
        let green = Rgba::rgb(30, 210, 40);
        let from = Rgba::rgb(255, 0, 0);
        let to = Rgba::rgb(0, 80, 255);

        let shifted_red = red.shift_toward(from, to, 0.35);
        assert!(
            shifted_red.b > shifted_red.r + 100,
            "expected blue-dominant pixel, got {shifted_red:?}"
        );

        let shifted_green = green.shift_toward(from, to, 0.35);
        assert_eq!(shifted_green, green);
    }

    #[test]
    fn linear_round_trip_stays_within_one_bit() {
        let sample = Rgba::rgb(210, 64, 18);
        let back = Rgba::from_linear_f32(sample.to_linear_f32());
        assert!(sample.r.abs_diff(back.r) <= 1);
        assert!(sample.g.abs_diff(back.g) <= 1);
        assert!(sample.b.abs_diff(back.b) <= 1);
    }
}
