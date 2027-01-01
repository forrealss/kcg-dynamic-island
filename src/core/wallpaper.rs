//! Melukis wallpaper piksel demi piksel, supaya gradasinya mulus tanpa garis-garis warna. Hasilnya BGRA tanpa bagian tembus pandang.
use super::{colors::Lab, sha256::sha256};
use crate::{
    clock::{DAY, date, day_of},
    settings::{WallpaperKind, WallpaperRotation},
};

/// Tiap palet berurutan dari gelap ke terang.
pub const PALETTES: [(&str, [u32; 5]); 12] = [
    ("Senja", [0x1B1238, 0x5B2A6E, 0xC8446A, 0xF58A5B, 0xFFD18C]),
    ("Laut", [0x04162E, 0x0A3A66, 0x1273A8, 0x4CB8D4, 0xC9F0EE]),
    ("Hutan", [0x0B1F17, 0x1D4634, 0x3E7D52, 0x8DBB6B, 0xE9E6B0]),
    ("Lavender", [0x1E1A3C, 0x4B3F8F, 0x8A78D6, 0xC7B2F2, 0xF4E3F5]),
    ("Bara", [0x1C0A0C, 0x5A1520, 0xB3262B, 0xF0662F, 0xFFC15E]),
    ("Kabut", [0x2A3440, 0x55687A, 0x8FA3B3, 0xC5D0D6, 0xF1EFEA]),
    ("Malam", [0x05060F, 0x11153A, 0x27307A, 0x4D64C9, 0xA9C1FF]),
    ("Mangga", [0x3A1C04, 0xA4510B, 0xF08C1B, 0xFFC247, 0xFFF0B8]),
    ("Toska", [0x06232A, 0x0C5560, 0x159B97, 0x6AD8BE, 0xDDF7E3]),
    ("Mawar", [0x2B0B1E, 0x7A1E4B, 0xD64B7F, 0xF79BB4, 0xFFE3E4]),
    ("Pasir", [0x2E2218, 0x6E543C, 0xB5936B, 0xDEC7A0, 0xF7EEDC]),
    ("Grafit", [0x0A0A0C, 0x1F2025, 0x3B3D45, 0x6A6D78, 0xA9ADB8]),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Recipe {
    pub kind: WallpaperKind,
    pub palette: usize,
    pub seed: i32,
    /// Kekuatan butiran, 0 sampai 100.
    pub grain: i32,
}

/// Penanda jangka waktu; wallpaper diganti saat nilainya berubah. `now` jam lokal dalam detik.
pub fn period(now: i64, rotation: WallpaperRotation) -> String {
    let (y, m, d) = date(day_of(now));
    match rotation {
        WallpaperRotation::Hourly => format!("{y:04}{m:02}{d:02}{:02}", now.rem_euclid(DAY) / 3600),
        WallpaperRotation::Daily => format!("{y:04}{m:02}{d:02}"),
        WallpaperRotation::Off => String::new(),
    }
}
/// Resep untuk jangka waktu itu. Hasilnya selalu sama, jadi memulai ulang aplikasi tidak mengganti gambar.
/// Palet -1 berarti paletnya ikut berganti.
pub fn recipe(kind: WallpaperKind, palette: i32, seed: i32, grain: i32, period: &str) -> Recipe {
    let mix = if period.is_empty() {
        seed
    } else {
        let h = sha256(format!("{seed}|{period}").as_bytes());
        i32::from_le_bytes([h[0], h[1], h[2], h[3]]) & i32::MAX
    };
    let n = PALETTES.len() as i32;
    Recipe { kind, palette: if palette < 0 { mix.rem_euclid(n) } else { palette % n } as usize, seed: mix, grain }
}
/// Foto untuk jangka waktu itu, bergiliran menurut nama berkas.
pub fn photo(files: &[String], now: i64, rotation: WallpaperRotation) -> Option<&String> {
    // Dihitung sejak tahun 1, sama seperti versi C#.
    let since = now + 62_135_596_800;
    let turn = match rotation {
        WallpaperRotation::Hourly => since / 3600,
        WallpaperRotation::Daily => since / DAY,
        WallpaperRotation::Off => 0,
    };
    let mut all: Vec<&String> = files.iter().collect();
    all.sort_by_cached_key(|f| f.to_uppercase());
    (!all.is_empty()).then(|| all[(turn % all.len() as i64) as usize])
}

/// Pengacak yang sama dengan `System.Random` di .NET, supaya nomor variasi yang sama menghasilkan gambar yang sama.
pub struct Random {
    seeds: [i32; 56],
    a: usize,
    b: usize,
}
impl Random {
    pub fn new(seed: i32) -> Random {
        let mut s = [0i32; 56];
        let (mut mj, mut mk, mut at) = (161_803_398 - seed.checked_abs().unwrap_or(i32::MAX), 1, 0);
        s[55] = mj;
        for _ in 1..55 {
            at = (at + 21) % 55;
            s[at] = mk;
            mk = mj.wrapping_sub(mk);
            if mk < 0 {
                mk = mk.wrapping_add(i32::MAX);
            }
            mj = s[at];
        }
        for _ in 1..5 {
            for i in 1..56 {
                let n = if i + 30 >= 55 { i + 30 - 55 } else { i + 30 };
                s[i] = s[i].wrapping_sub(s[1 + n]);
                if s[i] < 0 {
                    s[i] = s[i].wrapping_add(i32::MAX);
                }
            }
        }
        Random { seeds: s, a: 0, b: 21 }
    }
    fn raw(&mut self) -> i32 {
        self.a = if self.a + 1 >= 56 { 1 } else { self.a + 1 };
        self.b = if self.b + 1 >= 56 { 1 } else { self.b + 1 };
        let mut v = self.seeds[self.a].wrapping_sub(self.seeds[self.b]);
        if v == i32::MAX {
            v -= 1;
        }
        if v < 0 {
            v = v.wrapping_add(i32::MAX);
        }
        self.seeds[self.a] = v;
        v
    }
    pub fn double(&mut self) -> f64 {
        self.raw() as f64 * (1.0 / i32::MAX as f64)
    }
    pub fn below(&mut self, most: i32) -> i32 {
        (self.double() * most as f64) as i32
    }
}

type Shade = Box<dyn Fn(f64, f64) -> Lab + Sync>;

/// Membagi baris gambarnya ke beberapa thread. `line` menerima nomor baris dan pikselnya.
fn rows(pixels: &mut [u8], width: usize, line: impl Fn(usize, &mut [u8]) + Sync) {
    let stride = width * 4;
    let height = pixels.len() / stride;
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8);
    let part = height.div_ceil(workers).max(1);
    std::thread::scope(|s| {
        for (i, block) in pixels.chunks_mut(part * stride).enumerate() {
            let line = &line;
            s.spawn(move || block.chunks_exact_mut(stride).enumerate().for_each(|(y, row)| line(i * part + y, row)));
        }
    });
}

