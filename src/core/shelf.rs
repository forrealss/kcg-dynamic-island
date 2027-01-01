//! Riwayat salinan yang hanya ada di memori, dan rak berisi alamat berkas.
use crate::{gfx::Picture, win::program};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc};

/// Teks yang lebih panjang dari ini tidak dicatat.
const MOST_TEXT: usize = 200_000;
/// Jumlah semua gambar yang diingat, supaya memorinya tidak membengkak.
const MOST_IMAGES: usize = 48_000_000;

/// Gambar yang disalin, sudah dipadatkan.
#[derive(Clone)]
pub struct ClipImage {
    pub png: Arc<Vec<u8>>,
    /// Gambar kecil untuk daftar.
    pub small: Arc<Picture>,
    pub w: u32,
    pub h: u32,
    /// Sidik pikselnya, untuk mengenali gambar yang sama.
    pub hash: String,
}

#[derive(Clone)]
pub struct Clip {
    pub id: i64,
    /// Kosong untuk gambar.
    pub text: String,
    /// Jam setempat, detik sejak 1970.
    pub at: i64,
    pub pinned: bool,
    pub image: Option<ClipImage>,
}

impl Clip {
    /// Sama untuk isi yang sama.
    pub fn key(&self) -> &str {
        self.image.as_ref().map_or(&self.text, |i| &i.hash)
    }
    fn size(&self) -> usize {
        self.image.as_ref().map_or(0, |i| i.png.len() + i.small.pixels.len())
    }
}

/// Yang terakhir disalin lebih dulu.
#[derive(Default)]
pub struct History {
    pub items: Vec<Clip>,
    last: i64,
}

impl History {
    /// Benar bila dicatat.
    pub fn add(&mut self, text: String, at: i64, limit: usize) -> bool {
        if text.trim().is_empty() || text.encode_utf16().count() > MOST_TEXT {
            return false;
        }
        self.put(text, None, at, limit);
        true
    }
    pub fn add_image(&mut self, image: ClipImage, at: i64, limit: usize) {
        if image.png.len() <= MOST_IMAGES {
            self.put(String::new(), Some(image), at, limit);
        }
    }
    fn put(&mut self, text: String, image: Option<ClipImage>, at: i64, limit: usize) {
        self.last += 1;
        let mut new = Clip { id: self.last, text, at, pinned: false, image };
        if let Some(i) = self.items.iter().position(|c| c.key() == new.key()) {
            new.pinned = self.items.remove(i).pinned;
        }
        self.items.insert(0, new);
        self.trim(limit);
    }
    pub fn find(&self, id: i64) -> Option<&Clip> {
        self.items.iter().find(|c| c.id == id)
    }
    pub fn remove(&mut self, id: i64) {
        self.items.retain(|c| c.id != id);
    }
    pub fn toggle_pin(&mut self, id: i64) {
        if let Some(c) = self.items.iter_mut().find(|c| c.id == id) {
            c.pinned = !c.pinned;
        }
    }
    /// Yang disematkan tetap ada.
    pub fn clear(&mut self) {
        self.items.retain(|c| c.pinned);
    }
    /// Yang cocok, yang disematkan lebih dulu.
    pub fn matching(&self, query: &str) -> Vec<&Clip> {
        let query = query.trim().to_lowercase();
        let mut all: Vec<&Clip> = self.items.iter().filter(|c| query.is_empty() || c.text.to_lowercase().contains(&query)).collect();
        all.sort_by_key(|c| !c.pinned);
        all
    }
    /// Membuang yang paling lama sampai jumlah dan ukurannya sesuai batas.
    pub fn trim(&mut self, limit: usize) {
        while self.items.len() > limit {
            let Some(i) = self.items.iter().rposition(|c| !c.pinned) else { break };
            self.items.remove(i);
        }
        let mut total: usize = self.items.iter().map(Clip::size).sum();
        while total > MOST_IMAGES {
            // Yang paling baru selalu disimpan.
            let Some(i) = self.items.iter().rposition(|c| !c.pinned && c.image.is_some()).filter(|i| *i > 0) else { break };
            total -= self.items.remove(i).size();
        }
    }
}

