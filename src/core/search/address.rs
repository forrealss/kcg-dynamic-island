//! Mengenali alamat situs yang diketik langsung, misalnya "github.com/hanz".

/// Akhiran umum saja, supaya nama berkas seperti "laporan.pdf" tetap dicari sebagai berkas.
const ENDINGS: &str = "com net org id io dev app co me ai gov edu info xyz tv gg my sg uk ru es us de fr jp kr cn in au nz ca br eu online site store blog cloud tech link page to";

/// Bagian nama situs: huruf, angka, dan tanda hubung yang tidak di ujungnya.
fn is_label(text: &str) -> bool {
    !text.is_empty() && !text.starts_with('-') && !text.ends_with('-') && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Huruf di luar yang boleh tertulis di alamat menjadi %XX.
fn escape(path: &str) -> String {
    path.bytes().map(|b| if b.is_ascii_graphic() && !b"\"<>\\^`{|}".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Alamat lengkapnya; None bila yang diketik bukan alamat.
pub fn read(text: &str) -> Option<String> {
    let text = text.trim();
    let low = text.to_ascii_lowercase();
    let scheme = ["https://", "http://"].into_iter().find(|s| low.starts_with(s));
    let from = scheme.map_or(0, str::len);
    let to = low[from..].find(['/', '?', '#']).map_or(low.len(), |i| from + i);
    // Nama situsnya huruf kecil; jalur sesudahnya dibiarkan apa adanya.
    let (host, path) = (&low[from..to], &text[to..]);
    let (name, port) = host.split_once(':').map_or((host, None), |(n, p)| (n, Some(p)));
    let (front, end) = name.rsplit_once('.')?;
    let shaped = end.len() >= 2 && end.bytes().all(|b| b.is_ascii_alphabetic()) && front.split('.').all(is_label);
    let numbered = port.is_none_or(|p| !p.starts_with('+') && p.parse::<u16>().is_ok());
    let known = scheme.is_some() || low.starts_with("www.") || ENDINGS.split(' ').any(|e| e == end);
    if !shaped || !numbered || !known || path.contains(char::is_whitespace) {
        return None;
    }
    Some(format!("{}{host}{}{}", scheme.unwrap_or("https://"), if path.starts_with('/') { "" } else { "/" }, escape(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hanya_alamat_sungguhan_yang_membuka_situs() {
        for (text, want) in [
            ("github.com/hanz", Some("https://github.com/hanz")),
            ("https://contoh.museum", Some("https://contoh.museum/")),
            ("www.bps.go.id", Some("https://www.bps.go.id/")),
            (" Contoh.ID/Halaman?q=A#b ", Some("https://contoh.id/Halaman?q=A#b")),
            ("http://contoh.com:8080?a=1", Some("http://contoh.com:8080/?a=1")),
            ("contoh.com/\"a\"/é", Some("https://contoh.com/%22a%22/%C3%A9")),
            ("laporan.pdf", None),
            ("3.14", None),
            ("halo dunia.com", None),
            ("javascript:alert(1)", None),
            ("contoh.com/a b", None),
            ("-contoh.com", None),
            ("contoh..com", None),
            ("contoh.com:99999", None),
            ("https://", None),
            (".com", None),
            ("é.com", None),
            ("", None),
        ] {
            assert_eq!(read(text).as_deref(), want, "{text}");
        }
    }
}