pub fn paint(r: &Recipe, width: usize, height: usize) -> Vec<u8> {
    let colors: Vec<Lab> = PALETTES[r.palette].1.iter().map(|c| Lab::from_hex(*c)).collect();
    let (aspect, pixel) = (width as f64 / height as f64, 1.0 / height as f64);
    let mut random = Random::new(r.seed);
    let shade = if r.kind == WallpaperKind::Abstract { abstract_shade(&mut random, &colors, aspect, pixel) } else { gradient(&mut random, &colors, aspect) };
    let gamma: Vec<f32> = (0..=8192)
        .map(|i| {
            let x = i as f64 / 8192.0;
            if x <= 0.0031308 { (x * 12.92 * 255.0) as f32 } else { ((1.055 * x.powf(1.0 / 2.4) - 0.055) * 255.0) as f32 }
        })
        .collect();
    let byte = |linear: f64, noise: f64| (gamma[(linear.clamp(0.0, 1.0) * 8192.0) as usize] as f64 + noise + 0.5).clamp(0.0, 255.0) as u8;
    let (grain, seed) = (strength(r.grain), r.seed);
    let mut pixels = vec![0u8; width * height * 4];
    rows(&mut pixels, width, |y, row| {
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let [red, green, blue] = shade((x as f64 + 0.5) * pixel, (y as f64 + 0.5) * pixel).to_linear();
            // Butiran sangat halus selalu ada, supaya peralihan warna tidak tampak bertingkat.
            let n = noise(x, y, seed) * grain + (noise(x, y, seed.wrapping_add(7)) - noise(x, y, seed.wrapping_add(13))) * 0.7;
            p.copy_from_slice(&[byte(blue, n), byte(green, n), byte(red, n), 255]);
        }
    });
    pixels
}

