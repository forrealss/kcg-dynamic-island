//! Mengolah gambar wallpaper.
use crate::{
    gfx::Picture,
    theme::{Color, rgb},
    win::images,
};

/// Lebar gambarnya. Kecil saja, karena hasilnya memang buram.
const WIDE: u32 = 360;

/// Wallpaper satu monitor.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub id: String,
    pub path: String,
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
}

/// Wallpaper buram untuk monitor seukuran ini. Dipanggil dari thread yang COM-nya sudah disiapkan.
pub fn blurred(path: &str, screen: (i32, i32), blur: i32) -> Option<Picture> {
    let size = small(screen);
    let photo = images::photo(&std::fs::read(path).ok()?, (WIDE as f64 * 2.0, f64::MAX)).ok()?;
    Some(frosted(size, images::cover(&photo, size).ok()?, blur))
}

/// Ukuran gambar buram untuk monitor ini.
pub fn small((w, h): (i32, i32)) -> (u32, u32) {
    (WIDE, (WIDE as i32 * h / w.max(1)).max(1) as u32)
}

pub fn frosted((w, h): (u32, u32), mut pixels: Vec<u8>, blur: i32) -> Picture {
    soft(&mut pixels, w as usize, h as usize, (blur as f32 * 0.16).round_ties_even() as usize);
    Picture { w, h, pixels, id: crate::clock::unix_ms() as u64 ^ 0x5A5A_0000_0000 ^ (blur as u64) << 52 }
}

/// Warna paling terang di bagian atas wallpaper, tempat notch berada.
pub fn tone(p: &Picture) -> Color {
    let top = &p.pixels[..(p.w * p.h / 2 * 4) as usize];
    let most = top.chunks_exact(4).step_by(37).max_by_key(|c| c[0] as u32 + c[1] as u32 * 6 + c[2] as u32 * 3);
    most.map_or(rgb(0), |c| rgb((c[2] as u32) << 16 | (c[1] as u32) << 8 | c[0] as u32))
}

/// Tiga kali rata-rata bergerak, lalu warnanya sedikit dikuatkan supaya tidak kusam setelah diratakan.
pub fn soft(pixels: &mut [u8], w: usize, h: usize, radius: usize) {
    for _ in 0..3 {
        soften(pixels, w, h, radius);
    }
    for p in pixels.chunks_exact_mut(4) {
        let gray = p[0] as f32 * 0.0722 + p[1] as f32 * 0.7152 + p[2] as f32 * 0.2126;
        for c in &mut p[..3] {
            *c = (gray + (*c as f32 - gray) * 1.35).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Rata-rata bergerak mendatar lalu tegak; tiga kali sudah mendekati buram Gauss.
fn soften(px: &mut [u8], w: usize, h: usize, radius: usize) {
    if radius == 0 {
        return;
    }
    let mut line = vec![[0u32; 3]; w.max(h)];
    let mut pass = |count: usize, length: usize, at: &dyn Fn(usize, usize) -> usize| {
        for i in 0..count {
            for (j, l) in line.iter_mut().enumerate().take(length) {
                let p = at(i, j) * 4;
                *l = [px[p] as u32, px[p + 1] as u32, px[p + 2] as u32];
            }
            let pick = |j: isize| line[j.clamp(0, length as isize - 1) as usize];
            let (r, n) = (radius as isize, radius as u32 * 2 + 1);
            let mut sum = [0u32; 3];
            for j in -r..=r {
                (0..3).for_each(|c| sum[c] += pick(j)[c]);
            }
            for j in 0..length as isize {
                let p = at(i, j as usize) * 4;
                (0..3).for_each(|c| px[p + c] = ((sum[c] + n / 2) / n) as u8);
                let (new, old) = (pick(j + r + 1), pick(j - r));
                (0..3).for_each(|c| sum[c] = sum[c] + new[c] - old[c]);
            }
        }
    };
    pass(h, w, &|y, x| y * w + x);
    pass(w, h, &|x, y| y * w + x);
}

#[cfg(test)]
mod tests {
    #[test]
    fn buram_meratakan_tanpa_mengubah_terang_rata_rata() {
        let (w, h) = (40, 20);
        let mut px: Vec<u8> = (0..w * h).flat_map(|i| if i % w < w / 2 { [0, 0, 0, 255] } else { [200, 200, 200, 255] }).collect();
        super::soften(&mut px, w, h, 4);
        let at = |x: usize| px[(10 * w + x) * 4];
        assert!(at(0) < 5 && at(39) > 195 && (80..120).contains(&at(20)), "{} {} {}", at(0), at(20), at(39));
        assert!(px.chunks(4).all(|p| p[3] == 255));
    }
}
