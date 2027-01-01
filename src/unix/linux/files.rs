//! Mencari nama berkas di folder pengguna. Tidak ada isi berkas yang dibaca.
use super::{entries, tools};
use crate::{
    core::search::fold,
    news::{Link, News},
};
use std::{
    collections::{HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, Instant, SystemTime},
};

/// Jawaban untuk fitur yang meminta: yang dicari, dan alamat lengkap berkasnya.
pub struct Found(pub String, pub Vec<String>);

/// Folder hasil membangun program, yang isinya tidak pernah dicari orang.
const SKIPPED: [&str; 5] = ["node_modules", "bin", "obj", "target", "__pycache__"];

/// Memulai pencari. Yang dikirim ke sini dicari satu per satu; hanya yang terakhir bila menumpuk. Selesai saat pengirimnya dibuang.
pub fn start(link: Link, owner: &'static str, limit: usize) -> Sender<String> {
    let (to, from) = channel::<String>();
    std::thread::spawn(move || {
        let mut waiting = None;
        while let Some(mut query) = waiting.take().or_else(|| from.recv().ok()) {
            while let Ok(newer) = from.try_recv() {
                query = newer;
            }
            match find(&query, limit, &from) {
                Ok(found) => link.send(News::Part(owner, Box::new(Found(query, found)))),
                Err(newer) => waiting = Some(newer),
            }
        }
    });
    to
}

/// Yang terakhir diubah lebih dulu. Galatnya pertanyaan yang lebih baru, yang datang selagi mencari.
fn find(query: &str, limit: usize, from: &Receiver<String>) -> Result<Vec<String>, String> {
    let words = words(query);
    // Satu huruf cocok dengan hampir semua berkas. Saat diuji, folder penggunanya tidak disentuh.
    if words.iter().map(Vec::len).sum::<usize>() < 2 || cfg!(test) {
        return Ok(vec![]);
    }
    let home = entries::home();
    let mut found = indexed(&words, &home, limit);
    // Indeksnya biasanya baru diperbarui sekali sehari, jadi berkas yang baru dicari langsung bila belum cukup.
    if found.len() < limit {
        let until = Instant::now() + Duration::from_millis(if found.is_empty() { 1200 } else { 500 });
        let known: HashSet<PathBuf> = found.iter().cloned().collect();
        found.extend(walk(home, &words, limit, until, from)?.into_iter().filter(|p| !known.contains(p)));
    }
    let changed = |p: &PathBuf| fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    found.sort_by_cached_key(|p| std::cmp::Reverse(changed(p)));
    Ok(found.into_iter().take(limit).map(|p| p.to_string_lossy().into_owned()).collect())
}
/// Kata-katanya tanpa tanda baca huruf dan tanda yang berarti khusus bagi pencarinya.
fn words(query: &str) -> Vec<Vec<char>> {
    query.split(|c: char| c.is_whitespace() || "*?[]\\\"'".contains(c)).filter(|w| !w.is_empty()).map(fold).collect()
}
fn fits(name: &str, words: &[Vec<char>]) -> bool {
    let name = fold(name);
    words.iter().all(|w| name.windows(w.len()).any(|part| part == w))
}

fn indexed(words: &[Vec<char>], home: &Path, limit: usize) -> Vec<PathBuf> {
    let Some(name) = tools::first(&["plocate", "locate"]) else { return vec![] };
    let most = (limit * 40).to_string();
    let words: Vec<String> = words.iter().map(|w| w.iter().collect()).collect();
    let args: Vec<&str> = ["-i", "-b", "-A", "-l", &most, "--"].into_iter().chain(words.iter().map(String::as_str)).collect();
    let visible = |p: &Path| p.strip_prefix(home).is_ok_and(|rest| rest.iter().all(|part| !skipped(&part.to_string_lossy())));
    tools::read(name, &args).unwrap_or_default().lines().map(PathBuf::from).filter(|p| visible(p) && p.exists()).collect()
}
fn skipped(name: &str) -> bool {
    name.starts_with('.') || SKIPPED.contains(&name)
}
/// Menyusuri folder dari yang paling dangkal, selama waktunya masih ada.
fn walk(home: PathBuf, words: &[Vec<char>], limit: usize, until: Instant, from: &Receiver<String>) -> Result<Vec<PathBuf>, String> {
    let (mut found, mut next) = (vec![], VecDeque::from([home]));
    while let Some(folder) = next.pop_front().filter(|_| Instant::now() < until) {
        if let Ok(newer) = from.try_recv() {
            return Err(newer);
        }
        for e in fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if skipped(&name) {
                continue;
            }
            if fits(&name, words) {
                found.push(e.path());
                if found.len() >= limit * 4 {
                    return Ok(found);
                }
            }
            // Tautan ke folder lain tidak diikuti, supaya tidak berputar-putar.
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                next.push_back(e.path());
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semua_kata_harus_ada() {
        let w = words("  Lap* akhir ");
        assert_eq!(w.len(), 2);
        assert!(fits("Laporan Akhír 2027.odt", &w) && !fits("Laporan awal.odt", &w));
        assert!(words("*?\"").is_empty());
    }

    #[test]
    fn mencari_di_folder_lalu_berhenti_untuk_yang_baru() {
        let dir = std::env::temp_dir().join(format!("hanzdeck-cari-{}", std::process::id()));
        fs::create_dir_all(dir.join("dalam/.rahasia")).unwrap();
        for f in ["dalam/Catatan rapat.txt", "dalam/.rahasia/rapat.txt", "lain.txt"] {
            fs::write(dir.join(f), "").unwrap();
        }
        let ((to, from), until) = (channel(), Instant::now() + Duration::from_secs(20));
        assert_eq!(walk(dir.clone(), &words("rapat"), 8, until, &from), Ok(vec![dir.join("dalam/Catatan rapat.txt")]));
        to.send("baru".into()).unwrap();
        assert_eq!(walk(dir.clone(), &words("rapat"), 8, until, &from), Err("baru".into()));
        fs::remove_dir_all(dir).unwrap();
    }
}
