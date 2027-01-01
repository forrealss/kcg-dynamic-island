//! Membaca naskah prompter dari teks biasa atau dokumen Word.
use super::zip;

const MOST: usize = 400_000;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Problem {
    OldWord,
    Unknown,
    Broken,
    Empty,
}

pub fn read(name: &str, bytes: &[u8]) -> Result<String, Problem> {
    let name = name.to_lowercase();
    let text = match name.rsplit_once('.').map_or("", |n| n.1) {
        "docx" => word(bytes).ok_or(Problem::Broken)?,
        "doc" => return Err(Problem::OldWord),
        "txt" | "md" => decode(&bytes[..bytes.len().min(MOST * 4)]),
        _ => return Err(Problem::Unknown),
    };
    let text = clean(&text);
    if text.is_empty() { Err(Problem::Empty) } else { Ok(text) }
}

/// Baris baru seragam, tanpa deretan baris kosong yang panjang.
pub fn clean(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n").replace('\0', "");
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.trim_start_matches('\u{FEFF}').split('\n').map(|l| l.trim_end_matches([' ', '\t'])) {
        blank = if line.is_empty() { blank + 1 } else { 0 };
        if blank < 2 {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim().chars().take(MOST).collect()
}

/// Jumlah kata; tanda hubung dan apostrof di tengah kata tidak memisahkannya.
pub fn words(text: &str) -> usize {
    let mut inside = false;
    text.chars().fold(0, |n, c| {
        let (start, before) = (c.is_alphanumeric(), inside);
        inside = start || before && matches!(c, '\'' | '’' | '-' | '\u{0300}'..='\u{036F}' | '\u{064B}'..='\u{0652}');
        n + usize::from(inside && !before)
    })
}

/// Lama membacanya dalam detik.
pub fn seconds(text: &str, per_minute: i32) -> f64 {
    words(text) as f64 * 60.0 / per_minute.max(1) as f64
}

/// Hanya teksnya; gambar, komentar, dan bagian yang sudah dihapus di Word dilewati.
fn word(bytes: &[u8]) -> Option<String> {
    let xml = zip::entries(bytes)?.iter().find(|e| e.name == "word/document.xml")?.read(60_000_000)?;
    let xml = String::from_utf8(xml).ok()?;
    let (mut out, mut rest, mut inside) = (String::new(), xml.as_str(), false);
    while let Some(i) = rest.find('<') {
        if inside {
            out.push_str(&entities(&rest[..i]));
        }
        rest = &rest[i..];
        let end = if rest.starts_with("<!--") { rest.find("-->")? + 2 } else { rest.find('>')? };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let (closing, alone) = (tag.starts_with('/'), tag.ends_with('/'));
        let name = tag.trim_matches('/').split([' ', '\n', '\t', '\r']).next().unwrap_or("").rsplit(':').next().unwrap_or("");
        inside = name == "t" && !closing && !alone;
        match name {
            "p" if closing || alone => out.push('\n'),
            "tab" if !closing => out.push(' '),
            "br" | "cr" if !closing => out.push('\n'),
            _ => {}
        }
        if out.len() > MOST * 4 {
            break;
        }
    }
    Some(out)
}

/// Mengembalikan tanda khusus XML dan HTML ke hurufnya.
pub fn entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e < 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let code = &rest[1..end];
        let c = match code {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{A0}'),
            _ => code.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Menebak penyandian berkas teks.
pub fn decode(bytes: &[u8]) -> String {
    let wide = |b: &[u8], make: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.chunks_exact(2).map(|c| make([c[0], c[1]])).collect::<Vec<_>>());
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_owned(),
            // Hanya huruf terakhirnya yang terpotong.
            Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned(),
            Err(_) => bytes.iter().map(|b| *b as char).collect(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teks_dibersihkan_dan_dihitung() {
        assert_eq!(clean("\u{FEFF}satu  \r\n\r\n\r\n\r\ndua\t\rtiga\n\n"), "satu\n\ndua\ntiga");
        assert_eq!(words("Kupu-kupu itu, 2 ekor: isn't it? - ya"), 7);
        assert!((seconds("satu dua tiga empat", 120) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn penyandian_berkas() {
        assert_eq!(decode("é—日".as_bytes()), "é—日");
        assert_eq!(decode(&[0xFF, 0xFE, b'a', 0, 0xE9, 0]), "aé");
        assert_eq!(decode(&[0xFE, 0xFF, 0, b'a']), "a");
        assert_eq!(decode(&[b'a', 0xE9, b'b']), "aéb");
    }

    #[test]
    fn dokumen_word() {
        let xml = r#"<?xml version="1.0"?><w:document><w:body><w:p><w:r><w:t>Halo &amp; selamat</w:t></w:r><w:r><w:tab/><w:t xml:space="preserve"> datang</w:t></w:r><w:del><w:delText>hapus</w:delText></w:del></w:p><w:p/><w:p><w:r><w:t>Baris dua</w:t><w:br/><w:t>tiga &#233;</w:t></w:r></w:p></w:body></w:document>"#;
        let file = zip::tests::plain(&[("word/document.xml", xml.as_bytes())]);
        assert_eq!(read("Naskah.DOCX", &file).unwrap(), "Halo & selamat  datang\n\nBaris dua\ntiga é");
        assert_eq!(read("a.docx", b"bukan zip"), Err(Problem::Broken));
        assert_eq!((read("a.doc", b""), read("a.pdf", b"x"), read("a.txt", b"  \n")), (Err(Problem::OldWord), Err(Problem::Unknown), Err(Problem::Empty)));
    }
}
