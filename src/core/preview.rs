//! Cara menampilkan pratinjau sebuah berkas.
use crate::lang::{f, t};
use std::io::{Read, Seek, SeekFrom};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Image,
    Text,
    Document,
    Pdf,
    Media,
    Archive,
    Other,
}

const IMAGES: &str = " jpg jpeg jfif png gif bmp webp tif tiff ico heic heif avif dng cr2 cr3 nef arw ";
const MEDIA: &str = " mp3 wav m4a aac flac wma ogg mp4 m4v mov avi wmv mkv webm ";
const ARCHIVES: &str = " zip jar nupkg vsix apk epub ";
const TEXTS: &str = " txt md log csv tsv json jsonc xml yml yaml toml ini cfg conf env reg srt vtt ics vcf html htm css scss less js mjs cjs ts tsx jsx vue svelte cs csproj sln slnx xaml vb fs c h cpp hpp cc java kt kts gradle swift go rs py rb php pl lua r sql sh bash zsh ps1 psm1 bat cmd dart scala dockerfile gitignore gitattributes editorconfig properties tex svg ";

/// Ekstensinya dengan huruf kecil, tanpa titik; kosong bila tidak ada.
pub fn extension(path: &str) -> String {
    let name = super::shelf::name_of(path);
    name.rfind('.').map_or(String::new(), |i| name[i + 1..].to_lowercase())
}

pub fn kind(path: &str) -> Kind {
    let e = extension(path);
    let among = |all: &str| !e.is_empty() && all.contains(&format!(" {e} "));
    match e.as_str() {
        "pdf" => Kind::Pdf,
        "docx" => Kind::Document,
        _ if among(IMAGES) => Kind::Image,
        _ if among(MEDIA) => Kind::Media,
        _ if among(ARCHIVES) => Kind::Archive,
        _ if among(TEXTS) => Kind::Text,
        _ => Kind::Other,
    }
}
pub fn is_video(path: &str) -> bool {
    matches!(extension(path).as_str(), "mp4" | "m4v" | "mov" | "avi" | "wmv" | "mkv" | "webm")
}
/// Teks yang ditulis untuk dibaca, bukan kode; ditampilkan dengan huruf biasa dan barisnya dibungkus.
pub fn is_prose(path: &str) -> bool {
    matches!(extension(path).as_str(), "txt" | "md" | "docx" | "srt")
}

/// "734 MB", dengan pemisah pecahan menurut kebiasaan pengguna.
pub fn size(bytes: u64, point: &str) -> String {
    if bytes < 1024 {
        return f("{0} byte", &[&bytes]);
    }
    let (mut v, mut unit) = (bytes as f64 / 1024.0, 0);
    while v >= 1024.0 && unit < 3 {
        (v, unit) = (v / 1024.0, unit + 1);
    }
    let number = if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}").trim_end_matches(".0").to_owned() };
    format!("{} {}", number.replace('.', point), t(["KB", "MB", "GB", "TB"][unit]))
}

/// Berkas tanpa ekstensi yang dikenal dianggap teks bila tidak memuat byte kosong.
pub fn looks_text(start: &[u8]) -> bool {
    if matches!(start, [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..]) {
        return true;
    }
    let controls = start.iter().filter(|b| **b < 32 && !matches!(b, 9 | 10 | 12 | 13 | 27)).count();
    !start.is_empty() && !start.contains(&0) && controls <= start.len() / 50
}

