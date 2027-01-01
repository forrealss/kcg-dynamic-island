//! Mengunduh kalender langganan dan menyimpannya di komputer ini.
use crate::{
    core::agenda,
    lang::{f, t},
    win::http::{self, Halt, Server},
};
use std::{
    hash::{BuildHasher, Hasher},
    path::{Path, PathBuf},
};

pub const MOST_BYTES: usize = 20 << 20;

/// Alamat https menjadi servernya dan jalurnya.
pub fn address(text: &str) -> Option<(Server, String)> {
    let rest = text.get(..8).filter(|s| s.eq_ignore_ascii_case("https://")).map(|_| &text[8..])?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (place, path) = (&rest[..end], rest[end..].split('#').next().unwrap_or_default());
    let place = place.rsplit('@').next().unwrap_or_default();
    let (host, port) = match place.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (place, 443),
    };
    if host.is_empty() || host.contains(char::is_whitespace) {
        return None;
    }
    // Spasi dan huruf di luar ASCII diamankan; yang sudah diamankan pemiliknya dibiarkan.
    let path: String = path.bytes().map(|b| if b.is_ascii_graphic() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    Some((Server { host: host.to_lowercase(), port, secure: true }, if path.starts_with('/') { path } else { format!("/{path}") }))
}

pub enum Fetched {
    /// Belum berubah sejak terakhir diambil.
    Same,
    New { text: String, tag: Option<String> },
}

/// Mengambil satu kalender; galatnya sudah berupa kalimat untuk pengguna.
pub fn fetch(to: &Server, path: &str, tag: Option<&str>) -> Result<Fetched, String> {
    let offline = |_| t("Tidak bisa terhubung.");
    let headers = tag.map_or(String::new(), |t| format!("If-None-Match: {t}\r\n"));
    let o = http::open(to, "GET", path, &headers, &[], 30, &Halt::default()).map_err(offline)?;
    match o.status {
        304 => return Ok(Fetched::Same),
        200..300 => {}
        n => return Err(f("Server menjawab {0}. Periksa alamatnya.", &[&n])),
    }
    let (mut all, mut part) = (vec![], vec![0u8; 80 << 10]);
    loop {
        match o.read(&mut part).map_err(offline)? {
            0 => break,
            n => all.extend_from_slice(&part[..n]),
        }
        if all.len() > MOST_BYTES {
            return Err(t("Kalendernya terlalu besar."));
        }
    }
    let text = String::from_utf8_lossy(&all).into_owned();
    if !agenda::looks_valid(&text) {
        return Err(t("Alamat ini tidak berisi kalender iCalendar."));
    }
    Ok(Fetched::New { text, tag: o.header("ETag") })
}

pub fn file(folder: &Path, id: &str) -> PathBuf {
    folder.join("kalender").join(format!("{id}.ics"))
}
/// Ditulis ke berkas sementara dulu, supaya yang lama tetap utuh bila gagal di tengah jalan.
pub fn keep(folder: &Path, id: &str, text: &str) -> Result<(), String> {
    let path = file(folder, id);
    let draft = path.with_extension("tmp");
    std::fs::create_dir_all(folder.join("kalender")).and_then(|()| std::fs::write(&draft, text)).and_then(|()| std::fs::rename(&draft, &path)).map_err(|_| t("Kalender tidak bisa disimpan di komputer ini."))
}
/// Nomor acak untuk kalender baru.
pub fn new_id() -> String {
    let n = std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{:012x}", n & 0xFFFF_FFFF_FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::http::fake;

    #[test]
    fn alamat_langganan() {
        let show = |s: &str| address(s).map(|(s, p)| format!("{}:{}{p}", s.host, s.port));
        assert_eq!(show("https://Contoh.Test/a/b.ics?x=1#y").as_deref(), Some("contoh.test:443/a/b.ics?x=1"));
        assert_eq!(show("HTTPS://contoh.test:8443").as_deref(), Some("contoh.test:8443/"));
        assert_eq!(show("https://contoh.test/a%40b/c d é").as_deref(), Some("contoh.test:443/a%40b/c%20d%20%C3%A9"));
        for bad in ["http://contoh.test/a", "contoh.test", "https://", "ftp://x", "", "https://a b/"] {
            assert!(address(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn hanya_diunduh_bila_berubah() {
        let (server, seen) = fake::serve(|n, _, s| match n {
            0 => fake::answer(s, 200, "ETag: \"satu\"\r\n", "BEGIN:VCALENDAR\r\nEND:VCALENDAR"),
            1 => fake::answer(s, 304, "", ""),
            2 => fake::answer(s, 404, "", "tidak ada"),
            _ => fake::answer(s, 200, "", "<html></html>"),
        });
        let Ok(Fetched::New { text, tag }) = fetch(&server, "/a.ics", None) else { panic!("harus terunduh") };
        assert!(text.starts_with("BEGIN:VCALENDAR") && tag.as_deref() == Some("\"satu\""));
        assert!(matches!(fetch(&server, "/a.ics", tag.as_deref()), Ok(Fetched::Same)));
        assert!(seen.lock().unwrap()[1].0.contains("If-None-Match: \"satu\""));
        assert_eq!(fetch(&server, "/a.ics", None).err().unwrap(), "Server menjawab 404. Periksa alamatnya.");
        assert_eq!(fetch(&server, "/a.ics", None).err().unwrap(), "Alamat ini tidak berisi kalender iCalendar.");
    }

    #[test]
    #[ignore = "butuh internet: kalender hari libur umum di Google"]
    fn kalender_libur_dari_google() {
        use crate::{clock::days, core::country};
        for (code, day) in [("ID", days(2027, 8, 17)), ("US", days(2027, 7, 4))] {
            let (server, path) = address(&country::holidays(code).unwrap()).unwrap();
            let Ok(Fetched::New { text, tag }) = fetch(&server, &path, None) else { panic!("{code}: harus terunduh") };
            let all = agenda::read(&text, "x", day, day + 1);
            println!("{code}: {} bita, tag {tag:?}, {:?}, {:?}", text.len(), agenda::name(&text), all.iter().map(|e| &e.title).collect::<Vec<_>>());
            assert!(all.iter().any(|e| e.all_day));
        }
    }
}