/// Ringkasan satu baris.
pub fn preview(text: &str) -> String {
    let line = text.chars().take(400).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(160) {
        Some((i, _)) => format!("{}…", &line[..i]),
        None => line,
    }
}

/// Alamat berkas dan folder. Menghapus dari rak tidak pernah menyentuh berkas aslinya.
#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Shelf {
    pub paths: Vec<String>,
}

impl Shelf {
    /// Mengembalikan jumlah yang benar-benar baru dan ada di disk.
    pub fn add<S: AsRef<str>>(&mut self, paths: impl IntoIterator<Item = S>) -> usize {
        let mut added = 0;
        for raw in paths {
            let Some(path) = existing(raw.as_ref().trim().trim_matches('"')) else { continue };
            if !self.paths.iter().any(|p| same(p, &path)) {
                self.paths.insert(0, path);
                added += 1;
            }
        }
        added
    }
    pub fn remove(&mut self, path: &str) {
        self.paths.retain(|p| !same(p, path));
    }
}

/// Di Linux huruf besar dan kecil membedakan berkasnya.
fn same(a: &str, b: &str) -> bool {
    a == b || !cfg!(target_os = "linux") && a.to_lowercase() == b.to_lowercase()
}
/// Alamatnya lengkap: di Windows diawali disk atau komputer lain, di sistem lain juga garis miring.
pub fn is_full(path: &str) -> bool {
    path.starts_with(r"\\") || !cfg!(windows) && path.starts_with('/') || path.as_bytes().get(1..3).is_some_and(|b| b[0] == b':' && matches!(b[1], b'\\' | b'/'))
}

/// Alamat lengkap yang rapi; None bila tidak lengkap atau tidak ada di disk.
fn existing(path: &str) -> Option<String> {
    if !is_full(path) || !Path::new(path).exists() {
        return None;
    }
    let path = std::path::absolute(path).ok()?.display().to_string();
    if !cfg!(windows) {
        return Some(if path.len() > 1 { path.trim_end_matches('/').to_owned() } else { path });
    }
    // "C:\" harus tetap memakai garis miringnya.
    Some(if path.len() > 3 { path.trim_end_matches('\\').to_owned() } else { path })
}

/// Alamat yang diketik atau ditempel: boleh bertanda kutip, memakai %variabel% atau ~, atau berbentuk file:///.
/// None bila tidak ada di disk.
pub fn resolve(text: &str) -> Option<String> {
    let text = variables(text.trim().trim_matches('"'));
    let text = match text.get(..5).filter(|s| s.eq_ignore_ascii_case("file:")) {
        Some(_) if !cfg!(windows) => unescape(&text[5..]).trim_start_matches("//").to_owned(),
        None if !cfg!(windows) && text.starts_with("~/") => text.replacen('~', &program::home().to_string_lossy(), 1),
        Some(_) => {
            let rest = unescape(&text[5..]).replace('/', "\\");
            match rest.strip_prefix(r"\\\") {
                Some(local) => local.to_owned(),
                None => rest,
            }
        }
        None => text,
    };
    existing(&text)
}

/// Mengganti %NAMA% dengan isinya; yang tidak dikenal dibiarkan.
fn variables(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(a) = rest.find('%') {
        let Some(b) = rest[a + 1..].find('%').map(|b| a + 1 + b) else { break };
        match std::env::var(&rest[a + 1..b]) {
            Ok(v) if b > a + 1 => {
                out += &rest[..a];
                out += &v;
                rest = &rest[b + 1..];
            }
            _ => {
                out += &rest[..b];
                rest = &rest[b..];
            }
        }
    }
    out + rest
}

