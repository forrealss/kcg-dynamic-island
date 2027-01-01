//! Wallpaper Windows: membacanya per monitor, memasangnya, dan versi buramnya untuk gaya kaca.
pub use crate::shared::wallpaper::*;
use crate::{
    theme::{Color, rgb},
};
use windows::{
    Win32::{
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
            Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW},
        },
        UI::{
            Shell::{DESKTOP_WALLPAPER_POSITION, DSS_SLIDESHOW, DesktopWallpaper, IDesktopWallpaper},
            WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW},
        },
    },
    core::{HSTRING, PCWSTR, PWSTR, Result, w},
};


pub fn path() -> String {
    let mut text = [0u16; 520];
    let _ = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, text.len() as u32, Some(text.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or_default())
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
            let wide = HSTRING::from(&id);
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
/// Memasang gambar; tanpa `monitor` berarti di semua layar sekaligus. Salah bila Windows menolak, misalnya karena kebijakan perusahaan.
pub fn set(monitor: Option<&str>, path: &str) -> bool {
    let wide = monitor.map(HSTRING::from);
    let to = wide.as_ref().map_or(PCWSTR::null(), |m| PCWSTR(m.as_ptr()));
    desktop().is_ok_and(|w| unsafe { w.SetWallpaper(to, &HSTRING::from(path)) }.is_ok())
}
/// Cara menempatkan gambarnya; 4 berarti memenuhi layar.
pub const FILL: i32 = 4;
pub fn position() -> i32 {
    desktop().and_then(|w| unsafe { w.GetPosition() }).map_or(FILL, |p| p.0)
}
pub fn set_position(position: i32) {
    let _ = desktop().and_then(|w| unsafe { w.SetPosition(DESKTOP_WALLPAPER_POSITION(position)) });
}
/// Windows sedang mengganti wallpaper sendiri: slideshow atau Windows Spotlight.
pub fn managed() -> bool {
    let (mut on, mut size) = (0u32, 4);
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\DesktopSpotlight\Settings");
    let spotlight = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("EnabledState"), RRF_RT_REG_DWORD, None, Some((&raw mut on).cast()), Some(&mut size)) }.is_ok() && on == 1;
    spotlight || desktop().and_then(|w| unsafe { w.GetStatus() }).is_ok_and(|s| s.0 & DSS_SLIDESHOW.0 != 0)
}
const RECENT: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers");
/// Daftar gambar terbaru di Pengaturan Windows. Setiap wallpaper yang dipasang menggeser isinya, jadi perlu ikut disimpan dan dipulihkan.
pub fn recent() -> Vec<String> {
    (0..5)
        .filter_map(|i| {
            let (mut text, mut size) = ([0u16; 1024], 2048);
            let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, RECENT, &HSTRING::from(format!("BackgroundHistoryPath{i}")), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) };
            r.is_ok().then(|| String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]))
        })
        .collect()
}
pub fn set_recent(all: &[String]) {
    for i in 0..5 {
        let name = HSTRING::from(format!("BackgroundHistoryPath{i}"));
        unsafe {
            if let Some(path) = all.get(i) {
                let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
                let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RECENT, &name, REG_SZ.0, Some(wide.as_ptr().cast()), wide.len() as u32 * 2);
            } else {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RECENT, &name);
            }
        }
    }
}
/// Warna desktop bila tanpa gambar.
pub fn background() -> Color {
    let c = desktop().and_then(|w| unsafe { w.GetBackgroundColor() }).map_or(0, |c| c.0);
    rgb((c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF)
}

