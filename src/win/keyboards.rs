//! Bahasa dan susunan papan ketik yang terpasang di Windows.
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Globalization::*,
        UI::{
            Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL},
            WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW, WM_INPUTLANGCHANGEREQUEST},
        },
    },
    core::PCWSTR,
};

#[derive(Clone, PartialEq, Debug)]
pub struct Keyboard {
    pub layout: isize,
    pub name: String,
    /// Dua huruf, misalnya ID atau EN.
    pub short: String,
}

pub fn count() -> usize {
    unsafe { GetKeyboardLayoutList(None) }.max(0) as usize
}
pub fn all() -> Vec<Keyboard> {
    let mut list = [HKL::default(); 32];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut list)) };
    list[..n.clamp(0, 32) as usize].iter().map(|l| describe(l.0 as isize)).collect()
}
/// Bahasa yang sedang dipakai jendela itu; tiap aplikasi bisa berbeda. Jendela terminal tidak melaporkannya.
pub fn current(hwnd: isize) -> Option<Keyboard> {
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(HWND(hwnd as *mut _), None)) }.0 as isize;
    (layout != 0).then(|| describe(layout))
}
pub fn choose(hwnd: isize, layout: isize) {
    let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(layout)) };
}

fn describe(layout: isize) -> Keyboard {
    let language = (layout & 0xFFFF) as u32;
    let mut locale = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(language, Some(&mut locale), 0) };
    let ask = |what: u32| {
        let mut text = [0u16; 128];
        let n = unsafe { GetLocaleInfoEx(PCWSTR(locale.as_ptr()), what, Some(&mut text)) };
        String::from_utf16_lossy(&text[..(n.max(1) - 1) as usize])
    };
    let (name, short) = if n > 0 { (ask(LOCALE_SLOCALIZEDDISPLAYNAME), ask(LOCALE_SISO639LANGNAME).to_uppercase()) } else { Default::default() };
    if name.is_empty() || short.is_empty() { Keyboard { layout, name: format!("0x{language:04X}"), short: "??".into() } } else { Keyboard { layout, name, short: short.chars().take(2).collect() } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_dan_singkatannya() {
        assert_eq!((describe(0x0421_0421).short.as_str(), describe(0x0409_0409).short.as_str()), ("ID", "EN"));
        assert_eq!(describe(0x0421_0421).layout, 0x0421_0421);
    }
}
