//! Catatan galat, hanya tersimpan di komputer ini dan tidak pernah dikirim ke mana pun.
use crate::clock;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

/// Berkasnya dimulai lagi dari awal bila sudah sebesar ini.
const LARGEST: u64 = 256 * 1024;

pub fn file(folder: &Path) -> PathBuf {
    folder.join("galat.txt")
}
pub fn record(folder: &Path, text: &str) {
    let path = file(folder);
    let fresh = std::fs::metadata(&path).is_ok_and(|m| m.len() > LARGEST);
    let now = clock::local();
    let (y, m, d) = clock::date(clock::day_of(now));
    let line = format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}  KCG Notch Rust {}\r\n{text}\r\n\r\n", now / 3600 % 24, now / 60 % 60, now % 60, env!("CARGO_PKG_VERSION"));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).write(true).append(!fresh).truncate(fresh).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}
/// Mencatat galat yang menghentikan programnya.
pub fn watch(folder: PathBuf) {
    std::panic::set_hook(Box::new(move |info| record(&folder, &info.to_string())));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn galat_dicatat_dan_tidak_menumpuk() {
        let folder = std::env::temp_dir().join(format!("kcgnotch-galat-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        record(&folder, "pertama");
        record(&folder, "kedua");
        let text = std::fs::read_to_string(file(&folder)).unwrap();
        assert!(text.contains("pertama") && text.contains("kedua") && text.starts_with("20"));
        std::fs::write(file(&folder), "x".repeat(LARGEST as usize + 1)).unwrap();
        record(&folder, "ketiga");
        let text = std::fs::read_to_string(file(&folder)).unwrap();
        assert!(text.contains("ketiga") && text.len() < 400);
        let _ = std::fs::remove_dir_all(folder);
    }
}
