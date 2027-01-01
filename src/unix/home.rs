//! Negara pengguna dan kebiasaannya.
use super::locale;
use crate::core::country::Region;
use std::{collections::HashMap, sync::OnceLock};

/// Nama dalam bahasanya sendiri, lambang uang, kode uang, satuan metrik, dan pekan yang dimulai hari Minggu. Dari data Windows.
type Habit = (String, String, String, u8, u8);

fn all() -> &'static HashMap<String, Habit> {
    static ALL: OnceLock<HashMap<String, Habit>> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("tabel/negara.json")).unwrap_or_default())
}

/// Kode negara dua huruf, misalnya "ID".
pub fn code() -> String {
    if cfg!(test) {
        return "ID".into();
    }
    locale::country().filter(|c| all().contains_key(c)).unwrap_or_else(|| "US".into())
}
/// Nama negara dalam bahasanya sendiri.
pub fn name(country: &str) -> String {
    all().get(country).map_or_else(|| country.into(), |c| c.0.clone())
}
pub fn region(country: &str) -> Option<Region> {
    all().get(country).map(|c| Region { symbol: c.1.clone(), metric: c.3 == 1, sunday: c.4 == 1 })
}
/// Kode mata uang negara ini, misalnya "IDR".
pub fn currency(country: &str) -> Option<&'static str> {
    all().get(country).map(|c| c.2.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kebiasaan_beberapa_negara() {
        assert_eq!((name("ID"), name("US"), name("ZZ")), ("Indonesia".into(), "United States".into(), "ZZ".into()));
        let us = region("US").unwrap();
        assert_eq!((us.symbol.as_str(), us.metric, us.sunday), ("$", false, true));
        assert!(region("JP").is_some_and(|r| r.metric && !r.symbol.is_empty()) && region("zz").is_none());
        assert_eq!(currency("ID"), Some("IDR"));
    }
}
