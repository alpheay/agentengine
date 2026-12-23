use super::color_names::NAMED;
use super::real;
use super::scalar::single;
use super::vector::{componentwise, float_storage};
use std::ops::{Add, AddAssign, Div, DivAssign, Index, IndexMut, Mul, MulAssign, Neg, Sub, SubAssign};

float_storage!(
    /// Red, green, blue and alpha, usually from 0 to 1 but not limited to it.
    /// `Default` is opaque black, like `Color()`; `ZERO` is transparent black.
    Color, color, 4, r 0, g 1, b 2, a 3
);
componentwise!(Color, r, g, b, a);

impl Default for Color {
    fn default() -> Self {
        Self::BLACK
    }
}

/// The complement `1 - c`, alpha included. This is what `-color` means in GDScript.
impl Neg for Color {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::ONE - self
    }
}

/// 0 to 255 for a component from 0 to 1.
fn byte(v: f32) -> i32 {
    ((v * 255.0).round() as i32).clamp(0, 255)
}

impl Color {
    /// GDScript's `Color(r, g, b)`: opaque.
    #[inline]
    pub const fn rgb(r: f64, g: f64, b: f64) -> Self {
        color(r, g, b, 1.0)
    }
    /// GDScript's `Color(c, alpha)`.
    #[inline]
    pub const fn with_alpha(self, alpha: f64) -> Self {
        Self::new(self.r, self.g, self.b, alpha as f32)
    }
    /// From `0xRRGGBBAA`.
    pub const fn hex(hex: u32) -> Self {
        let [r, g, b, a] = hex.to_be_bytes();
        Self::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0)
    }
    /// From `0xRRRRGGGGBBBBAAAA`.
    pub const fn hex64(hex: u64) -> Self {
        const fn part(hex: u64, shift: u32) -> f32 {
            (hex >> shift) as u16 as f32 / 65535.0
        }
        Self::new(part(hex, 48), part(hex, 32), part(hex, 16), part(hex, 0))
    }
    pub fn from_rgba8(r: i64, g: i64, b: i64, a: i64) -> Self {
        Self::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0)
    }
    /// Opaque, from hue, saturation and value. A hue past 1 starts again at 0.
    pub fn from_hsv(h: f64, s: f64, v: f64) -> Self {
        let (h, s, v) = (h as f32, s as f32, v as f32);
        if s == 0.0 {
            return Self::new(v, v, v, 1.0);
        }
        let h = real::fmodf(h * 6.0, 6.0);
        let sector = h.floor() as i32;
        let f = h - sector as f32;
        let p = v * (1.0 - s);
        let q = v * (1.0 - s * f);
        let t = v * (1.0 - s * (1.0 - f));
        let (r, g, b) = match sector {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        };
        Self::new(r, g, b, 1.0)
    }
    /// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`, with or without the `#`.
    pub fn html_is_valid(text: &str) -> bool {
        let digits = text.strip_prefix('#').unwrap_or(text);
        matches!(digits.chars().count(), 3 | 4 | 6 | 8) && digits.chars().all(|c| c.is_ascii_hexdigit())
    }
    /// Opaque black for text that is not a colour code.
    pub fn html(text: &str) -> Self {
        let digits = text.strip_prefix('#').unwrap_or(text);
        let count = digits.chars().count();
        // A bad digit counts as -1, so "1g" still reads as 15.
        let mut digits = digits.chars().map(|c| c.to_digit(16).map_or(-1, |d| d as i32));
        let mut parts = [0.0, 0.0, 0.0, 1.0];
        match count {
            3 | 4 => parts.iter_mut().zip(digits).for_each(|(part, d)| *part = d as f32 / 15.0),
            6 | 8 => {
                for part in &mut parts[..count / 2] {
                    let mut next = || digits.next().unwrap_or(0);
                    *part = (next() * 16 + next()) as f32 / 255.0;
                }
            }
            _ => return Self::BLACK,
        }
        if parts.iter().any(|p| *p < 0.0) {
            return Self::BLACK;
        }
        Self::new(parts[0], parts[1], parts[2], parts[3])
    }
    /// A named colour such as `"sky blue"`, ignoring case and separators.
    pub fn named(name: &str) -> Option<Self> {
        let plain = |s: &str| s.chars().filter(|c| !" -_'.".contains(*c)).collect::<String>().to_uppercase();
        let name = plain(name);
        NAMED.iter().find(|(known, _)| plain(known) == name).map(|(_, color)| *color)
    }
    /// A colour code or name, or `default` when the text is neither.
    pub fn from_string(text: &str, default: Self) -> Self {
        if Self::html_is_valid(text) { Self::html(text) } else { Self::named(text).unwrap_or(default) }
    }
    /// Lower-case hexadecimal digits without `#`.
    pub fn to_html(self, with_alpha: bool) -> String {
        let count = if with_alpha { 4 } else { 3 };
        self.to_array()[..count].iter().map(|v| format!("{:02x}", byte(*v))).collect()
    }
    /// Meant for components from 0 to 1. The excess of others spills into the
    /// components before them, as it does in the reference.
    fn pack(parts: [f32; 4]) -> u32 {
        parts.iter().fold(0, |bits, v| bits << 8 | (v * 255.0).round() as i32 as u32)
    }
    /// `0xRRGGBBAA`.
    pub fn to_rgba32(self) -> u32 {
        Self::pack([self.r, self.g, self.b, self.a])
    }
    pub fn to_argb32(self) -> u32 {
        Self::pack([self.a, self.r, self.g, self.b])
    }
    pub fn to_abgr32(self) -> u32 {
        Self::pack([self.a, self.b, self.g, self.r])
    }
    /// The red component from 0 to 255.
    pub fn r8(self) -> i64 {
        byte(self.r) as i64
    }
    pub fn g8(self) -> i64 {
        byte(self.g) as i64
    }
    pub fn b8(self) -> i64 {
        byte(self.b) as i64
    }
    pub fn a8(self) -> i64 {
        byte(self.a) as i64
    }
    fn extremes(self) -> (f32, f32) {
        let min = single::minf(single::minf(self.r, self.g), self.b);
        let max = single::maxf(single::maxf(self.r, self.g), self.b);
        (min, max)
    }
    /// The hue from 0 to 1.
    pub fn h(self) -> f64 {
        let (min, max) = self.extremes();
        let delta = max - min;
        if delta == 0.0 {
            return 0.0;
        }
        let h = if self.r == max {
            (self.g - self.b) / delta
        } else if self.g == max {
            2.0 + (self.b - self.r) / delta
        } else {
            4.0 + (self.r - self.g) / delta
        } / 6.0;
        (if h < 0.0 { h + 1.0 } else { h }) as f64
    }
    /// The saturation.
    pub fn s(self) -> f64 {
        let (min, max) = self.extremes();
        if max != 0.0 { ((max - min) / max) as f64 } else { 0.0 }
    }
    /// The value: the largest of red, green and blue.
    pub fn v(self) -> f64 {
        self.extremes().1 as f64
    }
    /// The complement, with the same alpha.
    pub fn inverted(self) -> Self {
        Self::new(1.0 - self.r, 1.0 - self.g, 1.0 - self.b, self.a)
    }
    pub fn lightened(self, amount: f64) -> Self {
        let f = |v: f32| v + (1.0 - v) * amount as f32;
        Self::new(f(self.r), f(self.g), f(self.b), self.a)
    }
    pub fn darkened(self, amount: f64) -> Self {
        let f = |v: f32| v * (1.0 - amount as f32);
        Self::new(f(self.r), f(self.g), f(self.b), self.a)
    }
    /// `over` painted on top of this colour.
    pub fn blend(self, over: Self) -> Self {
        let left = 1.0 - over.a;
        let a = self.a * left + over.a;
        if a == 0.0 {
            return Self::ZERO;
        }
        let f = |below: f32, above: f32| (below * self.a * left + above * over.a) / a;
        Self::new(f(self.r, over.r), f(self.g, over.g), f(self.b, over.b), a)
    }
    pub fn get_luminance(self) -> f64 {
        (0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b) as f64
    }
    pub fn srgb_to_linear(self) -> Self {
        let f = |v: f32| {
            if v < 0.04045 {
                v * (1.0 / 12.92)
            } else {
                real::powf(((v as f64 + 0.055) * (1.0 / (1.0 + 0.055))) as f32, 2.4)
            }
        };
        Self::new(f(self.r), f(self.g), f(self.b), self.a)
    }
    pub fn linear_to_srgb(self) -> Self {
        let f = |v: f32| {
            if v < 0.0031308 { 12.92 * v } else { ((1.0 + 0.055) * real::powf(v, 1.0 / 2.4) as f64 - 0.055) as f32 }
        };
        Self::new(f(self.r), f(self.g), f(self.b), self.a)
    }
}
