//! Wallpaper yang diburamkan, untuk gaya kaca.
use super::media::decode;
use crate::{
    gfx::Picture,
    theme::{Color, rgb},
};
use windows::{
    Win32::{
        System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
        UI::{
            Shell::{DesktopWallpaper, IDesktopWallpaper},
            WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW},
        },
    },
    core::{PCWSTR, PWSTR, Result},
};

/// Sisi pendek gambarnya. Kecil saja, karena hasilnya memang buram.
const SIDE: u32 = 160;

pub fn path() -> String {
    let mut text = [0u16; 520];
    let _ = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, text.len() as u32, Some(text.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or_default())
}

/// Wallpaper satu monitor.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Shown {
    pub id: String,
    pub path: String,
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
}
pub fn desktop() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}
/// Teks dari shell, yang harus dilepas setelah disalin.
pub fn taken(p: PWSTR) -> String {
    let text = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    text
}
/// Wallpaper di tiap monitor. Bisa memakan ratusan milidetik, jadi dipanggil dari thread latar.
pub fn on_monitors() -> Result<Vec<Shown>> {
    let w = desktop()?;
    let mut all = vec![];
    unsafe {
        for i in 0..w.GetMonitorDevicePathCount()? {
            let id = taken(w.GetMonitorDevicePathAt(i)?);
            let wide = windows::core::HSTRING::from(&id);
            // Monitor yang pernah terpasang ikut terdaftar; yang tidak aktif tidak punya ukuran.
            let Ok(r) = w.GetMonitorRECT(PCWSTR(wide.as_ptr())) else { continue };
            if r.right > r.left {
                let path = w.GetWallpaper(PCWSTR(wide.as_ptr())).map(taken).unwrap_or_default();
                all.push(Shown { id, path, left: r.left, top: r.top, w: r.right - r.left, h: r.bottom - r.top });
            }
        }
    }
    Ok(all)
}
/// Warna desktop bila tanpa gambar.
pub fn background() -> Color {
    let c = desktop().and_then(|w| unsafe { w.GetBackgroundColor() }).map_or(0, |c| c.0);
    rgb((c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF)
}

/// Dipanggil dari thread yang COM-nya sudah disiapkan.
pub fn blurred(path: &str, blur: i32) -> Option<Picture> {
    let (w, h, mut pixels) = decode(&std::fs::read(path).ok()?, SIDE).ok()?;
    let radius = (blur as f32 * 0.14).round() as usize;
    soft(&mut pixels, w as usize, h as usize, radius);
    Some(Picture { w, h, pixels, id: crate::clock::unix_ms() as u64 ^ 0x5A5A_0000_0000 })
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