/// Menambah butiran pada foto.
pub fn add_grain(pixels: &mut [u8], width: usize, grain: i32, seed: i32) {
    if grain <= 0 {
        return;
    }
    let strength = strength(grain);
    rows(pixels, width, |y, row| {
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let n = noise(x, y, seed) * strength;
            p[..3].iter_mut().for_each(|c| *c = (*c as f64 + n).clamp(0.0, 255.0) as u8);
        }
    });
}

/// Mengulang gambar sebagai pola di atas latar. Gambar tanpa bagian tembus pandang dirapatkan dan dicerminkan supaya sambungannya tidak terlihat;
/// yang tembus pandang, misalnya logo, diberi jarak dan disusun berselang-seling. `tile` BGRA dengan alfa yang sudah dikalikan.
pub fn add_pattern(pixels: &mut [u8], width: usize, tile: &[u8], tw: usize, th: usize) {
    let solid = tile.chunks_exact(4).all(|p| p[3] == 255);
    let (sx, sy) = if solid { (tw, th) } else { (tw * 8 / 5, th * 8 / 5) };
    rows(pixels, width, |y, row| {
        let (line, mut iny) = (y / sy, y % sy);
        if iny >= th {
            return;
        }
        if solid && line % 2 == 1 {
            iny = th - 1 - iny;
        }
        for (x, p) in row.chunks_exact_mut(4).enumerate() {
            let shifted = x + if solid || line % 2 == 0 { 0 } else { sx / 2 };
            let (column, mut inx) = (shifted / sx, shifted % sx);
            if inx >= tw {
                continue;
            }
            if solid && column % 2 == 1 {
                inx = tw - 1 - inx;
            }
            let from = (iny * tw + inx) * 4;
            let keep = 255 - tile[from + 3] as u32;
            for c in 0..3 {
                p[c] = (tile[from + c] as u32 + p[c] as u32 * keep / 255).min(255) as u8;
            }
        }
    });
}

fn strength(grain: i32) -> f64 {
    grain.clamp(0, 100) as f64 / 100.0 * 46.0
}
/// Nilai acak -0,5 sampai 0,5 yang tetap untuk tiap piksel.
fn noise(x: usize, y: usize, seed: i32) -> f64 {
    let mut h = (x as u32).wrapping_mul(374_761_393).wrapping_add((y as u32).wrapping_mul(668_265_263)).wrapping_add((seed as u32).wrapping_mul(2_246_822_519));
    h = (h ^ h >> 13).wrapping_mul(1_274_126_177);
    h = (h ^ h >> 16).wrapping_mul(2_654_435_761);
    ((h ^ h >> 15) & 0xFFFF) as f64 / 65535.0 - 0.5
}
fn at(colors: &[Lab], t: f64) -> Lab {
    let t = t.clamp(0.0, 1.0) * (colors.len() - 1) as f64;
    let i = (t as usize).min(colors.len() - 2);
    colors[i].mix(colors[i + 1], t - i as f64)
}

