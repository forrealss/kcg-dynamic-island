//! Bahasa tampilan. Teks sumbernya bahasa Indonesia, dan menjadi kunci di berkas terjemahannya.
use crate::settings::AppLanguage;
use std::{collections::HashMap, sync::RwLock};

static MAP: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);
static CODE: RwLock<&'static str> = RwLock::new("id");

/// Bahasa yang punya terjemahan lengkap.
pub const AVAILABLE: [(AppLanguage, &str, &str); 5] = [
    (AppLanguage::Indonesian, "id", "Bahasa Indonesia"),
    (AppLanguage::English, "en", "English"),
    (AppLanguage::Malay, "ms", "Bahasa Melayu"),
    (AppLanguage::Russian, "ru", "Русский"),
    (AppLanguage::Spanish, "es", "Español"),
];

/// Kode bahasa yang dipakai: pilihan pengguna, atau bahasa tampilan Windows. Yang belum didukung menjadi Inggris.
pub fn resolve(wanted: AppLanguage) -> &'static str {
    if let Some(l) = AVAILABLE.iter().find(|l| l.0 == wanted) {
        return l.1;
    }
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut name = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut name), 0) };
    let name = String::from_utf16_lossy(&name[..n.max(0) as usize]).to_lowercase();
    AVAILABLE.iter().find(|l| name.starts_with(l.1)).map_or("en", |l| l.1)
}

fn read(code: &str) -> Option<HashMap<String, String>> {
    let file = match code {
        "en" => include_str!("../aset/bahasa/en.json"),
        "ms" => include_str!("../aset/bahasa/ms.json"),
        "ru" => include_str!("../aset/bahasa/ru.json"),
        "es" => include_str!("../aset/bahasa/es.json"),
        _ => "",
    };
    serde_json::from_str(file).ok()
}
pub fn set(code: &'static str) {
    if let (Ok(mut map), Ok(mut now)) = (MAP.write(), CODE.write()) {
        (*map, *now) = (read(code), code);
    }
}
pub fn code() -> &'static str {
    #[cfg(test)]
    if let Some(own) = OWN.with_borrow(|o| o.as_ref().map(|o| o.0)) {
        return own;
    }
    CODE.read().map_or("id", |c| *c)
}

#[cfg(test)]
thread_local! {
    /// Bahasa untuk satu tes saja; tes lain yang berjalan bersamaan tidak ikut berubah.
    static OWN: std::cell::RefCell<Own> = const { std::cell::RefCell::new(None) };
}
/// Memakai bahasa ini di thread ini sampai hasilnya dilepas.
#[cfg(test)]
pub fn only(code: &'static str) -> Only {
    Only(OWN.replace(Some((code, read(code)))))
}
/// Mengembalikan bahasa sebelumnya saat dilepas.
#[cfg(test)]
pub struct Only(Own);
#[cfg(test)]
type Own = Option<(&'static str, Option<HashMap<String, String>>)>;
#[cfg(test)]
impl Drop for Only {
    fn drop(&mut self) {
        OWN.set(self.0.take());
    }
}

/// Menerjemahkan teks tetap. Teks buatan pengguna tidak boleh lewat sini.
pub fn t(text: &str) -> String {
    #[cfg(test)]
    if let Some(own) = OWN.with_borrow(|o| o.as_ref().map(|o| o.1.as_ref().and_then(|m| m.get(text).cloned()).unwrap_or_else(|| text.to_owned()))) {
        return own;
    }
    MAP.read().ok().and_then(|m| m.as_ref()?.get(text).cloned()).unwrap_or_else(|| text.to_owned())
}

/// Bentuk jamak untuk jumlah ini menurut aturan CLDR.
fn plural(code: &str, n: i64) -> usize {
    match code {
        "en" | "es" => usize::from(n != 1),
        "ru" => match (n % 10, n % 100) {
            (1, h) if h != 11 => 0,
            (2..=4, h) if !(12..=14).contains(&h) => 1,
            _ => 2,
        },
        _ => 0,
    }
}

/// Menerjemahkan pola seperti "{0} menit lagi {1}", lalu mengisinya.
pub fn f(pattern: &str, values: &[&dyn std::fmt::Display]) -> String {
    let values: Vec<String> = values.iter().map(|v| v.to_string()).collect();
    let mut text = t(pattern);
    // Terjemahan dengan beberapa bentuk jamak dipisahkan tanda ini.
    if text.contains('¦') {
        let forms: Vec<&str> = text.split('¦').collect();
        let n = values.iter().find_map(|v| v.parse::<i64>().ok()).unwrap_or(0);
        text = forms[plural(code(), n.abs()).min(forms.len() - 1)].to_owned();
    }
    for (i, v) in values.iter().enumerate() {
        text = text.replace(&format!("{{{i}}}"), v);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jamak_bahasa_rusia() {
        assert_eq!([1, 2, 5, 11, 21, 22, 112].map(|n| plural("ru", n)), [0, 1, 2, 2, 0, 1, 2]);
        assert_eq!([1, 2].map(|n| plural("en", n)), [0, 1]);
    }

    #[test]
    fn berkas_terjemahan_terbaca() {
        for (_, code, _) in &AVAILABLE[1..] {
            let text = std::fs::read_to_string(format!("aset/bahasa/{code}.json")).unwrap();
            let map: HashMap<String, String> = serde_json::from_str(&text).unwrap();
            assert!(map.len() > 500 && map.contains_key("Beranda"), "{code}");
        }
    }
}
