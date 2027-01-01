//! Kebiasaan setempat menurut kode negara dua huruf.
use crate::settings::{DayOfWeek, PrayerMethod, Settings};

/// Kebiasaan sebuah negara seperti yang dicatat Windows.
pub struct Region {
    pub symbol: String,
    pub metric: bool,
    /// Pekannya mulai hari Minggu.
    pub sunday: bool,
}

/// Nama kalender hari libur umum di Google; dua huruf pertamanya bahasa utama negara itu.
const HOLIDAYS: [(&str, &str); 25] = [
    ("ID", "id.indonesian"),
    ("MY", "ms.malaysia"),
    ("SG", "en.singapore"),
    ("US", "en.usa"),
    ("GB", "en.uk"),
    ("AU", "en.australian"),
    ("CA", "en.canadian"),
    ("IN", "en.indian"),
    ("PH", "en.philippines"),
    ("ES", "es.spain"),
    ("MX", "es.mexican"),
    ("AR", "es.ar"),
    ("CO", "es.co"),
    ("CL", "es.cl"),
    ("BR", "pt.brazilian"),
    ("PT", "pt.portuguese"),
    ("TR", "tr.turkish"),
    ("PL", "pl.polish"),
    ("RU", "ru.russian"),
    ("KZ", "ru.kz"),
    ("BY", "ru.by"),
    ("EG", "ar.eg"),
    ("SA", "ar.sa"),
    ("AE", "ar.ae"),
    ("MA", "ar.ma"),
];

fn calendar(country: &str) -> Option<&'static str> {
    HOLIDAYS.iter().find(|h| h.0 == country).map(|h| h.1)
}
/// Nama budaya utama negara ini, misalnya "id-ID".
pub fn culture(country: &str) -> Option<String> {
    calendar(country).map(|name| format!("{}-{country}", &name[..2]))
}
/// Alamat kalender hari libur negara ini; None bila belum tersedia.
pub fn holidays(country: &str) -> Option<String> {
    calendar(country).map(|name| format!("https://calendar.google.com/calendar/ical/{name}%23holiday%40group.v.calendar.google.com/public/basic.ics"))
}

/// Metode perhitungan waktu salat yang lazim di negara ini.
pub fn prayer(country: &str) -> PrayerMethod {
    match country {
        "ID" => PrayerMethod::Kemenag,
        "MY" | "BN" => PrayerMethod::Jakim,
        "SG" => PrayerMethod::Muis,
        "TR" => PrayerMethod::Turkey,
        "US" | "CA" => PrayerMethod::NorthAmerica,
        "PK" | "IN" | "BD" | "AF" => PrayerMethod::Karachi,
        "SA" | "AE" | "QA" | "KW" | "BH" | "OM" | "YE" => PrayerMethod::UmmAlQura,
        "EG" | "SD" | "LY" | "SY" | "LB" => PrayerMethod::Egypt,
        _ => PrayerMethod::MuslimWorldLeague,
    }
}

/// Nilai awal untuk pemasangan baru. Semuanya bisa diganti di Pengaturan.
pub fn apply(s: &mut Settings, country: &str, r: &Region) {
    // Tanda arah tulisan tidak ikut disimpan.
    let symbol: String = r.symbol.chars().filter(|c| !matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}')).collect();
    let symbol = symbol.trim();
    if (1..=5).contains(&symbol.chars().count()) {
        s.currency = symbol.into();
    }
    s.fahrenheit = !r.metric && country == "US";
    s.prayer_method = prayer(country);
    // Data Windows bisa menyebut Minggu untuk Indonesia, padahal kalender di sini umumnya mulai Senin.
    s.week_start = if country != "ID" && r.sunday { DayOfWeek::Sunday } else { DayOfWeek::Monday };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kalender_libur_negara() {
        assert_eq!(culture("ID").as_deref(), Some("id-ID"));
        assert_eq!(holidays("ID").as_deref(), Some("https://calendar.google.com/calendar/ical/id.indonesian%23holiday%40group.v.calendar.google.com/public/basic.ics"));
        assert!(holidays("ZZ").is_none() && holidays("").is_none() && culture("").is_none());
    }

    #[test]
    fn nilai_awal_mengikuti_negaranya() {
        let of = |country: &str, symbol: &str, metric, sunday| {
            let mut s = Settings::default();
            apply(&mut s, country, &Region { symbol: symbol.into(), metric, sunday });
            (s.currency, s.fahrenheit, s.prayer_method, s.week_start)
        };
        assert_eq!(of("ID", "Rp", true, true), ("Rp".into(), false, PrayerMethod::Kemenag, DayOfWeek::Monday));
        assert_eq!(of("US", "$", false, true), ("$".into(), true, PrayerMethod::NorthAmerica, DayOfWeek::Sunday));
        assert_eq!(of("EG", "ج.م.\u{200F}", true, false), ("ج.م.".into(), false, PrayerMethod::Egypt, DayOfWeek::Monday));
        assert_eq!(of("JP", "", true, true).0, "Rp", "tanpa simbol yang wajar, bawaannya dipakai");
    }
}
