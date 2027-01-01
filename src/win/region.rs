//! Kebiasaan menulis angka, uang, dan tanggal. Format wilayah Windows dipakai bila bahasanya sama dengan bahasa tampilan,
//! supaya pilihan pengguna di Windows ikut berlaku.
use crate::{
    clock::{self, DAYS, MONTHS},
    core::search::decimal::Style,
    lang,
};
use windows::{
    Win32::{Foundation::SYSTEMTIME, Globalization::*},
    core::{HSTRING, PCWSTR},
};

/// Nama budayanya; None berarti milik pengguna sendiri, termasuk yang ia ubah di Pengaturan Windows.
fn culture() -> Option<HSTRING> {
    let mut name = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(&mut name) };
    let name = String::from_utf16_lossy(&name[..n.max(1) as usize - 1]).to_lowercase();
    let code = lang::code();
    if name.split('-').next() == Some(code) && !cfg!(test) {
        return None;
    }
    Some(HSTRING::from(match code {
        "id" => "id-ID",
        "ms" => "ms-MY",
        "ru" => "ru-RU",
        "es" => "es-ES",
        _ => "en-US",
    }))
}

fn info(what: u32) -> String {
    let (name, mut text) = (culture(), [0u16; 80]);
    let n = unsafe { GetLocaleInfoEx(name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())), what, Some(&mut text)) };
    String::from_utf16_lossy(&text[..n.max(1) as usize - 1])
}

pub fn numbers() -> Style {
    Style { point: info(LOCALE_SDECIMAL), group: info(LOCALE_STHOUSAND) }
}

/// Kode mata uang di wilayah ini, atau dolar bila tidak dikenal.
pub fn currency() -> String {
    let code: String = info(LOCALE_SINTLSYMBOL).chars().take(3).collect();
    if code.len() == 3 && code != "XDR" { code } else { "USD".into() }
}

/// Tanggal menurut urutan bahasanya; pola Indonesia menjadi kunci terjemahannya, misalnya "d MMM" menjadi "MMM d".
pub fn date(t: i64, pattern: &str) -> String {
    let day = clock::day_of(t);
    let (y, m, d) = clock::date(day);
    let code = lang::code();
    let pattern = if code == "en" && info(LOCALE_SMONTHDAY).starts_with('d') { pattern.to_owned() } else { lang::t(pattern) };
    if code == "id" {
        // Singkatan bulan Windows untuk bahasa Indonesia berbeda dari yang dipakai di seluruh aplikasi.
        let (week, month) = (DAYS[clock::weekday(day)], MONTHS[m as usize - 1]);
        return [("dddd", "\u{1}"), ("ddd", "\u{2}"), ("MMMM", "\u{3}"), ("MMM", "\u{4}"), ("yyyy", "\u{5}"), ("d", "\u{6}")]
            .iter()
            .fold(pattern, |p, (from, to)| p.replace(from, to))
            .replace('\u{1}', week)
            .replace('\u{2}', &week[..3])
            .replace('\u{3}', month)
            .replace('\u{4}', &month[..3])
            .replace('\u{5}', &y.to_string())
            .replace('\u{6}', &d.to_string());
    }
    let (name, mut text) = (culture(), [0u16; 120]);
    let at = SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, ..Default::default() };
    let n = unsafe { GetDateFormatEx(name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())), ENUM_DATE_FORMATS_FLAGS(0), Some(&at), &HSTRING::from(pattern), Some(&mut text), None) };
    String::from_utf16_lossy(&text[..n.max(1) as usize - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kebiasaan_indonesia() {
        assert_eq!(numbers(), Style::new(",", "."));
        assert_eq!(currency(), "IDR");
        let t = clock::days(2027, 1, 1) * clock::DAY + 3600;
        assert_eq!(date(t, "d MMM"), "1 Jan");
        assert_eq!(date(t, "dddd, d MMMM yyyy"), "Jumat, 1 Januari 2027");
        assert_eq!(date(t, "ddd, d MMM"), "Jum, 1 Jan");
    }
}
