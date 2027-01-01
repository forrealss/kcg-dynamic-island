//! Ikon aplikasi dan berkas seperti di Explorer. Dibaca di thread sendiri, karena berkas jaringan bisa sangat lambat.
//!
//! `get` langsung mengembalikan ikon yang sudah ada. Bila belum, `None`, lalu fitur yang meminta dikabari lewat
//! `News::Part(nama, Ready)` begitu ikonnya siap; notch digambar ulang dengan sendirinya.
use crate::{
    core::pixels,
    geom::Rect,
    gfx::Picture,
    news::{Link, News},
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::*,
        Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES,
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::Shell::*,
    },
    core::{HSTRING, Result},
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
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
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
    unsafe { CoUninitialize() };
}

fn keep(k: &mut Kept, key: Key, picture: Option<Arc<Picture>>) {
    k.bytes += picture.as_ref().map_or(0, |p| p.pixels.len());
    k.all.insert(key, (picture, k.turn));
    while k.bytes > MOST || k.all.len() > 600 {
        let Some(old) = k.all.iter().min_by_key(|e| e.1.1).map(|e| e.0.clone()) else { break };
        k.bytes -= k.all.remove(&old).and_then(|p| p.0).map_or(0, |p| p.pixels.len());
    }
}

/// Gambar dengan nomor yang tidak pernah terpakai lagi.
pub fn picture(w: u32, h: u32, pixels: Vec<u8>) -> Picture {
    static NEXT: AtomicU64 = AtomicU64::new(1 << 61);
    Picture { w, h, pixels, id: NEXT.fetch_add(1, Ordering::Relaxed) }
}

/// E_PENDING: datanya belum siap.
const PENDING: u32 = 0x8000_000A;
/// Membaca langsung; dipanggil dari thread yang COM-nya sudah disiapkan sebagai STA.
pub fn read(path: &str, size: u32, icon_only: bool) -> Option<Picture> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let side = size as i32;
        let flags = if icon_only { SIIGBF_BIGGERSIZEOK | SIIGBF_ICONONLY } else { SIIGBF_BIGGERSIZEOK };
        let mut wait = 20;
        let bitmap = loop {
            match item.GetImage(SIZE { cx: side, cy: side }, flags) {
                Ok(b) => break b,
                // Saat diminta beberapa thread sekaligus untuk pertama kali, Windows menjawab "belum siap".
                Err(e) if e.code().0 as u32 == PENDING && wait < 1000 => {
                    std::thread::sleep(std::time::Duration::from_millis(wait));
                    wait *= 2;
                }
                Err(_) => return None,
            }
        };
        let found = pixels_of(bitmap);
        let _ = DeleteObject(bitmap.into());
        let (w, h, mut px) = found.ok()?;
        pixels::settle_alpha(&mut px);
        let small = pixels::fit((w, h), size);
        Some(picture(small.0, small.1, pixels::shrink(&px, (w, h), small)))
    }
}

pub fn size_of_bitmap(bitmap: HBITMAP) -> Option<(u32, u32)> {
    let mut info = BITMAP::default();
    let ok = unsafe { GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut info).cast())) } != 0;
    (ok && info.bmWidth > 0 && info.bmHeight > 0).then_some((info.bmWidth as u32, info.bmHeight as u32))
}
/// Lebar, tinggi, dan piksel BGRA sebuah bitmap Windows.
pub fn pixels_of(bitmap: HBITMAP) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h) = size_of_bitmap(bitmap).ok_or_else(windows::core::Error::empty)?;
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
        ..Default::default()
    };
    let mut px = vec![0u8; w as usize * h as usize * 4];
    let lines = unsafe {
        let dc = GetDC(None);
        let n = GetDIBits(dc, bitmap, 0, h, Some(px.as_mut_ptr().cast()), &mut header, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        n
    };
    if lines == 0 { Err(windows::core::Error::empty()) } else { Ok((w, h, px)) }
}

/// Nama jenis berkas seperti di Explorer, dalam bahasa Windows.
pub fn type_name(path: &str) -> String {
    let mut info = SHFILEINFOW::default();
    let ok = unsafe { SHGetFileInfoW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME) };
    if ok == 0 { String::new() } else { String::from_utf16_lossy(info.szTypeName.split(|c| *c == 0).next().unwrap_or_default()) }
}

/// Gambar mini atau ikon besar, dan nama jenisnya; menunggu sampai selesai, jadi hanya dari thread latar.
pub fn describe(path: &str, size: u32) -> (Option<Picture>, String) {
    if cfg!(test) {
        return (None, "Berkas contoh".into());
    }
    let path = path.to_owned();
    let work = move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let found = (read(&path, size, false), type_name(&path));
        CoUninitialize();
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
    }

    #[test]
    #[ignore = "membaca ikon program bawaan Windows"]
    fn ikon_program_bawaan() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let p = read(r"C:\Windows\System32\notepad.exe", 48, true).unwrap();
        assert!(p.w == 48 && p.h == 48 && p.pixels.chunks(4).any(|p| p[3] == 255) && p.pixels.chunks(4).any(|p| p[3] == 0));
        assert!(!type_name(r"C:\Windows\System32\notepad.exe").is_empty());
        assert!(read(r"C:\tidak ada.exe", 48, false).is_none());
    }
}
