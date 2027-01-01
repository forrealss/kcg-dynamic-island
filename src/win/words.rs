//! Bahasa dan format wilayah Windows.
use crate::core::culture::Habits;
use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        Globalization::*,
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::{s, w},
};

/// Bahasa tampilannya dalam huruf kecil, misalnya "id-id".
pub fn language() -> String {
    let mut name = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut name), 0) };
    String::from_utf16_lossy(&name[..n.max(0) as usize]).to_lowercase()
}

/// Kode bahasa format wilayahnya, dan kebiasaan menulis tanggal dan angkanya.
pub fn region() -> (String, Habits) {
    let read = |what: u32| {
        let mut text = [0u16; 85];
        let n = unsafe { GetLocaleInfoEx(None, what, Some(&mut text)) };
        String::from_utf16_lossy(&text[..(n.max(1) - 1) as usize])
    };
    let first = |what: u32, other: char| read(what).chars().next().unwrap_or(other);
    let habits = Habits {
        month_first: read(LOCALE_SSHORTDATE).starts_with('M'),
        day_first: read(LOCALE_SMONTHDAY).starts_with('d'),
        group: first(LOCALE_STHOUSAND, '.'),
        decimal: first(LOCALE_SDECIMAL, ','),
        symbol_last: matches!(read(LOCALE_ICURRENCY).as_str(), "1" | "3"),
    };
    (read(LOCALE_SISO639LANGNAME), habits)
}

/// Nama bahasa menurut ICU bawaan Windows, sama dengan yang dipakai versi C#. Pustakanya besar, jadi dilepas lagi.
pub fn language_name(code: &str, shown_in: &str) -> Option<String> {
    type Name = unsafe extern "C" fn(*const u8, *const u8, *mut u16, i32, *mut i32) -> i32;
    let (code, shown_in) = (format!("{code}\0"), format!("{shown_in}\0"));
    let mut name = [0u16; 128];
    let n = unsafe {
        let icu: HMODULE = LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let n = GetProcAddress(icu, s!("uloc_getDisplayName")).map(|p| {
            let p: Name = std::mem::transmute(p);
            let mut status = 0;
            let n = p(code.as_ptr(), shown_in.as_ptr(), name.as_mut_ptr(), name.len() as i32, &mut status);
            if status > 0 { 0 } else { n }
        });
        let _ = FreeLibrary(icu);
        n?
    };
    let name = String::from_utf16_lossy(name.get(..n as usize)?);
    let first = name.chars().next()?;
    Some(first.to_uppercase().chain(name.chars().skip(1)).collect())
}
