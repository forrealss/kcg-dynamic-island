use crate::settings::{NotchTheme, Settings, SurfaceFill};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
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
/// Mic atau kamera sedang dipakai, hijau yang sama dengan tandanya di ponsel.
pub const GREEN: Color = rgb(0x30D158);
pub const WHITE: Color = rgb(0xFFFFFF);
pub const BLACK: Color = rgb(0);
pub const ORANGE: Color = rgb(0xFF9F0A);

/// "#16213A" menjadi warna.
pub fn hex(s: &str) -> Color {
    rgb(u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub light: bool,
    pub surface: Color,
    /// Warna di tepi bawah; sama dengan surface bila tanpa gradasi.
    pub bottom: Color,
    /// Latar panel yang dibuka di atas notch.
    pub panel: Color,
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
    fn plain(light: bool, accent: Color) -> Theme {
        let base = Theme {
            light,
            surface: BLACK,
            bottom: BLACK,
            panel: rgb(0x1A1A1D),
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
            bottom: surface,
            panel: surface,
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

    /// Warna latar dan warna teks yang tetap terbaca di atasnya, apa pun pilihan pengguna.
    /// `light` adalah tema aplikasi di Windows.
    pub fn of(s: &Settings, light: bool) -> Theme {
        let (own, accent) = (s.theme == NotchTheme::Custom, hex(&s.accent));
        let (mut top, second) = (hex(&s.surface_color), hex(&s.surface_color2));
        let light = match s.theme {
            NotchTheme::Windows => light,
            NotchTheme::Dark => false,
            NotchTheme::Light => true,
            NotchTheme::Custom if s.surface_fill == SurfaceFill::Full => (top.luminance() + second.luminance()) / 2.0 > 0.3,
            NotchTheme::Custom => top.luminance() > 0.3,
        };
        let plain = Theme::plain(light, accent);
        if !own {
            top = plain.surface;
        }
        let bottom = match s.surface_fill {
            SurfaceFill::Soft => top.mix(accent, if light { 0.2 } else { 0.22 }),
            SurfaceFill::Full => second,
            SurfaceFill::Plain => top,
        };
        if !own && s.surface_fill == SurfaceFill::Plain {
            return plain;
        }
        let (top, bottom) = (fit(top, plain.fg, light, 8.5), fit(bottom, plain.fg, light, 8.5));
        // Bagian yang paling dekat dengan warna teks menentukan keterbacaan; tengah gradasi bisa lebih gelap daripada kedua ujungnya.
        let hard = (0..5).map(|i| top.mix(bottom, i as f32 / 4.0)).min_by(|a, b| a.contrast(plain.fg).total_cmp(&b.contrast(plain.fg))).unwrap_or(top);
        Theme {
            surface: top,
            bottom,
            panel: if light { top.mix(WHITE, 0.35) } else { top.mix(WHITE, 0.07) },
            dim: faded(plain.fg, hard, 6.0),
            faint: faded(plain.fg, hard, 4.6),
            accent_text: readable(accent, hard, light),
            ..plain
        }
    }

    /// Kepekatan warna di atas kaca, dinaikkan seperlunya supaya teks redup pun tetap terbaca.
    pub fn tint_over(&self, glass: Color, wanted: f32) -> f32 {
        (0..20).map(|i| (wanted + i as f32 * 0.05).min(1.0)).find(|t| [self.surface, self.bottom].iter().all(|s| self.dim.contrast(glass.mix(*s, *t)) >= 5.0)).unwrap_or(1.0)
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
    fn kaca_dipekatkan_di_wallpaper_terang() {
        let t = Theme::of(&Settings::default(), false);
        assert_eq!(t.tint_over(rgb(0x101018), 0.45), 0.45, "wallpaper gelap tidak mengubah pilihan pengguna");
        let bright = t.tint_over(WHITE, 0.45);
        assert!(bright > 0.5 && t.dim.contrast(WHITE.mix(t.surface, bright)) >= 5.0);
    }

    #[test]
    fn teks_terbaca_di_semua_tema_warna_dan_sampul() {
        for theme in [NotchTheme::Dark, NotchTheme::Light, NotchTheme::Custom] {
            for fill in SurfaceFill::ALL {
                for (accent, _) in crate::settings::ACCENTS {
                    for surface in ["#16213A", "#F3E9D8", "#808080", "#FFFFFF"] {
                        let t = Theme::of(&Settings { theme, surface_fill: *fill, accent: accent.into(), surface_color: surface.into(), ..Default::default() }, false);
                        for c in [t.surface, t.surface.mix(t.bottom, 0.5), t.bottom] {
                            assert!(t.fg.contrast(c) >= 8.0 && t.dim.contrast(c) >= 4.5 && t.faint.contrast(c) >= 4.4 && t.accent_text.contrast(c) >= 4.3, "{theme:?} {fill:?} {accent} {surface}");
                        }
                        for cover in [0xFFFFFF, 0, 0xE0C020, 0x2040D0] {
                            let (glow, tint) = (t.glow(rgb(cover)), t.tinted(rgb(cover)));
                            assert!(tint.fg.contrast(glow) >= 6.4 && tint.dim.contrast(glow) >= 4.4, "{cover:06X}");
                        }
                    }
                }
            }
        }
    }
}
