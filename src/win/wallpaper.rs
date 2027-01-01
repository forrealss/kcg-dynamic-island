//! Wallpaper yang diburamkan, untuk gaya kaca.
use super::media::decode;
use crate::{
    gfx::Picture,
    theme::{Color, rgb},
};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};

/// Sisi pendek gambarnya. Kecil saja, karena hasilnya memang buram.
const SIDE: u32 = 160;

pub fn path() -> String {
    let mut text = [0u16; 520];
    let _ = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, text.len() as u32, Some(text.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or_default())
}

/// Dipanggil dari thread yang COM-nya sudah disiapkan.
pub fn blurred(path: &str, blur: i32) -> Option<Picture> {
    let (w, h, mut pixels) = decode(&std::fs::read(path).ok()?, SIDE).ok()?;
    let radius = (blur as f32 * 0.14).round() as usize;
    for _ in 0..3 {
        soften(&mut pixels, w as usize, h as usize, radius);
    }
    Some(Picture { w, h, pixels, id: crate::clock::unix_ms() as u64 ^ 0x5A5A_0000_0000 })
}

/// Warna paling terang di bagian atas wallpaper, tempat notch berada.
pub fn tone(p: &Picture) -> Color {
    let top = &p.pixels[..(p.w * p.h / 2 * 4) as usize];
    let most = top.chunks_exact(4).step_by(37).max_by_key(|c| c[0] as u32 + c[1] as u32 * 6 + c[2] as u32 * 3);
    most.map_or(rgb(0), |c| rgb((c[2] as u32) << 16 | (c[1] as u32) << 8 | c[0] as u32))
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
                (0..3).for_each(|c| px[p + c] = (sum[c] / n) as u8);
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
