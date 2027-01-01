#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Color {
    rgba(hex, 255)
}
pub const fn rgba(hex: u32, a: u8) -> Color {
    Color { r: (hex >> 16 & 255) as f32 / 255.0, g: (hex >> 8 & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a: a as f32 / 255.0 }
}

impl Color {
    pub fn fade(self, share: f32) -> Color {
        Color { a: self.a * share, ..self }
    }
    pub fn mix(self, o: Color, k: f32) -> Color {
        let f = |a: f32, b: f32| a + (b - a) * k;
        Color { r: f(self.r, o.r), g: f(self.g, o.g), b: f(self.b, o.b), a: f(self.a, o.a) }
    }
    /// Luminans relatif menurut WCAG.
    pub fn luminance(self) -> f32 {
        let l = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * l(self.r) + 0.7152 * l(self.g) + 0.0722 * l(self.b)
    }
    pub fn contrast(self, o: Color) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

pub const RED: Color = rgb(0xFF453A);
pub const DEEP_RED: Color = rgb(0xC4271D);
pub const BLUE: Color = rgb(0x0A84FF);
pub const WHITE: Color = rgb(0xFFFFFF);
pub const BLACK: Color = rgb(0);
/// Pilihan aksen, sama dengan versi aslinya.
pub const ACCENTS: [u32; 5] = [0x34C759, 0x0A84FF, 0xFF9F0A, 0xFF6482, 0xBF5AF2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub light: bool,
    pub surface: Color,
    pub fg: Color,
    pub dim: Color,
    pub faint: Color,
    pub hover: Color,
    pub soft: Color,
    pub wash: Color,
    pub track: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub on_accent: Color,
}

impl Theme {
    pub fn new(light: bool, accent: u32) -> Theme {
        let accent = rgb(accent);
        let base = Theme {
            light,
            surface: BLACK,
            fg: rgb(0xF5F5F7),
            dim: rgb(0xB4B4BC),
            faint: rgb(0x8E8E96),
            hover: rgba(0xFFFFFF, 0x1C),
            soft: rgba(0xFFFFFF, 0x1E),
            wash: rgba(0xFFFFFF, 0x0C),
            track: rgba(0xFFFFFF, 0x2C),
            accent,
            accent_text: accent,
            on_accent: rgb(0x0B0B0D),
        };
        if !light {
            return base;
        }
        let surface = rgb(0xF7F7F9);
        Theme {
            surface,
            fg: rgb(0x1C1C1E),
            dim: rgb(0x5C5C63),
            faint: rgb(0x6E6E76),
            hover: rgba(0, 0x12),
            soft: rgba(0, 0x12),
            wash: rgba(0, 0x08),
            track: rgba(0, 0x22),
            accent_text: readable(accent, surface, true),
            ..base
        }
    }

    /// Warna sampul lagu yang sudah digelapkan atau diterangkan supaya teks di atasnya tetap terbaca.
    pub fn glow(&self, cover: Color) -> Color {
        fit(cover, self.fg, self.light, 6.5)
    }

    /// Tema ini dengan teks redup yang tetap terbaca di atas warna sampul.
    pub fn tinted(&self, cover: Color) -> Theme {
        let glow = self.glow(cover);
        Theme { dim: faded(self.fg, glow, 5.0), faint: faded(self.fg, glow, 4.5), accent_text: readable(self.accent_text, glow, self.light), ..*self }
    }
}

fn steps() -> impl Iterator<Item = f32> {
    (0..25).map(|i| i as f32 * 0.04)
}
fn readable(c: Color, surface: Color, light: bool) -> Color {
    let end = if light { BLACK } else { WHITE };
    steps().map(|k| c.mix(end, k)).find(|c| c.contrast(surface) >= 4.5).unwrap_or(end)
}
fn fit(c: Color, text: Color, light: bool, contrast: f32) -> Color {
    let end = if light { WHITE } else { BLACK };
    steps().map(|k| c.mix(end, k)).find(|c| c.contrast(text) >= contrast).unwrap_or(end)
}
fn faded(text: Color, surface: Color, contrast: f32) -> Color {
    (1..=15).rev().map(|i| text.mix(surface, i as f32 * 0.03)).find(|c| c.contrast(surface) >= contrast).unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teks_terbaca_di_semua_tema_dan_warna_sampul() {
        for light in [false, true] {
            for accent in ACCENTS {
                let t = Theme::new(light, accent);
                assert!(t.dim.contrast(t.surface) >= 4.5 && t.faint.contrast(t.surface) >= 4.5 && t.accent_text.contrast(t.surface) >= 4.4);
                for cover in [0xFFFFFF, 0, 0xE0C020, 0x2040D0, 0x808080] {
                    let (glow, tint) = (t.glow(rgb(cover)), t.tinted(rgb(cover)));
                    assert!(tint.fg.contrast(glow) >= 6.4, "{cover:06X}");
                    assert!(tint.dim.contrast(glow) >= 4.4, "{cover:06X}");
                }
            }
        }
    }
}
