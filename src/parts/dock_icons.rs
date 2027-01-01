//! Ikon aplikasi untuk Dock dan Menu Mulai: pilihan pengguna, lalu paket ikon dari folder, lalu ikon asli dari Windows
//! yang pinggiran kosongnya dirapikan.
//!
//! Gambarnya dibuat di latar. Setelah siap, semua fitur dikabari lewat `Part::heard` dengan `icons::Ready`.
use crate::{
    app::App,
    core::docking::{app_id, file_name},
    gfx::Picture,
    news::Link,
    win::{icons, media, svg},
};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

/// Jenis berkas yang bisa menjadi ikon.
pub const TYPES: [&str; 5] = ["svg", "png", "ico", "webp", "jpg"];
/// Batas semua ikon yang diingat, dalam byte.
const MOST: usize = 5_000_000;
const WORKERS: usize = 3;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Key {
    target: String,
    name: String,
    /// Berkas pilihan pengguna, dan folder paket ikonnya; kosong bila tidak ada.
    custom: String,
    pack: String,
    px: u32,
}

/// Gambarnya, atau None bila memang tidak punya ikon; dan kapan terakhir dipakai.
type Made = (Option<Arc<Picture>>, u64);

#[derive(Default)]
struct Kept {
    all: HashMap<Key, Made>,
    turn: u64,
    waiting: VecDeque<Key>,
    asked: Vec<Key>,
    workers: usize,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
/// Kabar "sudah siap" sedang dalam perjalanan; yang siap berurutan cukup dikabarkan sekali.
static TOLD: AtomicBool = AtomicBool::new(false);

fn kept<T>(f: impl FnOnce(&mut Kept) -> T) -> T {
    let mut all = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    f(all.get_or_insert_default())
}

/// Keadaan sebuah ikon.
pub enum Icon {
    /// Sedang dibuat di latar.
    Waiting,
    /// Tidak punya ikon.
    None,
    Ready(Arc<Picture>),
}

/// Ikon sebuah aplikasi, paling besar `px` piksel. `custom` berkas pilihan pengguna; kosong berarti ikon aslinya.
/// Paket ikonnya menurut pengaturan Dock. None selama belum siap.
pub fn dock_icon(a: &App, target: &str, name: &str, custom: &str, px: u32) -> Option<Arc<Picture>> {
    match look(a, target, name, custom, px) {
        Icon::Ready(p) => Some(p),
        _ => None,
    }
}
/// Seperti `dock_icon`, tetapi yang belum siap dibedakan dari yang tidak punya ikon.
pub fn look(a: &App, target: &str, name: &str, custom: &str, px: u32) -> Icon {
    want(&a.link(), Key { target: target.into(), name: name.into(), custom: custom.into(), pack: a.set.dock_icon_folder.clone(), px })
}
/// Gambar dari satu berkas, misalnya logo tombol Mulai pilihan pengguna.
pub fn file(a: &App, path: &str, px: u32) -> Option<Arc<Picture>> {
    if path.is_empty() {
        return None;
    }
    match want(&a.link(), Key { target: String::new(), name: String::new(), custom: path.into(), pack: String::new(), px }) {
        Icon::Ready(p) => Some(p),
        _ => None,
    }
}
/// Melupakan ikon yang gambarnya berubah menurut isinya, misalnya Tempat Sampah.
pub fn forget(target: &str) {
    kept(|k| k.all.retain(|key, _| key.target != target));
}

fn want(link: &Link, key: Key) -> Icon {
    // Di tes ikon pengguna tidak dibaca; gantinya kotak berwarna menurut namanya.
    if cfg!(test) {
        return tested(link, key);
    }
    let (found, start) = kept(|k| {
        k.turn += 1;
        if let Some((pic, used)) = k.all.get_mut(&key) {
            *used = k.turn;
            return (pic.clone().map_or(Icon::None, Icon::Ready), false);
        }
        if !k.asked.contains(&key) {
            k.asked.push(key.clone());
            k.waiting.push_back(key);
        }
        let start = !k.waiting.is_empty() && k.workers < WORKERS;
        k.workers += usize::from(start);
        (Icon::Waiting, start)
    });
    if start {
        let link = link.clone();
        std::thread::spawn(move || work(link));
    }
    found
}

/// Threadnya selesai begitu antreannya habis, jadi tidak ada yang menganggur menahan memori.
fn work(link: Link) {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    while let Some(key) = kept(|k| {
        let next = k.waiting.pop_front();
        k.workers -= usize::from(next.is_none());
        next
    }) {
        let made = make(&key).map(Arc::new);
        kept(|k| {
            k.asked.retain(|a| *a != key);
            k.all.insert(key, (made, k.turn));
            while k.all.values().filter_map(|m| m.0.as_ref()).map(|p| p.pixels.len()).sum::<usize>() > MOST || k.all.len() > 400 {
                let Some(old) = k.all.iter().min_by_key(|e| e.1.1).map(|e| e.0.clone()) else { break };
                k.all.remove(&old);
            }
        });
        if !TOLD.swap(true, Ordering::SeqCst) {
            link.run(|a| {
                TOLD.store(false, Ordering::SeqCst);
                let now = a.now();
                a.each_part(|p, a| p.heard(a, Box::new(icons::Ready), now));
            });
        }
    }
    unsafe { CoUninitialize() };
}

fn make(key: &Key) -> Option<Picture> {
    let chosen = if !key.custom.is_empty() && Path::new(&key.custom).exists() {
        Some(PathBuf::from(&key.custom))
    } else if !key.pack.is_empty() {
        in_pack(&key.pack, &key.name, &key.target)
    } else {
        None
    };
    if let Some(p) = chosen.and_then(|f| from_file(&f, key.px)) {
        return Some(p);
    }
    if key.target.is_empty() {
        return None;
    }
    let first = icons::read(&key.target, key.px, true)?;
    let Some((.., side)) = content(&first) else { return Some(first) };
    // Ikon berpinggiran lebar dibaca lagi lebih besar, supaya sesudah dipotong tetap tajam.
    let larger = (key.px as f32 * first.w.min(first.h) as f32 / side as f32).ceil() as u32;
    let p = icons::read(&key.target, larger.min(256), true).unwrap_or(first);
    Some(match content(&p) {
        Some((x, y, side)) => crop(&p, x, y, side),
        None => p,
    })
}

/// Membaca satu berkas gambar sebesar `px`.
fn from_file(path: &Path, px: u32) -> Option<Picture> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        return svg::read(&std::fs::read_to_string(path).ok()?, px);
    }
    let (w, h, pixels) = media::decode(&std::fs::read(path).ok()?, px).ok()?;
    Some(icons::picture(w, h, pixels))
}

