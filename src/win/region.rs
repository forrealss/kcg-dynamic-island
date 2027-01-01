//! Kebiasaan menulis angka, uang, dan tanggal. Format wilayah Windows dipakai bila bahasanya sama dengan bahasa tampilan,
//! supaya pilihan pengguna di Windows ikut berlaku.
#[cfg(test)]
use crate::clock;
use crate::{
    core::search::decimal::Style,
    lang,
};
use windows::{
    Win32::Globalization::*,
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
    crate::core::culture::day_text(t, pattern)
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
