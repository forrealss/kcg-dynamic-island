//! Ikon yang sudah dibaca dan antrean yang belum. Dibaca di thread sendiri, karena berkas jaringan bisa sangat lambat.
//!
//! `get` langsung mengembalikan ikon yang sudah ada. Bila belum, `None`, lalu fitur yang meminta dikabari lewat
//! `News::Part(nama, Ready)` begitu ikonnya siap; notch digambar ulang dengan sendirinya.
use crate::{
    geom::Rect,
    gfx::Picture,
    news::{Link, News},
    win::{
        self,
        icons::{read, type_name},
    },
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

/// Kabar untuk fitur yang meminta ikon: yang ditunggunya sudah siap.
pub struct Ready;

/// Batas semua ikon yang diingat; yang paling lama tidak dipakai dibuang lebih dulu.
const MOST: usize = 5_000_000;

/// Beberapa sekaligus, supaya satu berkas jaringan yang lambat tidak menahan ikon lainnya.
const WORKERS: usize = 3;

type Key = (String, u32, bool);

#[derive(Default)]
struct Kept {
    /// Gambarnya dan kapan terakhir dipakai; None berarti tidak punya ikon, jadi tidak dicoba terus-menerus.
    all: HashMap<Key, (Option<Arc<Picture>>, u64)>,
    bytes: usize,
    turn: u64,
    waiting: VecDeque<Key>,
    /// Siapa saja yang menunggu sebuah ikon.
    asked: HashMap<Key, Vec<(Link, &'static str)>>,
    workers: usize,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

fn kept<T>(f: impl FnOnce(&mut Kept) -> T) -> T {
    let mut all = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    f(all.get_or_insert_default())
}

/// Ikon, atau gambar mini untuk foto dan video. `size` sisi yang dibutuhkan dalam piksel.
pub fn get(link: &Link, owner: &'static str, path: &str, size: u32) -> Option<Arc<Picture>> {
    want(link, owner, (path.to_owned(), size, false))
}

/// Selalu ikonnya, tanpa gambar mini.
pub fn plain(link: &Link, owner: &'static str, path: &str, size: u32) -> Option<Arc<Picture>> {
    want(link, owner, (path.to_owned(), size, true))
}

// Foto pembanding memakai ikon sungguhan, yang dibaca sampai selesai saat itu juga.
#[cfg(test)]
thread_local!(pub static REAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

fn want(link: &Link, owner: &'static str, key: Key) -> Option<Arc<Picture>> {
    #[cfg(test)]
    if REAL.get() && kept(|k| !k.all.contains_key(&key)) {
        let picture = read(&key.0, key.1, key.2).map(Arc::new);
        kept(|k| keep(k, key.clone(), picture));
    }
    let (found, start) = kept(|k| {
        k.turn += 1;
        if let Some((pic, used)) = k.all.get_mut(&key) {
            *used = k.turn;
            return (pic.clone(), false);
        }
        // Saat memotret tampilan, ikon di komputer pengguna tidak ikut dibaca.
        if cfg!(test) {
            return (None, false);
        }
        let waiting = k.asked.entry(key.clone()).or_default();
        if waiting.is_empty() {
            k.waiting.push_back(key);
        }
        if !waiting.iter().any(|w| w.1 == owner) {
            waiting.push((link.clone(), owner));
        }
        let start = !k.waiting.is_empty() && k.workers < WORKERS;
        k.workers += usize::from(start);
        (None, start)
    });
    if start {
        std::thread::spawn(work);
    }
    found
}

/// Threadnya selesai begitu antreannya habis, jadi tidak ada yang menganggur menahan memori.
fn work() {
    win::com_alone();
    while let Some(key) = kept(|k| {
        let next = k.waiting.pop_front();
        k.workers -= usize::from(next.is_none());
        next
    }) {
        let picture = read(&key.0, key.1, key.2).map(Arc::new);
        let asked = kept(|k| {
            keep(k, key.clone(), picture);
            k.asked.remove(&key).unwrap_or_default()
        });
        for (link, owner) in asked {
            link.send(News::Part(owner, Box::new(Ready)));
        }
    }
    win::com_end();
}

fn keep(k: &mut Kept, key: Key, picture: Option<Arc<Picture>>) {
    k.bytes += picture.as_ref().map_or(0, |p| p.pixels.len());
    k.all.insert(key, (picture, k.turn));
    while k.bytes > MOST || k.all.len() > 600 {
        let Some(old) = k.all.iter().min_by_key(|e| e.1.1).map(|e| e.0.clone()) else { break };
        k.bytes -= k.all.remove(&old).and_then(|p| p.0).map_or(0, |p| p.pixels.len());
    }
}

/// Melupakan gambar seukuran ini, misalnya setelah jendela yang memakainya ditutup.
pub fn release(sizes: &[u32]) {
    kept(|k| let_go(k, sizes));
}
fn let_go(k: &mut Kept, sizes: &[u32]) {
    k.all.retain(|key, _| !sizes.contains(&key.1));
    k.bytes = k.all.values().filter_map(|p| p.0.as_ref()).map(|p| p.pixels.len()).sum();
}

/// Gambar dengan nomor yang tidak pernah terpakai lagi.
pub fn picture(w: u32, h: u32, pixels: Vec<u8>) -> Picture {
    static NEXT: AtomicU64 = AtomicU64::new(1 << 61);
    Picture { w, h, pixels, id: NEXT.fetch_add(1, Ordering::Relaxed) }
}

/// Gambar mini atau ikon besar, dan nama jenisnya; menunggu sampai selesai, jadi hanya dari thread latar.
pub fn describe(path: &str, size: u32) -> (Option<Picture>, String) {
    if cfg!(test) {
        return (None, "Berkas contoh".into());
    }
    let path = path.to_owned();
    let work = move || {
        win::com_alone();
        let found = (read(&path, size, false), type_name(&path));
        win::com_end();
        found
    };
    std::thread::spawn(work).join().unwrap_or_default()
}

/// Kotak di tengah `r` yang memuat gambarnya secara utuh.
pub fn inside(pic: &Picture, r: Rect) -> Rect {
    let k = (r.w / pic.w.max(1) as f32).min(r.h / pic.h.max(1) as f32);
    r.center(pic.w as f32 * k, pic.h as f32 * k)
}

/// Ikon karangan untuk foto tampilan: kotak berwarna menurut namanya.
#[cfg(test)]
pub fn sample(path: &str, size: u32) {
    let n = path.bytes().fold(7u32, |n, b| n.wrapping_mul(31).wrapping_add(b as u32));
    let (r, g, b) = (90 + n % 150, 90 + n / 7 % 150, 90 + n / 49 % 150);
    let half = size as f32 / 2.0;
    let px = (0..size * size)
        .flat_map(|i| {
            let (x, y) = ((i % size) as f32 + 0.5 - half, (i / size) as f32 + 0.5 - half);
            let corner = ((x.abs() - half * 0.55).max(0.0).powi(2) + (y.abs() - half * 0.55).max(0.0).powi(2)).sqrt();
            let a = (half * 0.42 - corner).clamp(0.0, 1.0);
            let k = a * if x * x + y * y < half * half * 0.12 { 1.35 } else { 1.0 };
            [(b as f32 * k).min(255.0 * a) as u8, (g as f32 * k).min(255.0 * a) as u8, (r as f32 * k).min(255.0 * a) as u8, (255.0 * a) as u8]
        })
        .collect();
    let made = Arc::new(picture(size, size, px));
    for plain in [false, true] {
        kept(|k| keep(k, (path.to_owned(), size, plain), Some(made.clone())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yang_lama_tidak_dipakai_dibuang() {
        let mut k = Kept::default();
        let one = |n: usize| Some(Arc::new(picture(1, 1, vec![0; n])));
        keep(&mut k, ("a".into(), 48, false), one(3_000_000));
        k.turn = 5;
        keep(&mut k, ("b".into(), 48, false), one(1_500_000));
        keep(&mut k, ("c".into(), 48, false), one(1_500_000));
        let mut left: Vec<&str> = k.all.keys().map(|k| k.0.as_str()).collect();
        left.sort();
        assert_eq!((left, k.bytes), (vec!["b", "c"], 3_000_000));
        keep(&mut k, ("d".into(), 240, false), one(1_000_000));
        let_go(&mut k, &[240, 96]);
        assert_eq!((k.all.len(), k.bytes), (2, 3_000_000), "hanya yang seukuran itu yang dilepas");
    }
}
