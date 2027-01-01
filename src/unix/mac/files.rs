//! Mencari nama berkas lewat indeks Spotlight. Tidak ada isi berkas yang dibaca.
use crate::news::{Link, News};
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFArray, CFString};
use objc2_core_services::*;
use std::{
    path::Path,
    sync::mpsc::{Sender, channel},
};

/// Jawaban untuk fitur yang meminta: yang dicari, dan alamat lengkap berkasnya.
pub struct Found(pub String, pub Vec<String>);

/// Hasil terbanyak yang alamatnya diperiksa; sisanya sudah terlalu lama tidak diubah.
const MOST: isize = 600;

/// Memulai pencari. Yang dikirim ke sini dicari satu per satu; hanya yang terakhir bila menumpuk. Selesai saat pengirimnya dibuang.
pub fn start(link: Link, owner: &'static str, limit: usize) -> Sender<String> {
    let (to, from) = channel::<String>();
    std::thread::spawn(move || {
        let home = std::env::var("HOME").unwrap_or_default();
        while let Ok(mut query) = from.recv() {
            while let Ok(newer) = from.try_recv() {
                query = newer;
            }
            let found = autoreleasepool(|_| find(&query, &home, limit));
            link.send(News::Part(owner, Box::new(Found(query, found))));
        }
    });
    to
}

/// Berkas yang masih ada, yang terakhir diubah lebih dulu.
fn find(query: &str, home: &str, limit: usize) -> Vec<String> {
    let Some(words) = words(query) else { return vec![] };
    // Huruf yang umum cocok dengan puluhan ribu berkas, jadi yang baru diubah dicari lebih dulu. Biasanya itu sudah cukup.
    let recent = ask(&format!("{words} && kMDItemFSContentChangeDate > $time.today(-30)"), home, limit);
    if recent.len() >= limit { recent } else { ask(&words, home, limit) }
}
/// Syarat Spotlight untuk kata-kata ini, seperti di Finder; None bila tidak ada kata yang bisa dicari.
fn words(query: &str) -> Option<String> {
    let all: Vec<String> = query.split([' ', '"', '*', '\'', '\\']).filter(|w| !w.is_empty()).map(|w| format!("kMDItemFSName == \"{w}*\"cdw")).collect();
    (!all.is_empty()).then(|| all.join(" && "))
}
fn ask(query: &str, home: &str, limit: usize) -> Vec<String> {
    unsafe {
        let (Some(date), Some(path), Some(scope)) = (kMDItemFSContentChangeDate, kMDItemPath, kMDQueryScopeHome) else { return vec![] };
        let (sort, scope) = (CFArray::from_objects(&[date]), CFArray::from_objects(&[scope]));
        let Some(q) = MDQuery::new(None, Some(&CFString::from_str(query)), None, Some(sort.as_opaque())) else { return vec![] };
        q.set_sort_option_flags_for_attribute(Some(date), MDQuerySortOptionFlags::ReverseSortOrderFlag.0);
        q.set_search_scope(Some(scope.as_opaque()), 0);
        if !q.execute(MDQueryOptionFlags::Synchronous.0 as _) {
            return vec![];
        }
        let path_of = |i| q.result_at_index(i).cast::<MDItem>().as_ref()?.attribute(Some(path))?.downcast::<CFString>().ok().map(|p| p.to_string());
        (0..q.result_count().min(MOST)).filter_map(path_of).filter(|p| wanted(p, home) && Path::new(p).exists()).take(limit).collect()
    }
}
/// Berkas milik pengguna sendiri: bukan isi folder tersembunyi, dan dari folder Library hanya yang disimpan di cloud.
fn wanted(path: &str, home: &str) -> bool {
    let Some(inside) = path.strip_prefix(home) else { return true };
    !inside.contains("/.") && (!inside.starts_with("/Library/") || ["/Library/Mobile Documents/", "/Library/CloudStorage/"].iter().any(|c| inside.starts_with(c)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kata_disusun_menjadi_pencarian_yang_aman() {
        assert_eq!(words("lap akhir").as_deref(), Some("kMDItemFSName == \"lap*\"cdw && kMDItemFSName == \"akhir*\"cdw"));
        assert_eq!(words("a\" || \\ *").as_deref(), Some("kMDItemFSName == \"a*\"cdw && kMDItemFSName == \"||*\"cdw"), "tanda kutip tidak ikut");
        assert!(words("  '' ").is_none());
    }

    #[test]
    fn berkas_sistem_tidak_ikut() {
        let ok = |p: &str| wanted(p, "/Users/a");
        assert!(ok("/Users/a/Dokumen/laporan.pages") && ok("/Users/a/Library/Mobile Documents/com~apple~CloudDocs/b.txt") && ok("/Volumes/Luar/c.txt"));
        assert!(!ok("/Users/a/Library/Caches/laporan") && !ok("/Users/a/.ssh/laporan") && !ok("/Users/a/kode/.git/laporan"));
    }
}
