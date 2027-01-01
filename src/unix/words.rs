//! Bahasa dan format wilayah komputer ini.
use super::locale;
use crate::core::culture::Habits;
use std::{collections::HashMap, sync::OnceLock};

/// Bahasa tampilannya dalam huruf kecil, misalnya "id-id".
pub fn language() -> String {
    locale::display().to_lowercase()
}

/// Kode bahasa format wilayahnya, dan kebiasaan menulis tanggal dan angkanya.
pub fn region() -> (String, Habits) {
    let code = locale::format().split('-').next().unwrap_or_default().to_lowercase();
    let habits = Habits::of(&code);
    (code, habits)
}

/// Nama bahasa di luar daftar pilihan terjemahan; isinya dari ICU, sama dengan yang dipakai di Windows.
pub fn language_name(code: &str, shown_in: &str) -> Option<String> {
    static NAMES: OnceLock<HashMap<String, [String; 5]>> = OnceLock::new();
    let names = NAMES.get_or_init(|| serde_json::from_str(include_str!("tabel/nama-bahasa.json")).unwrap_or_default());
    let at = ["id", "ms", "en", "ru", "es"].iter().position(|l| *l == shown_in).unwrap_or(2);
    names.get(code).or_else(|| names.get(code.split('-').next()?)).map(|n| n[at].clone()).filter(|n| !n.is_empty())
}