/// Sebagian ikon Windows punya pinggiran kosong lebar, sehingga tampak lebih kecil daripada tetangganya.
/// Kotak isinya: kiri, atas, dan sisinya; None bila sudah memenuhi gambarnya.
fn content(p: &Picture) -> Option<(u32, u32, u32)> {
    let (mut left, mut top, mut right, mut bottom) = (p.w, p.h, 0, 0);
    for (i, _) in p.pixels.chunks_exact(4).enumerate().filter(|x| x.1[3] >= 24) {
        let (x, y) = (i as u32 % p.w, i as u32 / p.w);
        (left, right, top, bottom) = (left.min(x), right.max(x + 1), top.min(y), bottom.max(y + 1));
    }
    if right == 0 {
        return None;
    }
    let whole = p.w.min(p.h);
    let side = (((right - left).max(bottom - top) as f32 * 1.04).ceil() as u32).min(whole);
    if side as f32 >= whole as f32 * 0.95 {
        return None;
    }
    let start = |from: u32, to: u32, long: u32| ((from + to) as i32 - side as i32).div_euclid(2).clamp(0, (long - side) as i32) as u32;
    Some((start(left, right, p.w), start(top, bottom, p.h), side))
}
fn crop(p: &Picture, x: u32, y: u32, side: u32) -> Picture {
    let row = |r: u32| &p.pixels[((r * p.w + x) * 4) as usize..][..side as usize * 4];
    icons::picture(side, side, (y..y + side).flat_map(|r| row(r).iter().copied()).collect())
}

