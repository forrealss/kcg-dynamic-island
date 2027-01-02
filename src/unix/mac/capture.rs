//! Menangkap layar, dan membaca tulisannya.
pub use crate::shared::capture::*;
use super::{
    bits,
    sys::ns,
    view::{self, desk},
    window,
};
use crate::win::program;
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_app_kit::{NSBitmapImageRep, NSWindowSharingType};
use objc2_core_graphics::{CGDisplayBounds, CGError, CGGetActiveDisplayList, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSLocale};
use objc2_quartz_core::CATransaction;
use objc2_vision::*;
use std::{fs, os::unix::fs::DirBuilderExt};

/// Semua layar yang menyala, yang utama lebih dulu: letak dan ukurannya dalam piksel.
fn displays() -> Vec<Area> {
    let (mut ids, mut n) = ([0u32; 16], 0);
    if unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) } != CGError::Success {
        return vec![];
    }
    let k = view::scale();
    let px = |v: f64| (v * k).round() as i32;
    ids[..n as usize].iter().map(|id| CGDisplayBounds(*id)).map(|r| Area { left: px(r.origin.x), top: px(r.origin.y), w: px(r.size.width), h: px(r.size.height) }).collect()
}
/// Menaruh gambar sebuah layar ke dalam gambar semuanya.
fn place(to: &mut Shot, px: &[u8], at: Area) {
    let (wide, line) = (to.area.w as usize * 4, at.w as usize * 4);
    let from = (at.left - to.area.left) as usize * 4;
    for (y, row) in px.chunks_exact(line).enumerate() {
        let start = ((at.top - to.area.top) as usize + y) * wide + from;
        to.pixels[start..start + line].copy_from_slice(row);
    }
}
/// None bila sistemnya menolak, misalnya karena izin perekaman layar belum diberikan. Dipanggil dari thread latar.
pub fn grab() -> Option<Shot> {
    // Permintaan izinnya hanya muncul sekali; sesudah diizinkan, KCG Notch harus dijalankan ulang.
    if cfg!(test) || !CGPreflightScreenCaptureAccess() && !CGRequestScreenCaptureAccess() {
        return None;
    }
    let all = displays();
    let area = all.iter().fold(Area::default(), |a, d| a.with(*d));
    if area.w <= 0 || area.h <= 0 {
        return None;
    }
    // Gambarnya sempat ada di disk, di folder yang hanya bisa dibuka pengguna ini, dan langsung dihapus.
    let folder = std::env::temp_dir().join(format!("kcgnotch-layar-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::DirBuilder::new().mode(0o700).create(&folder).ok()?;
    let files: Vec<String> = (0..all.len()).map(|i| folder.join(format!("{i}.tiff")).to_string_lossy().into_owned()).collect();
    // Satu berkas untuk tiap layar, dengan urutan yang sama; TIFF tidak perlu dimampatkan dulu.
    let args: Vec<&str> = ["-x", "-t", "tiff"].into_iter().chain(files.iter().map(String::as_str)).collect();
    let ok = program::run("screencapture", &args);
    let images: Vec<Option<Vec<u8>>> = files.iter().map(|f| fs::read(f).ok().filter(|_| ok)).collect();
    let _ = fs::remove_dir_all(&folder);
    let mut shot = Shot { area, pixels: vec![0; area.w as usize * area.h as usize * 4] };
    let mut any = false;
    for (at, bytes) in all.iter().zip(images) {
        let Some(px) = bytes.and_then(|b| decoded(&b, (at.w as usize, at.h as usize))) else { continue };
        place(&mut shot, &px, *at);
        any = true;
    }
    any.then_some(shot)
}
fn decoded(bytes: &[u8], size: (usize, usize)) -> Option<Vec<u8>> {
    autoreleasepool(|_| bits::pixels(&*NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(bytes))?.CGImage()?, size))
}
/// Jendela ini tidak ikut terlihat di tangkapan layar. Sejak macOS 15 larangan resminya tidak lagi dipatuhi, jadi selama itu
/// jendelanya juga dibuat tembus pandang.
pub fn hide(window: isize, hidden: bool) {
    if let Some(w) = desk().and_then(|d| d.window(window)) {
        autoreleasepool(|_| {
            w.setSharingType(if hidden { NSWindowSharingType::None } else { NSWindowSharingType::ReadOnly });
            w.setAlphaValue(if hidden { 0.0 } else { 1.0 });
        });
        CATransaction::flush();
    }
}
/// Jendela aplikasi lain yang terlihat, dari yang paling depan.
pub fn windows() -> Vec<Area> {
    let own = std::process::id() as i32;
    let of = |w: window::Seen| Area { left: w.at[0], top: w.at[1], w: w.at[2] - w.at[0], h: w.at[3] - w.at[1] };
    window::seen().into_iter().filter(|w| w.layer == 0 && w.pid != own).map(of).filter(|a| a.w > 40 && a.h > 20).collect()
}
/// Pengenal teks selalu ada di macOS.
pub fn no_reader() -> bool {
    false
}
/// Sisi terpanjang gambar yang bisa dibaca.
pub fn longest() -> u32 {
    10_000
}
/// Membaca tulisan di gambar; dipanggil dari thread latar.
pub fn read_text((w, h): (u32, u32), pixels: &[u8]) -> Result<String, String> {
    if cfg!(test) {
        return Err(String::new());
    }
    autoreleasepool(|_| {
        let (image, _) = bits::image((w as usize, h as usize), pixels, false).ok_or("gambarnya kosong")?;
        let ask = VNRecognizeTextRequest::new();
        ask.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        ask.setUsesLanguageCorrection(true);
        languages(&ask);
        let reader = unsafe { VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), &image, &NSDictionary::new()) };
        let request: &VNRequest = &ask;
        reader.performRequests_error(&NSArray::from_slice(&[request])).map_err(|e| e.localizedDescription().to_string())?;
        let lines = ask.results().iter().flat_map(|all| all.iter()).filter_map(|l| l.topCandidates(1).iter().next().map(|t| t.string().to_string())).collect::<Vec<_>>();
        Ok(lines.join("\n"))
    })
}
/// Bahasa pengguna lebih dulu. Hanya yang dikenal versi ini yang boleh diminta; selebihnya dikenali sendiri bila bisa.
fn languages(ask: &VNRecognizeTextRequest) {
    if objc2::available!(macos = 13.0) {
        ask.setAutomaticallyDetectsLanguage(true);
    }
    if objc2::available!(macos = 12.0) {
        let Ok(known) = (unsafe { ask.supportedRecognitionLanguagesAndReturnError() }) else { return };
        let known: Vec<String> = known.iter().map(|l| l.to_string()).collect();
        let wanted: Vec<String> = NSLocale::preferredLanguages().iter().map(|l| l.to_string()).collect();
        let chosen: Vec<_> = spoken(&wanted, &known).iter().map(|l| ns(l)).collect();
        if !chosen.is_empty() {
            ask.setRecognitionLanguages(&NSArray::from_retained_slice(&chosen));
        }
    }
}
/// Dari bahasa pilihan pengguna, yang dikenal; "id-ID" cocok dengan "id". Inggris selalu ikut.
fn spoken(wanted: &[String], known: &[String]) -> Vec<String> {
    let first = |l: &str| l.split('-').next().unwrap_or_default().to_lowercase();
    let mut all: Vec<String> = vec![];
    for w in wanted.iter().map(String::as_str).chain(["en-US"]) {
        let found = known.iter().find(|k| k.eq_ignore_ascii_case(w)).or_else(|| known.iter().find(|k| first(k) == first(w)));
        if let Some(k) = found.filter(|k| !all.contains(k)) {
            all.push(k.clone());
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layar_disusun_jadi_satu() {
        // Layar kedua di kiri, sedikit lebih rendah.
        let (a, b) = (Area { left: 0, top: 0, w: 2, h: 2 }, Area { left: -1, top: 1, w: 1, h: 2 });
        let area = a.with(b);
        let mut shot = Shot { area, pixels: vec![0; area.w as usize * area.h as usize * 4] };
        place(&mut shot, &[1; 16], a);
        place(&mut shot, &[2; 8], b);
        assert_eq!(shot.pixels.chunks(4).map(|p| p[0]).collect::<Vec<_>>(), [0, 1, 1, 2, 1, 1, 2, 0, 0]);
    }

    #[test]
    fn bahasa_yang_dikenal() {
        let all = |l: &[&str]| l.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>();
        let known = all(&["en-US", "fr-FR", "zh-Hans", "id-ID"]);
        assert_eq!(spoken(&all(&["id-ID", "zh-Hans-CN", "en-GB"]), &known), ["id-ID", "zh-Hans", "en-US"]);
        assert_eq!(spoken(&all(&["su"]), &known), ["en-US"]);
    }
}
