//! Bahasa tampilan. Teks sumbernya bahasa Indonesia, dan menjadi kunci di berkas terjemahannya.
use crate::settings::AppLanguage;
use std::collections::HashMap;

/// Kode bahasa dan terjemahannya; kosong untuk bahasa Indonesia.
type State = (&'static str, Option<HashMap<String, String>>);

#[cfg(not(test))]
static STATE: std::sync::RwLock<State> = std::sync::RwLock::new(("id", None));
#[cfg(not(test))]
fn with<T>(f: impl FnOnce(&State) -> T) -> T {
    f(&STATE.read().unwrap_or_else(|e| e.into_inner()))
}
#[cfg(not(test))]
fn put(s: State) {
    *STATE.write().unwrap_or_else(|e| e.into_inner()) = s;
}
// Tes berjalan bersamaan, jadi setiap tes punya bahasanya sendiri.
#[cfg(test)]
thread_local! {
    static STATE: std::cell::RefCell<State> = const { std::cell::RefCell::new(("id", None)) };
}
#[cfg(test)]
fn with<T>(f: impl FnOnce(&State) -> T) -> T {
    STATE.with_borrow(f)
}
#[cfg(test)]
fn put(s: State) {
    STATE.set(s);
}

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

pub fn set(code: &'static str) {
    let file = match code {
        "en" => include_str!("../aset/bahasa/en.json"),
        "ms" => include_str!("../aset/bahasa/ms.json"),
        "ru" => include_str!("../aset/bahasa/ru.json"),
        "es" => include_str!("../aset/bahasa/es.json"),
        _ => "",
    };
    put((code, serde_json::from_str(file).ok()));
}
pub fn code() -> &'static str {
    with(|s| s.0)
}

/// Memakai bahasa ini di thread ini sampai hasilnya dilepas.
#[cfg(test)]
pub fn only(code: &'static str) -> Only {
    let before = STATE.replace(("id", None));
    set(code);
    Only(Some(before))
}
/// Mengembalikan bahasa sebelumnya saat dilepas.
#[cfg(test)]
pub struct Only(Option<State>);
#[cfg(test)]
impl Drop for Only {
    fn drop(&mut self) {
        if let Some(s) = self.0.take() {
            STATE.set(s);
        }
    }
}

/// Menerjemahkan teks tetap. Teks buatan pengguna tidak boleh lewat sini.
pub fn t(text: &str) -> String {
    with(|s| s.1.as_ref().and_then(|m| m.get(text).cloned())).unwrap_or_else(|| text.to_owned())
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

/// Teks tampilan untuk di tengah kalimat, dengan huruf pertama kecil.
pub fn inline(text: &str) -> String {
    let mut c = text.chars();
    match (c.next(), c.clone().next()) {
        (Some(a), Some(b)) if !b.is_uppercase() => a.to_lowercase().chain(c).collect(),
        _ => text.to_owned(),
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

    /// Teks dalam tanda kutip sesudah `t(`, `f(`, atau `tr(` di sebuah berkas kode.
    fn texts(code: &str) -> Vec<String> {
        let code = code.split("#[cfg(test)]\nmod tests").next().unwrap_or_default();
        let mut all = vec![];
        for call in ["t(\"", "f(\"", "tr(\""] {
            for (at, _) in code.match_indices(call) {
                if code[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || "_.!".contains(c)) {
                    continue;
                }
                let mut out = String::new();
                let mut rest = code[at + call.len()..].chars();
                while let Some(c) = rest.next() {
                    match c {
                        '"' => break,
                        '\\' => match rest.next() {
                            Some('n') => out.push('\n'),
                            Some(c) => out.push(c),
                            None => break,
                        },
                        c => out.push(c),
                    }
                }
                all.push(out);
            }
        }
        all
    }
    fn sources(folder: &std::path::Path, all: &mut Vec<String>) {
        for e in std::fs::read_dir(folder).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                sources(&path, all);
            } else if path.extension().is_some_and(|e| e == "rs") && path.file_name().is_some_and(|n| n != "tests.rs") {
                all.extend(texts(&std::fs::read_to_string(&path).unwrap()));
            }
        }
    }

    #[test]
    fn semua_teks_punya_terjemahan() {
        let mut all = vec![];
        sources(std::path::Path::new("src"), &mut all);
        assert!(all.len() > 600, "{}", all.len());
        for (_, code, _) in &AVAILABLE[1..] {
            let map: HashMap<String, String> = serde_json::from_str(&std::fs::read_to_string(format!("aset/bahasa/{code}.json")).unwrap()).unwrap();
            let missing: Vec<&String> = all.iter().filter(|t| t.chars().filter(|c| c.is_ascii_alphabetic()).count() > 1 && !map.contains_key(*t)).collect();
            assert!(missing.is_empty(), "{code}: {missing:?}");
        }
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