// ---------------------------------------------------------------- paket ikon

/// Nama berkas paket ikon beragam: "chrome", "Google Chrome", atau "google-chrome".
fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
/// Nama yang dicoba untuk sebuah aplikasi, yang paling tepat lebih dulu.
fn guesses(name: &str, target: &str) -> [String; 3] {
    let id = app_id(target).unwrap_or(target).replace('/', "\\");
    let file = file_name(&id);
    let stem = file.rsplit_once('.').map_or(file, |f| f.0);
    let last = id.split(['_', '!']).next().unwrap_or("").rsplit('.').next().unwrap_or("").to_owned();
    [plain(name), plain(stem), plain(&last)]
}

type Pack = Option<(String, Instant, Arc<HashMap<String, PathBuf>>)>;
static PACK: Mutex<Pack> = Mutex::new(None);

fn in_pack(folder: &str, name: &str, target: &str) -> Option<PathBuf> {
    let files = {
        let mut pack = PACK.lock().unwrap_or_else(|e| e.into_inner());
        match &*pack {
            Some((of, at, files)) if of == folder && at.elapsed() < Duration::from_secs(60) => files.clone(),
            _ => {
                let mut found = HashMap::new();
                list(Path::new(folder), 2, &mut 20_000, &mut found);
                let files = Arc::new(found);
                *pack = Some((folder.into(), Instant::now(), files.clone()));
                files
            }
        }
    };
    guesses(name, target).iter().filter(|g| !g.is_empty()).find_map(|g| files.get(g)).cloned()
}
fn list(folder: &Path, deeper: u32, left: &mut u32, found: &mut HashMap<String, PathBuf>) {
    let Ok(all) = std::fs::read_dir(folder) else { return };
    let mut folders = vec![];
    for f in all.flatten() {
        if *left == 0 {
            return;
        }
        *left -= 1;
        let path = f.path();
        if f.file_type().is_ok_and(|t| t.is_dir()) {
            folders.push(path);
        } else if path.extension().is_some_and(|e| TYPES.iter().any(|t| e.eq_ignore_ascii_case(t))) {
            let name = plain(&path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            found.entry(name).or_insert(path);
        }
    }
    if deeper > 0 {
        folders.iter().for_each(|f| list(f, deeper - 1, left, found));
    }
}

#[cfg(not(test))]
fn tested(_: &Link, _: Key) -> Icon {
    Icon::None
}
#[cfg(test)]
fn tested(link: &Link, key: Key) -> Icon {
    if icons::REAL.get() {
        let made = kept(|k| k.all.get(&key).cloned()).unwrap_or_else(|| {
            let made = (make(&key).map(Arc::new), 0);
            kept(|k| k.all.insert(key, made.clone()));
            made
        });
        return made.0.map_or(Icon::None, Icon::Ready);
    }
    if !key.custom.is_empty() || !key.pack.is_empty() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let own = if key.custom.is_empty() { in_pack(&key.pack, &key.name, &key.target) } else { Some(PathBuf::from(&key.custom)) };
        if let Some(p) = own.and_then(|f| from_file(&f, key.px)) {
            return Icon::Ready(Arc::new(p));
        }
    }
    if key.target.is_empty() || key.target.contains("tanpa-ikon") {
        return Icon::None;
    }
    icons::plain(link, "uji", &key.target, key.px).map_or_else(
        || {
            icons::sample(&key.target, key.px);
            icons::plain(link, "uji", &key.target, key.px).map_or(Icon::None, Icon::Ready)
        },
        Icon::Ready,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinggiran_kosong_dipotong() {
        // Isi 20 x 10 di tengah gambar 40 x 40.
        let px = (0..40 * 40u32).flat_map(|i| if (10..30).contains(&(i % 40)) && (15..25).contains(&(i / 40)) { [9, 9, 9, 255] } else { [0; 4] }).collect();
        let p = icons::picture(40, 40, px);
        let (x, y, side) = content(&p).unwrap();
        assert_eq!((x, y, side), (9, 9, 21));
        let small = crop(&p, x, y, side);
        assert!((small.w, small.h) == (21, 21) && small.pixels[(21 * 10 + 1) * 4 + 3] == 255 && small.pixels[3] == 0);
        assert!(content(&icons::picture(8, 8, vec![255; 256])).is_none() && content(&icons::picture(8, 8, vec![0; 256])).is_none());
    }

    /// Hanya aplikasi bawaan Windows, supaya gambar periksanya tidak memuat aplikasi pribadi.
    #[test]
    #[ignore = "membaca ikon bawaan Windows di laptop ini"]
    fn ikon_bawaan_windows_terbaca() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        for target in [r"shell:AppsFolder\Microsoft.Windows.Explorer", "shell:RecycleBinFolder", r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", r"C:\Windows\System32\charmap.exe"] {
            let p = make(&Key { target: target.into(), name: String::new(), custom: String::new(), pack: String::new(), px: 77 }).unwrap();
            let solid = p.pixels.chunks_exact(4).filter(|c| c[3] > 24).count() as f32 / (p.w * p.h) as f32;
            println!("{}: {} x {}, terisi {:.0}%", target.rsplit('\\').next().unwrap(), p.w, p.h, solid * 100.0);
            assert!(p.w >= 32 && solid > 0.3);
        }
    }

    /// Folder dan Tempat Sampah harus terbaca di semua ukuran, juga saat beberapa thread memintanya bersamaan.
    #[test]
    #[ignore = "membaca ikon bawaan Windows di laptop ini"]
    fn ikon_folder_dan_sampah_di_semua_ukuran() {
        let targets = [crate::win::places::downloads(), crate::win::places::RECYCLE_BIN.to_owned()];
        let jobs: Vec<_> = (0..4)
            .map(|n| {
                let targets = targets.clone();
                std::thread::spawn(move || {
                    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                    let mut bad = vec![];
                    for px in (32..200).skip(n).step_by(7) {
                        for (i, target) in targets.iter().enumerate() {
                            if make(&Key { target: target.clone(), name: String::new(), custom: String::new(), pack: String::new(), px }).is_none() {
                                bad.push((i, px));
                            }
                        }
                    }
                    bad
                })
            })
            .collect();
        let bad: Vec<_> = jobs.into_iter().flat_map(|j| j.join().unwrap()).collect();
        assert!(bad.is_empty(), "gagal (0 = Unduhan, 1 = Tempat Sampah), ukuran: {bad:?}");
    }

    #[test]
    fn nama_berkas_paket_ikon() {
        assert_eq!(guesses("Google Chrome", r"shell:AppsFolder\Chrome"), ["googlechrome", "chrome", "chrome"]);
        assert_eq!(guesses("Kalkulator", r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")[2], "windowscalculator");
        assert_eq!(guesses("Editor", r"C:\Alat\My-Editor.exe")[1], "myeditor");
        let folder = std::env::temp_dir().join(format!("hanzdeck-paket-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("apps/48")).unwrap();
        for f in ["google-chrome.svg", "apps/48/My Editor.PNG", "apps/catatan.txt"] {
            std::fs::write(folder.join(f), "x").unwrap();
        }
        let of = |name: &str, target: &str| in_pack(&folder.to_string_lossy(), name, target).map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
        assert_eq!(of("Google Chrome", "x").as_deref(), Some("google-chrome.svg"));
        assert_eq!(of("Lain", r"C:\Alat\My-Editor.exe").as_deref(), Some("My Editor.PNG"));
        assert_eq!(of("Catatan", "y"), None);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
