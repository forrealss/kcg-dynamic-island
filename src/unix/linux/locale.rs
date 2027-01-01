//! Bahasa dan wilayah pengguna.
use super::desktop;
use std::{env, ffi::CStr, fs, path::Path, sync::OnceLock};

fn chosen(names: &[&str]) -> String {
    names.iter().filter_map(|n| env::var(n).ok()).find(|v| !v.is_empty()).unwrap_or_default()
}
/// "id_ID.UTF-8" menjadi "id-ID"; None untuk "C" dan "POSIX".
fn tag(text: &str) -> Option<String> {
    let mut parts = text.split(['.', '@']).next()?.trim().split(['_', '-']);
    let letters = |t: &&str| t.bytes().all(|b| b.is_ascii_alphabetic());
    let language = parts.next().filter(letters).filter(|l| (2..=3).contains(&l.len()))?.to_lowercase();
    let region = parts.find(|r| r.len() == 2 && letters(r));
    Some(region.map_or_else(|| language.clone(), |r| format!("{language}-{}", r.to_uppercase())))
}

/// Bahasa tampilannya, misalnya "id-ID".
pub fn display() -> String {
    // Tanpa bahasa sama sekali, LANGUAGE juga tidak berlaku.
    let Some(main) = tag(&chosen(&["LC_ALL", "LC_MESSAGES", "LANG"])) else { return "en".into() };
    env::var("LANGUAGE").ok().and_then(|l| tag(l.split(':').next()?)).unwrap_or(main)
}
/// Bahasa format tanggal dan angkanya, misalnya "id-ID".
pub fn format() -> String {
    tag(&chosen(&["LC_ALL", "LC_TIME", "LANG"])).unwrap_or_else(display)
}

/// Kode negaranya, misalnya "ID".
pub fn country() -> Option<String> {
    static FOUND: OnceLock<Option<String>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let format = format();
            let (language, region) = format.split_once('-').unwrap_or((&format, ""));
            // Bahasa desktop Linux sering dibiarkan en_US, jadi yang itu tidak berkata apa-apa tentang negaranya.
            let general = region.is_empty() || (language, region) == ("en", "US");
            let own = || Some(region.to_owned()).filter(|r| !r.is_empty());
            if general { zone().and_then(|z| by_zone(&z)).or_else(own) } else { own() }
        })
        .clone()
}
const ZONES: &str = "/usr/share/zoneinfo";

/// Zona waktunya, misalnya "Asia/Jakarta".
fn zone() -> Option<String> {
    let after = |p: &Path| p.to_string_lossy().split_once("zoneinfo/").map(|z| z.1.trim_start_matches("posix/").trim_start_matches("right/").to_owned());
    let own = env::var("TZ").ok().map(|t| t.trim_start_matches(':').to_owned()).filter(|t| t.contains('/') && !t.starts_with('/'));
    own.or_else(|| after(&fs::read_link("/etc/localtime").ok()?)).or_else(|| fs::read_to_string("/etc/timezone").ok().map(|t| t.trim().to_owned()))
}
fn by_zone(zone: &str) -> Option<String> {
    let table = fs::read_to_string(format!("{ZONES}/zone.tab")).ok()?;
    // Nama lama seperti Asia/Calcutta menunjuk ke nama barunya.
    let real = || fs::canonicalize(format!("{ZONES}/{zone}")).ok()?.strip_prefix(ZONES).ok().map(|p| p.to_string_lossy().into_owned());
    in_table(&table, zone).or_else(|| in_table(&table, &real()?))
}
fn in_table(table: &str, zone: &str) -> Option<String> {
    let rows = table.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect::<Vec<_>>());
    rows.into_iter().find(|r| r.get(2) == Some(&zone)).map(|r| r[0].to_owned())
}

/// Jamnya ditulis 12 jam.
pub fn half_day() -> bool {
    let chosen = match desktop::now() {
        desktop::Gnome => desktop::setting("org.gnome.desktop.interface", "clock-format").map(|v| v == "12h"),
        desktop::Cinnamon => desktop::setting("org.cinnamon.desktop.interface", "clock-use-24h").map(|v| v == "false"),
        _ => None,
    };
    chosen.unwrap_or_else(|| is_half(&pattern()))
}
/// Pola jam menurut LC_TIME, misalnya "%I:%M:%S %p".
fn pattern() -> String {
    unsafe {
        let l = libc::newlocale(libc::LC_TIME_MASK, c"".as_ptr(), std::ptr::null_mut());
        if l.is_null() {
            return String::new();
        }
        let text = CStr::from_ptr(libc::nl_langinfo_l(libc::T_FMT, l)).to_string_lossy().into_owned();
        libc::freelocale(l);
        text
    }
}
fn is_half(pattern: &str) -> bool {
    ["%r", "%I", "%l", "%p"].iter().any(|p| pattern.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_bahasa_dari_variabelnya() {
        assert_eq!([tag("id_ID.UTF-8"), tag("en_US"), tag("sr_RS@latin"), tag("es")], ["id-ID", "en-US", "sr-RS", "es"].map(|t| Some(t.into())));
        assert_eq!([tag("C"), tag("C.UTF-8"), tag("POSIX"), tag("")], [None, None, None, None]);
    }

    #[test]
    fn negara_dari_zona_waktu() {
        let table = "# komentar\nID\t-0610+10648\tAsia/Jakarta\tJava\nUS\t+404251-0740023\tAmerica/New_York\n";
        assert_eq!(in_table(table, "Asia/Jakarta").as_deref(), Some("ID"));
        assert_eq!(in_table(table, "Asia/Batavia"), None);
    }

    #[test]
    fn pola_jam() {
        assert!(is_half("%r") && is_half("%I:%M:%S %p") && !is_half("%T") && !is_half("%H.%M.%S"));
    }
}