/// Beberapa gumpalan warna lembut yang saling melebur.
fn gradient(random: &mut Random, colors: &[Lab], aspect: f64) -> Shade {
    use std::f64::consts::TAU;
    let mut next = |from: f64, to: f64| from + random.double() * (to - from);
    // Warna gelap mendapat bagian lebih luas, supaya ikon dan teks di desktop tetap terbaca.
    let mut blobs: Vec<(f64, f64, f64, Lab)> = vec![];
    for (i, q) in [0.02, 0.2, 0.42, 0.63, 0.86, 0.3].into_iter().enumerate() {
        let i = i as f64;
        let x = aspect * (0.5 + 0.55 * (i * 2.4 + next(-0.5, 0.5)).cos());
        let y = 0.5 + 0.55 * (i * 2.4 + next(-0.5, 0.5)).sin();
        blobs.push((x, y, 1.0 / next(0.42, 0.66).powi(2), at(colors, q)));
    }
    let (turn, a, b) = (next(0.0, TAU), next(0.0, TAU), next(0.0, TAU));
    let (sin, cos) = turn.sin_cos();
    for blob in &mut blobs {
        let (dx, dy) = (blob.0 - aspect / 2.0, blob.1 - 0.5);
        (blob.0, blob.1) = (aspect / 2.0 + dx * cos - dy * sin, 0.5 + dx * sin + dy * cos);
    }
    Box::new(move |x, y| {
        let u = x + 0.13 * (3.1 * y + a).sin() + 0.05 * (6.2 * y + b).sin();
        let v = y + 0.12 * (2.6 * x + b).sin() + 0.04 * (5.1 * x + a).sin();
        let (mut sum, mut l, mut ca, mut cb) = (0.0, 0.0, 0.0, 0.0);
        for (bx, by, tight, c) in &blobs {
            let w = (-((u - bx) * (u - bx) + (v - by) * (v - by)) * tight).exp() + 1e-5;
            sum += w;
            l += w * c.l;
            ca += w * c.a;
            cb += w * c.b;
        }
        Lab::new(l / sum, ca / sum, cb / sum)
    })
}

fn abstract_shade(random: &mut Random, colors: &[Lab], aspect: f64, pixel: f64) -> Shade {
    match random.below(3) {
        0 => waves(random, colors, pixel),
        1 => circles(random, colors, aspect, pixel),
        _ => ridges(random, colors, aspect, pixel),
    }
}

/// Lapisan seperti potongan kertas: tiap lapisan menutup yang di belakangnya dan menjatuhkan bayangan tipis.
fn cover(mut below: Lab, mut layer: Lab, depth: f64, pixel: f64) -> Lab {
    let shown = (depth / pixel + 0.5).clamp(0.0, 1.0);
    if shown < 1.0 {
        below.l *= 1.0 - 0.3 * (depth.min(0.0) * 15.0).exp();
    }
    if shown > 0.0 {
        layer.l += 0.045 * (-depth.max(0.0) * 9.0).exp();
    }
    if shown <= 0.0 { below } else if shown >= 1.0 { layer } else { below.mix(layer, shown) }
}

fn waves(random: &mut Random, colors: &[Lab], pixel: f64) -> Shade {
    use std::f64::consts::TAU;
    let (sin, cos) = ((random.double() - 0.5) * 0.9).sin_cos();
    let light = random.below(2) == 0;
    let layers: Vec<_> = (0..6)
        .map(|i| {
            let i = i as f64;
            let base = 0.14 + i * 0.155 + (random.double() - 0.5) * 0.05;
            let (a1, f1, p1) = (0.05 + random.double() * 0.06, 1.6 + random.double() * 1.6, random.double() * TAU);
            let (a2, f2, p2) = (0.02 + random.double() * 0.025, 3.6 + random.double() * 2.6, random.double() * TAU);
            (base, a1, f1, p1, a2, f2, p2, at(colors, if light { 0.92 - i * 0.165 } else { 0.1 + i * 0.165 }))
        })
        .collect();
    let (back, glow) = (at(colors, if light { 1.0 } else { 0.0 }), at(colors, if light { 0.8 } else { 0.16 }));
    Box::new(move |x, y| {
        let (s, t) = (x * cos + y * sin, y * cos - x * sin + sin * 0.8);
        layers.iter().fold(back.mix(glow, (t * 2.2).clamp(0.0, 1.0)), |c, (base, a1, f1, p1, a2, f2, p2, layer)| cover(c, *layer, t - (base + a1 * (f1 * s + p1).sin() + a2 * (f2 * s + p2).sin()), pixel))
    })
}

