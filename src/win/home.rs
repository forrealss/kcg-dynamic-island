//! Negara pilihan pengguna di Windows dan kebiasaannya.
use crate::core::country::{self, Region};
use windows::{
    Win32::Globalization::*,
    core::{BOOL, HSTRING, PCWSTR},
};

/// Kode negara dua huruf, misalnya "ID".
pub fn code() -> String {
    if cfg!(test) {
        return "ID".into();
    }
    let mut text = [0u16; 16];
    let n = unsafe { GetUserDefaultGeoName(&mut text) };
    String::from_utf16_lossy(&text[..n.max(1) as usize - 1]).to_uppercase()
}

fn info(culture: &str, what: u32) -> String {
    let mut text = [0u16; 120];
    let n = unsafe { GetLocaleInfoEx(&HSTRING::from(culture), what, Some(&mut text)) };
    String::from_utf16_lossy(&text[..n.max(1) as usize - 1])
}

/// Budaya utama negara ini: yang bahasanya dikenal KCG Notch, atau yang pertama di daftar Windows.
fn culture(country: &str) -> Option<String> {
    if let Some(known) = country::culture(country) {
        return Some(known);
    }
    struct Search {
        end: String,
        found: Option<String>,
    }
    unsafe extern "system" fn each(name: PCWSTR, _: u32, search: windows::Win32::Foundation::LPARAM) -> BOOL {
        let s = unsafe { &mut *(search.0 as *mut Search) };
        s.found = unsafe { name.to_string() }.ok().filter(|n| n.ends_with(&s.end));
        s.found.is_none().into()
    }
    if country.len() != 2 || !country.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let mut s = Search { end: format!("-{country}"), found: None };
    let _ = unsafe { EnumSystemLocalesEx(Some(each), LOCALE_WINDOWS, windows::Win32::Foundation::LPARAM((&raw mut s) as isize), None) };
    s.found
}

/// Nama negara dalam bahasanya sendiri.
pub fn name(country: &str) -> String {
    culture(country).map(|c| info(&c, LOCALE_SNATIVECOUNTRYNAME)).filter(|n| !n.is_empty()).unwrap_or_else(|| country.into())
}
pub fn region(country: &str) -> Option<Region> {
    let c = culture(country)?;
    Some(Region { symbol: info(&c, LOCALE_SCURRENCY), metric: info(&c, LOCALE_IMEASURE) != "1", sunday: info(&c, LOCALE_IFIRSTDAYOFWEEK) == "6" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "membaca daftar budaya Windows"]
    fn kebiasaan_beberapa_negara() {
        assert_eq!((name("ID"), name("US"), name("ZZ")), ("Indonesia".into(), "United States".into(), "ZZ".into()));
        let us = region("US").unwrap();
        assert_eq!((us.symbol.as_str(), us.metric, us.sunday), ("$", false, true));
        assert!(region("JP").is_some_and(|r| r.metric && !r.symbol.is_empty()) && region("zz").is_none());
    }
}