/// Nama dan besar setiap berkas di dalam arsip zip. Hanya daftar isinya di ujung berkas yang dibaca, jadi arsip besar pun cepat.
pub fn listing(file: &mut (impl Read + Seek)) -> Option<Vec<(String, u64)>> {
    let whole = file.seek(SeekFrom::End(0)).ok()?;
    let mut read = |at: u64, n: usize| -> Option<Vec<u8>> {
        let mut b = vec![0u8; n];
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut b).ok()?;
        Some(b)
    };
    let n16 = |b: &[u8], at: usize| Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as u64);
    let n32 = |b: &[u8], at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as u64);
    let n64 = |b: &[u8], at: usize| Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?));
    let tail_at = whole.saturating_sub(66_000);
    let tail = read(tail_at, (whole - tail_at) as usize)?;
    let end = (0..=tail.len().checked_sub(22)?).rev().find(|i| tail[*i..].starts_with(b"PK\x05\x06"))?;
    let (mut size, mut at) = (n32(&tail, end + 12)?, n32(&tail, end + 16)?);
    // Arsip yang sangat besar mencatat angkanya di tempat lain.
    if let Some(link) = end.checked_sub(20).filter(|i| tail[*i..].starts_with(b"PK\x06\x07")) {
        let more = read(n64(&tail, link + 8)?, 56)?;
        (size, at) = (n64(&more, 40)?, n64(&more, 48)?);
    }
    let list = read(at, usize::try_from(size).ok().filter(|s| *s < 200_000_000)?)?;
    let (mut i, mut all) = (0, vec![]);
    while list.get(i..)?.starts_with(b"PK\x01\x02") {
        let (name, extra, note) = (n16(&list, i + 28)? as usize, n16(&list, i + 30)? as usize, n16(&list, i + 32)? as usize);
        let (mut big, from) = (n32(&list, i + 24)?, i + 46);
        if big == u32::MAX as u64 {
            let mut e = from + name;
            while e + 4 <= from + name + extra {
                if n16(&list, e)? == 1 {
                    big = n64(&list, e + 4)?;
                }
                e += 4 + n16(&list, e + 2)? as usize;
            }
        }
        let name_text = String::from_utf8_lossy(list.get(from..from + name)?).replace('\\', "/");
        if !name_text.ends_with('/') && !name_text.is_empty() {
            all.push((name_text, big));
        }
        i = from + name + extra + note;
        if i >= list.len() {
            break;
        }
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::zip::tests::plain;
    use std::io::Cursor;

    #[test]
    fn jenis_menurut_ekstensinya() {
        for (path, wanted) in [(r"C:\a\Foto.JPG", Kind::Image), ("a.pdf", Kind::Pdf), ("a.docx", Kind::Document), ("lagu.mp3", Kind::Media), ("kode.cs", Kind::Text), ("arsip.zip", Kind::Archive), ("program.exe", Kind::Other), ("LICENSE", Kind::Other), (r"C:\a.b\tanpa", Kind::Other)] {
            assert_eq!(kind(path), wanted, "{path}");
        }
        assert!(is_video("a.MKV") && !is_video("a.mp3") && is_prose("a.md") && !is_prose("a.rs"));
    }

    #[test]
    fn berkas_tak_dikenal_dianggap_teks_hanya_tanpa_byte_biner() {
        assert!(looks_text(b"MIT License\r\n") && looks_text(&[0xFF, 0xFE, 65, 0]));
        assert!(!looks_text(&[0x4D, 0x5A, 0x90, 0, 3]) && !looks_text(&[]) && !looks_text(&[1, 2, 65, 66]));
    }

    #[test]
    fn ukuran_singkat() {
        assert_eq!([0, 1536, 734_003_200, 5_368_709_120, 1_048_576].map(|b| size(b, ",")), ["0 byte", "1,5 KB", "700 MB", "5 GB", "1 MB"]);
    }

    #[test]
    fn isi_arsip_tanpa_membaca_semuanya() {
        let z = plain(&[("a.txt", b"satu"), ("folder/", b""), ("folder/b.bin", &[7; 300])]);
        assert_eq!(listing(&mut Cursor::new(&z)).unwrap(), [("a.txt".to_owned(), 4), ("folder/b.bin".to_owned(), 300)]);
        assert!(listing(&mut Cursor::new(b"bukan arsip sama sekali, sungguh")).is_none() && listing(&mut Cursor::new(b"")).is_none());
    }
}
