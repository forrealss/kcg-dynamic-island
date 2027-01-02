//! Wallpaper desktopnya.
pub use crate::shared::wallpaper::*;
use super::{
    sys,
    view::{self, inner},
    window,
};
use crate::{
    gfx::{Error, Result},
    theme::{Color, rgb},
};
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_app_kit::*;
use objc2_foundation::*;

type Options = NSDictionary<NSWorkspaceDesktopImageOptionKey, AnyObject>;

fn of(screen: &NSScreen) -> String {
    NSWorkspace::sharedWorkspace().desktopImageURLForScreen(screen).and_then(|u| sys::path(&u)).unwrap_or_default()
}
/// Menjalankan `f` pada setiap layar, di thread utama; layar utama lebih dulu.
fn each<T: Send>(f: impl Fn(&NSScreen) -> T + Send) -> Vec<T> {
    let all = move |mtm: MainThreadMarker| autoreleasepool(|_| NSScreen::screens(mtm).iter().map(|s| f(&s)).collect());
    sys::on_main(all).unwrap_or_default()
}
/// Wallpaper layar utama.
pub fn path() -> String {
    let first = |mtm: MainThreadMarker| autoreleasepool(|_| NSScreen::screens(mtm).iter().next().map(|s| of(&s)));
    sys::on_main(first).flatten().unwrap_or_default()
}
/// Wallpaper di tiap monitor.
pub fn on_monitors() -> Result<Vec<Shown>> {
    let all = each(|s| {
        let (left, top, w, h) = inner(s.frame(), view::scale(), view::tall());
        Shown { id: window::name(window::display(s)), path: of(s), left, top, w, h }
    });
    if all.is_empty() { Err(Error) } else { Ok(all) }
}
/// Memasang gambar; tanpa `monitor` berarti di semua layar sekaligus. Hanya berlaku di ruang yang sedang dipakai.
pub fn set(monitor: Option<&str>, path: &str) -> bool {
    let put = |s: &NSScreen| {
        if monitor.is_some_and(|m| m != window::name(window::display(s))) {
            return true;
        }
        let space = NSWorkspace::sharedWorkspace();
        let options = space.desktopImageOptionsForScreen(s).unwrap_or_else(|| scaled(FILL));
        unsafe { space.setDesktopImageURL_forScreen_options_error(&sys::file(path), s, &options) }.is_ok()
    };
    let all = each(put);
    !all.is_empty() && all.into_iter().all(|ok| ok)
}
/// Cara menempatkan gambarnya; 4 berarti memenuhi layar.
pub const FILL: i32 = 4;
/// Angka Windows untuk cara macOS: 0 di tengah, 2 ditarik, 3 pas, 4 memenuhi layar.
fn number(scaling: NSImageScaling, clipped: bool) -> i32 {
    match scaling {
        NSImageScaling::ScaleNone => 0,
        NSImageScaling::ScaleAxesIndependently => 2,
        _ if clipped => FILL,
        _ => 3,
    }
}
fn scaled(position: i32) -> Retained<Options> {
    let scaling = match position {
        0 | 1 => NSImageScaling::ScaleNone,
        2 => NSImageScaling::ScaleAxesIndependently,
        _ => NSImageScaling::ScaleProportionallyUpOrDown,
    };
    let (way, clip) = (NSNumber::new_usize(scaling.0), NSNumber::new_bool(!matches!(position, 2 | 3)));
    let values: [&AnyObject; 2] = [&way, &clip];
    unsafe { NSDictionary::from_slices(&[NSWorkspaceDesktopImageScalingKey, NSWorkspaceDesktopImageAllowClippingKey], &values) }
}
fn options() -> Option<(i32, Color)> {
    let read = |mtm: MainThreadMarker| {
        autoreleasepool(|_| {
            let all = NSWorkspace::sharedWorkspace().desktopImageOptionsForScreen(&*NSScreen::screens(mtm).iter().next()?)?;
            let value = |key: &NSWorkspaceDesktopImageOptionKey| all.objectForKey(key);
            let number_of = |key| value(key)?.downcast::<NSNumber>().ok();
            unsafe {
                let way = number_of(NSWorkspaceDesktopImageScalingKey).map_or(NSImageScaling::ScaleProportionallyUpOrDown, |n| NSImageScaling(n.unsignedIntegerValue()));
                let clipped = number_of(NSWorkspaceDesktopImageAllowClippingKey).is_none_or(|n| n.boolValue());
                let part = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
                let fill = value(NSWorkspaceDesktopImageFillColorKey).and_then(|c| c.downcast::<NSColor>().ok()).and_then(|c| c.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()));
                Some((number(way, clipped), fill.map_or(rgb(0), |c| rgb(part(c.redComponent()) << 16 | part(c.greenComponent()) << 8 | part(c.blueComponent())))))
            }
        })
    };
    sys::on_main(read).flatten()
}
pub fn position() -> i32 {
    options().map_or(FILL, |o| o.0)
}
pub fn set_position(position: i32) {
    each(move |s| {
        let space = NSWorkspace::sharedWorkspace();
        if let Some(now) = space.desktopImageURLForScreen(s) {
            let _ = unsafe { space.setDesktopImageURL_forScreen_options_error(&now, s, &scaled(position)) };
        }
    });
}
/// Desktopnya sedang mengganti wallpaper sendiri: yang dipilih sebuah folder, bukan gambar.
pub fn managed() -> bool {
    std::path::Path::new(&path()).is_dir()
}
/// Daftar gambar terbaru di Pengaturan Sistem tidak berubah karena KCG Notch, jadi tidak ada yang perlu disimpan.
pub fn recent() -> Vec<String> {
    vec![]
}
pub fn set_recent(_all: &[String]) {}
/// Warna desktop bila tanpa gambar.
pub fn background() -> Color {
    options().map_or(rgb(0), |o| o.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cara_menempatkan_bolak_balik() {
        for position in [0, 2, 3, FILL] {
            let all = scaled(position);
            let value = |key: &NSString| all.objectForKey(key).unwrap().downcast::<NSNumber>().unwrap();
            let (way, clip) = unsafe { (value(NSWorkspaceDesktopImageScalingKey), value(NSWorkspaceDesktopImageAllowClippingKey)) };
            assert_eq!(number(NSImageScaling(way.unsignedIntegerValue()), clip.boolValue()), position);
        }
        assert!(path().is_empty() && !set(None, "/tmp/a.png") && on_monitors().is_err(), "tes tidak menyentuh desktopnya");
    }
}
