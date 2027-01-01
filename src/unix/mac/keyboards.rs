//! Susunan papan ketik yang terpasang.
pub use crate::shared::keyboards::*;
use super::sys;
use objc2::rc::autoreleasepool;
use objc2_core_foundation::*;
use std::{ffi::c_void, ptr::NonNull};

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyInputSourceCategory: &'static CFString;
    static kTISCategoryKeyboardInputSource: &'static CFString;
    static kTISPropertyInputSourceIsSelectCapable: &'static CFString;
    static kTISPropertyInputSourceID: &'static CFString;
    static kTISPropertyInputSourceLanguages: &'static CFString;
    static kTISPropertyLocalizedName: &'static CFString;
    fn TISCreateInputSourceList(like: *const CFDictionary, all: u8) -> Option<NonNull<CFArray<CFType>>>;
    fn TISCopyCurrentKeyboardInputSource() -> Option<NonNull<CFType>>;
    fn TISGetInputSourceProperty(source: &CFType, key: &CFString) -> *const c_void;
    fn TISSelectInputSource(source: &CFType) -> i32;
}

/// Nomor tetap untuk pengenal susunannya, misalnya "com.apple.keylayout.ABC".
fn number(id: &str) -> isize {
    (id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)) >> 1 | 1) as isize
}
fn short(language: &str) -> String {
    language.split('-').next().unwrap_or_default().chars().take(2).collect::<String>().to_uppercase()
}
fn describe(source: &CFType) -> Option<Keyboard> {
    unsafe {
        let text = |key: &CFString| TISGetInputSourceProperty(source, key).cast::<CFString>().as_ref().map(ToString::to_string);
        let languages = TISGetInputSourceProperty(source, kTISPropertyInputSourceLanguages).cast::<CFArray<CFString>>().as_ref();
        let first = languages.and_then(|l| l.iter().next()).map_or_else(String::new, |l| l.to_string());
        Some(Keyboard { layout: number(&text(kTISPropertyInputSourceID)?), name: text(kTISPropertyLocalizedName)?, short: if first.is_empty() { "??".into() } else { short(&first) } })
    }
}
/// Layanan papan ketik hanya boleh dipanggil dari thread utama.
fn each<T: Send>(f: impl Fn(&CFType) -> Option<T> + Send) -> Vec<T> {
    let all = move |_| {
        autoreleasepool(|_| unsafe {
            let Some(yes) = kCFBooleanTrue else { return vec![] };
            let like = CFDictionary::<CFString, CFType>::from_slices(&[kTISPropertyInputSourceCategory, kTISPropertyInputSourceIsSelectCapable], &[kTISCategoryKeyboardInputSource.as_ref(), yes.as_ref()]);
            let Some(all) = TISCreateInputSourceList(CFRetained::as_ptr(&like).as_ptr().cast(), 0).map(|a| CFRetained::from_raw(a)) else { return vec![] };
            all.iter().filter_map(|s| f(&s)).collect()
        })
    };
    sys::on_main(all).unwrap_or_default()
}
pub fn count() -> usize {
    each(|_| Some(())).len()
}
pub fn all() -> Vec<Keyboard> {
    each(describe)
}
/// Di macOS susunannya sama untuk semua aplikasi.
pub fn current(_window: isize) -> Option<Keyboard> {
    sys::on_main(|_| autoreleasepool(|_| unsafe { TISCopyCurrentKeyboardInputSource().and_then(|s| describe(&CFRetained::from_raw(s))) })).flatten()
}
pub fn choose(_window: isize, layout: isize) {
    each(move |s| {
        if describe(s).is_some_and(|k| k.layout == layout) {
            unsafe { TISSelectInputSource(s) };
        }
        None::<()>
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nomor_dan_singkatannya() {
        assert!(number("com.apple.keylayout.ABC") > 0 && number("a") != number("b"));
        assert_eq!((short("id"), short("zh-Hans"), short("")), ("ID".into(), "ZH".into(), String::new()));
    }
}
