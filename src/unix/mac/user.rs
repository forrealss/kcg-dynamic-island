//! Nama dan foto pengguna.
use crate::win::program;
use objc2_foundation::{NSFullUserName, NSUserName};
use std::path::Path;

/// Nama tampilan dan fotonya bila ada. Dipanggil dari thread latar.
pub fn read() -> (String, Option<Vec<u8>>) {
    if cfg!(test) {
        return (String::new(), None);
    }
    let (short, full) = (NSUserName().to_string(), NSFullUserName().to_string());
    let photo = program::output("dscl", &[".", "-read", &format!("/Users/{short}"), "JPEGPhoto"]).and_then(|t| bytes(&t));
    (if full.is_empty() { short } else { full }, photo)
}
/// Isi yang ditulis sebagai angka heksadesimal: "JPEGPhoto:", lalu kelompok berisi empat byte.
fn bytes(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text.strip_prefix("JPEGPhoto:")?.chars().filter_map(|c| c.to_digit(16)).map(|d| d as u8).collect();
    let all: Vec<u8> = digits.chunks_exact(2).map(|d| d[0] << 4 | d[1]).collect();
    (!all.is_empty()).then_some(all)
}
/// Susunan menu bawaan desktopnya tidak bisa diambil.
pub fn start_layout(_folder: &Path) -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::bytes;

    #[test]
    fn foto_dari_dscl() {
        assert_eq!(bytes("JPEGPhoto:\n ffd8ffe0 00104a46\n"), Some(vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, 0x4A, 0x46]));
        assert_eq!((bytes("JPEGPhoto:\n"), bytes("No such key: JPEGPhoto")), (None, None));
    }
}
