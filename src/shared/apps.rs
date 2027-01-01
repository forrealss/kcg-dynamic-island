//! Daftar aplikasi terpasang, yang diperbarui diam-diam di latar.
use crate::{
    news::{Link, News},
    win::apps::read,
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Selama belum selama ini, daftar yang sudah dibaca dipakai lagi.
const FRESH: Duration = Duration::from_secs(60);

#[derive(Clone, PartialEq, Debug)]
pub struct Installed {
    pub name: String,
    /// Bisa langsung dijalankan, juga untuk aplikasi Microsoft Store.
    pub target: String,
    /// Berkas program tujuan pintasannya; kosong untuk aplikasi Microsoft Store.
    pub path: String,
}

/// Kabar untuk fitur yang memakai `latest`: daftarnya baru dibaca atau berubah.
pub struct Changed;

#[derive(Default)]
struct List {
    apps: Option<Arc<Vec<Installed>>>,
    read: Option<Instant>,
    busy: bool,
    asked: Vec<(Link, &'static str)>,
}

static LIST: Mutex<Option<List>> = Mutex::new(None);

fn list<T>(f: impl FnOnce(&mut List) -> T) -> T {
    let mut all = LIST.lock().unwrap_or_else(|e| e.into_inner());
    f(all.get_or_insert_default())
}

/// Semua aplikasi, menurut namanya. Membacanya butuh waktu, jadi dipanggil dari thread latar mana pun.
pub fn installed() -> Vec<Installed> {
    if let Some(a) = list(|l| l.apps.clone().filter(|_| l.read.is_some_and(|t| t.elapsed() < FRESH))) {
        return a.to_vec();
    }
    if cfg!(test) {
        return vec![];
    }
    // Di thread sendiri, karena shell Windows butuh COM yang disiapkan dengan cara tertentu.
    let found = std::thread::spawn(read).join().unwrap_or_default();
    list(|l| {
        if !found.is_empty() {
            (l.apps, l.read) = (Some(Arc::new(found.clone())), Some(Instant::now()));
        }
    });
    found
}

/// Daftar yang terakhir dibaca, tanpa menunggu. Yang sudah lebih dari semenit diperbarui diam-diam, lalu `owner` dikabari bila isinya berbeda.
pub fn latest(link: &Link, owner: &'static str) -> Option<Arc<Vec<Installed>>> {
    let (now, start) = list(|l| {
        let old = l.read.is_none_or(|t| t.elapsed() > FRESH) && !cfg!(test);
        if (old || l.busy) && !l.asked.iter().any(|a| a.1 == owner) {
            l.asked.push((link.clone(), owner));
        }
        let start = old && !l.busy;
        l.busy |= start;
        (l.apps.clone(), start)
    });
    if start {
        let before = now.clone();
        std::thread::spawn(move || {
            let found = installed();
            let asked = list(|l| {
                (l.busy, l.read) = (false, Some(Instant::now()));
                std::mem::take(&mut l.asked)
            });
            if !found.is_empty() && before.as_deref() != Some(&found) {
                asked.into_iter().for_each(|(link, owner)| link.send(News::Part(owner, Box::new(Changed))));
            }
        });
    }
    now
}

/// Daftar karangan untuk foto tampilan.
#[cfg(test)]
pub fn sample(names: &[&str]) {
    let apps = names.iter().map(|n| Installed { name: (*n).into(), target: format!("{}contoh.{}", crate::win::apps::FOLDER, n.to_lowercase()), path: String::new() }).collect();
    list(|l| (l.apps, l.read) = (Some(Arc::new(apps)), Some(Instant::now())));
}
