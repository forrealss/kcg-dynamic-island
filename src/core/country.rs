//! Kebiasaan setempat menurut kode negara dua huruf.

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

/// Nama budaya negara ini, misalnya "id-ID", dan alamat kalender hari liburnya; None bila belum tersedia.
pub fn holidays(country: &str) -> Option<(String, String)> {
    let name = HOLIDAYS.iter().find(|h| h.0 == country)?.1;
    Some((format!("{}-{country}", &name[..2]), format!("https://calendar.google.com/calendar/ical/{name}%23holiday%40group.v.calendar.google.com/public/basic.ics")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kalender_libur_negara() {
        let (culture, url) = holidays("ID").unwrap();
        assert_eq!((culture.as_str(), url.as_str()), ("id-ID", "https://calendar.google.com/calendar/ical/id.indonesian%23holiday%40group.v.calendar.google.com/public/basic.ics"));
        assert!(holidays("ZZ").is_none() && holidays("").is_none());
    }
}
