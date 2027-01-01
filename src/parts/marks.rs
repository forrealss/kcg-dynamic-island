//! Gambar kecil yang dipakai bersama Dock, bar atas, dan Menu Mulai: kotak ikon, logo tombol Mulai, dan ikon cuaca.
use crate::{
    core::weather::Sky,
    geom::{Rect, rect},
    gfx::{Gfx, Picture, Txt},
    settings::{Settings, StartLogo},
    theme::{Color, WHITE, hex, rgb},
    win::icons,
};

/// Kotak membulat berwarna seperti ikon aplikasi; `r` kotak ikonnya, termasuk sela kecil di tepinya.
pub fn squircle(g: &Gfx, r: Rect, c: Color) {
    let lift = |v: f32| (v + 26.0 / 255.0).min(1.0);
    g.fade_fill(r.inset(r.w * 0.04, r.h * 0.04), r.w * 0.23, Color { r: lift(c.r), g: lift(c.g), b: lift(c.b), a: c.a }, c);
}
/// Kotak ikon dengan lambang putih dari huruf ikon Windows.
pub fn glyph_tile(g: &Gfx, r: Rect, icon: &str, c: Color) {
    squircle(g, r, c);
    g.text(icon, r, Txt::icon(r.w * 0.46, WHITE));
}

/// Logo tombol Mulai tanpa latar. `image` gambar pilihan pengguna, untuk `StartLogo::Image`.
pub fn start_logo(g: &Gfx, logo: StartLogo, image: Option<&Picture>, r: Rect, c: Color) {
    let (x, y) = (r.x, r.y);
    match logo {
        StartLogo::Lekuk => g.logo(x, y, r.w, c),
        StartLogo::Windows => {
            let k = r.w / 20.0;
            for (column, row) in [(0.0, 0.0), (10.6, 0.0), (0.0, 10.6), (10.6, 10.6)] {
                g.fill(rect(x + column * k, y + row * k, 9.4 * k, 9.4 * k), 0.0, c);
            }
        }
        StartLogo::Grid => {
            let k = r.w / 18.0;
            for i in 0..9 {
                g.dot(x + ((i % 3) as f32 * 7.0 + 2.0) * k, y + ((i / 3) as f32 * 7.0 + 2.0) * k, 2.0 * k, c);
            }
        }
        StartLogo::Image => {
            if let Some(p) = image {
                g.picture(p, icons::inside(p, r), 0.0);
            }
        }
    }
}
/// Tombol Mulai sebagai ikon di Dock. Besarnya dibulatkan, jadi untuk memperbesarnya pakai `Gfx::place`.
pub fn start_tile(g: &Gfx, s: &Settings, image: Option<&Picture>, r: Rect) {
    if s.start_logo == StartLogo::Image {
        return start_logo(g, s.start_logo, image, r, WHITE);
    }
    squircle(g, r, rgb(0x18181C));
    let side = (r.w * if s.start_logo == StartLogo::Lekuk { 0.48 } else { 0.42 }).round();
    start_logo(g, s.start_logo, None, r.center(side, side), hex(&s.accent));
}

const CLOUD: &str = "M6.8,19 A4.6,4.6 0 0 1 6.4,9.85 A6.2,6.2 0 0 1 18.2,9.2 A4.95,4.95 0 0 1 17.6,19 Z";
const MOON: &str = "M15,3.6 A9,9 0 1 0 20.6,14.8 A7.3,7.3 0 0 1 15,3.6 Z";
const BOLT: &str = "M13.2,13.2 L9.2,18.6 L11.9,18.6 L10.8,23.2 L15.2,17 L12.5,17 L14,13.2 Z";

/// Ikon cuaca yang digambar sendiri pada bidang 24 x 24.
pub fn weather(g: &Gfx, r: Rect, sky: Sky, day: bool, light: bool) {
    let k = r.w.min(r.h) / 24.0;
    let (sun, rain, cloud) = (rgb(0xFFB340), rgb(0x4DA3FF), if light { rgb(0x9299A8) } else { rgb(0xD5D8E0) });
    let at = |x: f32, y: f32| (r.x + x * k, r.y + y * k);
    let shape = |d: &str, x: f32, y: f32, scale: f32, c: Color| g.shape(d, r.x + x * k, r.y + y * k, k * scale, c);
    let line = |a: (f32, f32), b: (f32, f32), c: Color| g.line(at(a.0, a.1), at(b.0, b.1), c, 1.7 * k);
    let shine = |x: f32, y: f32, radius: f32| {
        let mid = at(x, y);
        g.dot(mid.0, mid.1, radius * k, sun);
        for i in 0..8 {
            let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let (from, to) = (radius * 1.55, radius * 2.05);
            g.line(at(x + from * cos, y + from * sin), at(x + to * cos, y + to * sin), sun, radius * 0.38 * k);
        }
    };
    match sky {
        Sky::Clear if day => shine(12.0, 12.0, 4.8),
        Sky::Clear => shape(MOON, 0.0, 0.0, 1.0, cloud),
        Sky::Partly => {
            if day { shine(16.4, 8.0, 3.7) } else { shape(MOON, 9.5, -1.5, 0.62, cloud) }
            shape(CLOUD, 0.0, 5.2, 0.82, cloud);
        }
        Sky::Cloudy => shape(CLOUD, 0.0, 0.0, 1.0, cloud),
        _ => {
            shape(CLOUD, 0.0, if sky == Sky::Storm { -3.4 } else { -2.6 }, 1.0, cloud);
            match sky {
                Sky::Storm => shape(BOLT, 0.0, 0.0, 1.0, sun),
                Sky::Snow => {
                    for x in [7.5, 12.0, 16.5] {
                        let p = at(x, if x == 12.0 { 21.6 } else { 19.8 });
                        g.dot(p.0, p.1, 1.2 * k, cloud);
                    }
                }
                Sky::Fog => {
                    line((5.5, 19.3), (18.5, 19.3), cloud);
                    line((8.0, 22.3), (16.0, 22.3), cloud);
                }
                Sky::Drizzle => [9.5, 14.5].into_iter().for_each(|x| line((x, 19.0), (x - 0.8, 21.0), rain)),
                _ => [8.2, 12.6, 17.0].into_iter().for_each(|x| line((x, 18.9), (x - 1.5, 22.6), rain)),
            }
        }
    }
}