fn circles(random: &mut Random, colors: &[Lab], aspect: f64, pixel: f64) -> Shade {
    let sx = aspect * if random.below(2) == 0 { 0.12 } else { 0.88 };
    let sy = if random.below(2) == 0 { 0.05 } else { 0.95 };
    let (ex, ey) = (aspect - sx * 0.72, 0.5 + (random.double() - 0.5) * 0.5);
    let light = random.below(2) == 0;
    let discs: Vec<_> = (0..7)
        .map(|i| {
            let q = i as f64 / 6.0;
            (sx + (ex - sx) * q * 0.62, sy + (ey - sy) * q * 0.62, 1.42 * aspect / 1.6 * (1.0 - q) + 0.13, at(colors, if light { 0.1 + q * 0.82 } else { 0.86 - q * 0.78 }))
        })
        .collect();
    let back = at(colors, if light { 0.0 } else { 1.0 });
    Box::new(move |x, y| discs.iter().fold(back, |c, (dx, dy, radius, layer)| cover(c, *layer, radius - ((x - dx) * (x - dx) + (y - dy) * (y - dy)).sqrt(), pixel)))
}

/// Punggung bukit berlapis di bawah langit; yang jauh lebih pudar.
fn ridges(random: &mut Random, colors: &[Lab], aspect: f64, pixel: f64) -> Shade {
    let columns = (aspect / pixel).ceil() as usize + 2;
    let (sun_x, sun_y, radius) = (aspect * (0.2 + random.double() * 0.6), 0.2 + random.double() * 0.16, 0.05 + random.double() * 0.04);
    let layers: Vec<(Lab, f64, Vec<f32>)> = (0..6)
        .map(|i| {
            let i = i as f64;
            let (level, height, frequency) = (0.6 + i * 0.095, 0.42 - 0.025 * i, 1.15 + i * 0.3);
            let points: Vec<f64> = (0..512).map(|_| random.double()).collect();
            let edge = (0..columns).map(|c| (level - height * (fractal(&points, c as f64 * pixel * frequency) - 0.3)) as f32).collect();
            (at(colors, 0.7 - i * 0.138), level - height * 0.42, edge)
        })
        .collect();
    let (top, horizon, sun) = (at(colors, 0.5), at(colors, 0.96), at(colors, 1.0));
    Box::new(move |x, y| {
        let mut c = top.mix(horizon, (y / 0.62).clamp(0.0, 1.0).powf(1.1));
        let far = ((x - sun_x) * (x - sun_x) + (y - sun_y) * (y - sun_y)).sqrt();
        c = c.mix(sun, 0.55 * (-(far - radius).max(0.0) * 7.0).exp());
        c = c.mix(Lab { l: (sun.l + 0.03).min(1.0), ..sun }, ((radius - far) / pixel + 0.5).clamp(0.0, 1.0));
        let column = ((x / pixel) as usize).min(columns - 1);
        for (tone, foot, edge) in &layers {
            let shown = ((y - edge[column] as f64) / (pixel * 1.5) + 0.5).clamp(0.0, 1.0);
            // Puncaknya jelas, kakinya tenggelam dalam kabut.
            if shown > 0.0 {
                c = c.mix(tone.mix(horizon, 0.42 * ((y - foot) * 2.4).clamp(0.0, 1.0)), shown);
            }
        }
        c
    })
}
fn fractal(points: &[f64], mut x: f64) -> f64 {
    let (mut sum, mut size) = (0.0, 0.5);
    for _ in 0..6 {
        let i = x as usize;
        let t = x - i as f64;
        let t = t * t * (3.0 - 2.0 * t);
        // Dilipat supaya puncaknya runcing.
        let v = 1.0 - (2.0 * (points[i % 512] * (1.0 - t) + points[(i + 1) % 512] * t) - 1.0).abs();
        sum += size * v * v;
        size *= 0.5;
        x = x * 2.0 + 11.3;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pengacak_sama_dengan_dotnet() {
        // Nilai Random.Next() pertama untuk benih yang sama di .NET.
        assert_eq!([0, 1, 42].map(|s| Random::new(s).raw()), [1_559_595_546, 534_011_718, 1_434_747_710]);
        let mut r = Random::new(7);
        assert!((0..1000).all(|_| (0..3).contains(&r.below(3)) && (0.0..1.0).contains(&r.double())));
    }

    #[test]
    fn resep_tetap_dalam_satu_jangka_waktu() {
        let now = crate::clock::days(2027, 1, 1) * DAY + 13 * 3600 + 59;
        assert_eq!((period(now, WallpaperRotation::Hourly).as_str(), period(now, WallpaperRotation::Daily).as_str(), period(now, WallpaperRotation::Off).as_str()), ("2027010113", "20270101", ""));
        let a = recipe(WallpaperKind::Gradient, -1, 5, 20, "20270101");
        assert_eq!(a, recipe(WallpaperKind::Gradient, -1, 5, 20, "20270101"));
        assert!(a.seed >= 0 && a.seed != recipe(WallpaperKind::Gradient, -1, 5, 20, "20270102").seed);
        assert_eq!(recipe(WallpaperKind::Gradient, 14, 5, 20, ""), Recipe { kind: WallpaperKind::Gradient, palette: 2, seed: 5, grain: 20 });
        let files: Vec<String> = ["c.jpg", "A.jpg", "b.jpg"].map(String::from).to_vec();
        assert_eq!(photo(&files, now, WallpaperRotation::Off).unwrap(), "A.jpg");
        assert_ne!(photo(&files, now, WallpaperRotation::Daily), photo(&files, now + DAY, WallpaperRotation::Daily));
        assert!(photo(&[], now, WallpaperRotation::Off).is_none());
    }

    #[test]
    fn semua_gaya_melukis_gambar_penuh() {
        for kind in [WallpaperKind::Gradient, WallpaperKind::Abstract] {
            for seed in 1..=6 {
                let r = Recipe { kind, palette: seed as usize, seed, grain: 0 };
                let px = paint(&r, 96, 54);
                assert_eq!((px.len(), &px), (96 * 54 * 4, &paint(&r, 96, 54)), "selalu sama");
                assert!(px.chunks_exact(4).all(|p| p[3] == 255));
                let (min, max) = px.chunks_exact(4).fold((255u8, 0u8), |(a, b), p| (a.min(p[1]), b.max(p[1])));
                assert!(max - min > 30, "{kind:?} {seed} datar");
            }
        }
    }

    #[test]
    fn pola_dicerminkan_atau_diberi_jarak() {
        let mut px = [0u8, 0, 0, 255].repeat(8 * 8);
        let tile = [[10, 10, 10, 255], [20, 20, 20, 255], [30, 30, 30, 255], [40, 40, 40, 255]].concat();
        add_pattern(&mut px, 8, &tile, 2, 2);
        let row = |y: usize| (0..6).map(|x| px[(y * 8 + x) * 4]).collect::<Vec<_>>();
        assert_eq!((row(0), row(2)), (vec![10, 20, 20, 10, 10, 20], vec![30, 40, 40, 30, 30, 40]));
        let mut px = [100u8, 100, 100, 255].repeat(16 * 16);
        let glass = [50u8, 50, 50, 128].repeat(25);
        add_pattern(&mut px, 16, &glass, 5, 5);
        assert_eq!((px[0], px[5 * 4], px[8 * 4]), (50 + 49, 100, 99));
    }
}