fn unescape(text: &str) -> String {
    let b = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = text.get(i + 1..i + 3).filter(|_| b[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Nama untuk ditampilkan: bagian terakhir alamatnya, atau alamatnya sendiri untuk disk.
pub fn name_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().filter(|n| !n.is_empty()).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(hash: &str, megabytes: usize) -> ClipImage {
        ClipImage { png: Arc::new(vec![0; megabytes * 1_000_000]), small: Arc::new(Picture { w: 0, h: 0, pixels: vec![], id: 0 }), w: 100, h: 50, hash: hash.into() }
    }

    #[test]
    fn membuang_yang_sama_dan_menjaga_sematan() {
        let mut h = History::default();
        h.add("satu".into(), 0, 5);
        h.toggle_pin(h.items[0].id);
        for i in 0..10 {
            h.add(format!("teks {i}"), i, 5);
        }
        assert!(h.add("teks 7".into(), 20, 5));
        assert!(!h.add("   ".into(), 21, 5) && !h.add("x".repeat(MOST_TEXT + 1), 22, 5));
        let all = |h: &History| h.items.iter().map(|c| c.key().to_owned()).collect::<Vec<_>>();
        assert_eq!(all(&h), ["teks 7", "teks 9", "teks 8", "teks 6", "satu"]);
        assert_eq!(h.matching("SAT").iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["satu"]);
        assert_eq!(h.matching("")[0].text, "satu", "yang disematkan lebih dulu");
        h.clear();
        assert_eq!(all(&h), ["satu"]);
    }

    #[test]
    fn gambar_dibatasi_menurut_ukurannya() {
        let mut h = History::default();
        h.add_image(image("a", 10), 0, 30);
        h.toggle_pin(h.items[0].id);
        h.add("teks".into(), 0, 30);
        for hash in ["b", "c", "d"] {
            h.add_image(image(hash, 15), 0, 30);
        }
        h.add_image(image("terlalu besar", 60), 0, 30);
        let all = |h: &History| h.items.iter().map(|c| c.key().to_owned()).collect::<Vec<_>>();
        assert_eq!(all(&h), ["d", "c", "teks", "a"]);
        h.add_image(image("c", 15), 0, 30);
        assert_eq!(all(&h), ["c", "d", "teks", "a"]);
        assert_eq!((h.matching("teks").len(), h.matching("").len()), (1, 4), "gambar tidak ikut pencarian teks");
    }

    #[test]
    fn ringkasan_satu_baris() {
        assert_eq!(preview("  Halo\n\n  dunia\t baru "), "Halo dunia baru");
        assert_eq!(preview(&"a".repeat(300)).chars().count(), 161);
    }

    #[test]
    fn rak_hanya_menyimpan_alamatnya() {
        let dir = std::env::temp_dir().join(format!("hanzdeck-rak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, folder, slash) = (dir.join("Laporan akhir é.txt").display().to_string(), dir.display().to_string(), std::path::MAIN_SEPARATOR);
        std::fs::write(&file, "isi").unwrap();
        let mut s = Shelf::default();
        assert_eq!(s.add([format!("\"{file}\""), file.to_uppercase(), format!("{folder}{slash}"), "relatif.txt".into(), format!("{folder}{slash}tidak ada")]), 2);
        assert_eq!(name_of(&s.paths[1]), "Laporan akhir é.txt");
        s.remove(&file);
        assert_eq!(s.paths, [folder.clone()]);
        assert!(Path::new(&file).exists());

        assert_eq!(resolve(&format!(" \"{file}\" ")).as_deref(), Some(file.as_str()));
        let url = format!("file:///{}", file.replace('\\', "/").trim_start_matches('/').replace(' ', "%20").replace('é', "%C3%A9"));
        assert_eq!(resolve(&url).as_deref(), Some(file.as_str()));
        if cfg!(windows) {
            assert!(resolve("%TEMP%").is_some_and(|t| t.eq_ignore_ascii_case(std::env::var("TEMP").unwrap().trim_end_matches('\\'))));
        } else {
            assert_eq!((resolve("/").as_deref(), resolve("~/")), (Some("/"), Some(std::env::var("HOME").unwrap())));
        }
        for bad in ["", "relatif.txt", "https://contoh.id/a.txt", &format!("{folder}{slash}tidak ada"), "100%"] {
            assert!(resolve(bad).is_none(), "{bad}");
        }
        assert_eq!(name_of("C:\\"), "C:\\");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
