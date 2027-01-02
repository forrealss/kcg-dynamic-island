//! Cadangan harian: satu berkas ZIP berisi catatan, tugas, keuangan, pengingat, kalender, dan pengaturan.
//!
//! Yang rahasia tidak ikut: kunci API dan alamat langganan kalender ada di Credential Manager, dan token Ngoding
//! (`hook-token.txt`) sengaja tidak terdaftar di sini. Cuaca, kurs, dan lirik juga tidak, karena bisa diambil lagi.
use super::{
    money::Money, notes::Notes, reminders::Reminders,
    safe::{patient, write},
    shelf::Shelf, tasks::Tasks, timers::Timers, water::Water,
    zip::{self, Writer},
};
use crate::{
    clock::{DAY, date, day_of, days},
    settings::Settings,
};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::{
    fs,
    io::{self, BufWriter, ErrorKind},
    path::{Path, PathBuf},
};

/// Cadangan yang disimpan; yang lebih tua dihapus.
pub const KEEP: usize = 14;
/// Berbeda dari versi C#, supaya keduanya bisa memakai folder yang sama tanpa saling menghapus.
const PREFIX: &str = "KCG Notch Rust ";
/// Dari sebelum aplikasinya berganti nama; cadangannya tetap dikenali.
const OLD_PREFIX: &str = "HanzDeck Rust ";
const SETTINGS: &str = "pengaturan.json";
/// Basis data versi C#, yang tidak bisa dibaca di sini.
const OTHER: &str = "data.db";
const WAITING: &str = "pulihkan";
const READY: &str = "siap";
/// Batas saat membuka cadangan, supaya berkas yang dibuat-buat tidak memenuhi memori dan disk.
const LARGEST: usize = 256 << 20;

struct Kind {
    name: &'static str,
    /// Isinya bisa dibaca oleh fiturnya.
    fits: fn(&[u8]) -> bool,
    /// Yang tidak ada di cadangan berarti waktu itu memang masih kosong, jadi yang sekarang ikut dikosongkan.
    whole: bool,
}
const fn kind(name: &'static str, fits: fn(&[u8]) -> bool, whole: bool) -> Kind {
    Kind { name, fits, whole }
}
fn is<T: DeserializeOwned>(data: &[u8]) -> bool {
    serde_json::from_slice::<T>(data).is_ok()
}
fn is_settings(data: &[u8]) -> bool {
    std::str::from_utf8(data).is_ok_and(|t| Settings::read(t).is_some())
}

/// Semua berkas yang berisi data pengguna.
const FILES: [Kind; 10] = [
    kind(SETTINGS, is_settings, false),
    kind("tugas.json", is::<Tasks>, true),
    kind("catatan.json", is::<Notes>, true),
    kind("uang.json", is::<Money>, true),
    kind("air.json", is::<Water>, true),
    kind("baterai.json", is::<Vec<Map<String, Value>>>, true),
    kind("pengingat.json", is::<Reminders>, false),
    kind("rak.json", is::<Shelf>, false),
    kind("waktu.json", is::<Timers>, false),
    kind("naskah.txt", |_| true, false),
];
/// Folder yang seluruh berkasnya ikut, menurut jenisnya: salinan kalender, dan pintasan yang disematkan di Dock.
const FOLDERS: [(&str, &str); 2] = [("kalender", "ics"), ("pintasan", if cfg!(target_os = "linux") { "desktop" } else { "lnk" })];

pub fn known(name: &str) -> bool {
    FILES.iter().any(|f| f.name == name)
}

#[derive(Clone, PartialEq, Debug)]
pub struct Backup {
    pub path: PathBuf,
    /// Jam setempat, detik sejak 1970.
    pub at: i64,
    pub size: u64,
}

pub fn default_folder(data: &Path) -> PathBuf {
    data.join("cadangan")
}

/// "2026-12-24 140500"
fn stamp(at: i64) -> String {
    let ((y, m, d), s) = (date(day_of(at)), at.rem_euclid(DAY));
    format!("{y:04}-{m:02}-{d:02} {:02}{:02}{:02}", s / 3600, s / 60 % 60, s % 60)
}
fn time_of(name: &str) -> Option<i64> {
    let text = name.strip_prefix(PREFIX).or_else(|| name.strip_prefix(OLD_PREFIX))?.strip_suffix(".zip")?;
    let n = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let at = days(n(0, 4)?, n(5, 7)?, n(8, 10)?) * DAY + n(11, 13)? * 3600 + n(13, 15)? * 60 + n(15, 17)?;
    (stamp(at) == text).then_some(at)
}

/// Terbaru lebih dulu. Hanya berkas yang namanya dibuat KCG Notch ini yang dihitung.
pub fn list(folder: &Path) -> Vec<Backup> {
    let Ok(files) = fs::read_dir(folder) else { return vec![] };
    let mut all: Vec<Backup> = files
        .flatten()
        .filter_map(|f| {
            let (at, about) = (time_of(f.file_name().to_str()?)?, f.metadata().ok()?);
            about.is_file().then(|| Backup { path: f.path(), at, size: about.len() })
        })
        .collect();
    all.sort_by_key(|b| std::cmp::Reverse(b.at));
    all
}

/// Membuat cadangan baru, lalu membuang yang paling tua. Aman dijalankan di latar belakang selagi datanya dipakai.
/// None berarti datanya sendiri sudah rusak; cadangan lama tidak disentuh.
pub fn create(data: &Path, folder: &Path, now: i64) -> io::Result<Option<Backup>> {
    fs::create_dir_all(folder)?;
    let path = folder.join(format!("{PREFIX}{}.zip", stamp(now)));
    let draft = path.with_extension("zip.tmp");
    let made = fill(data, &draft, now).and_then(|whole| if whole { patient(6, || fs::rename(&draft, &path)).map(|()| true) } else { Ok(false) });
    if !matches!(made, Ok(true)) {
        let _ = fs::remove_file(&draft);
    }
    if !made? {
        return Ok(None);
    }
    for old in list(folder).into_iter().skip(KEEP) {
        let _ = fs::remove_file(old.path);
    }
    let size = fs::metadata(&path)?.len();
    Ok(Some(Backup { path, at: now, size }))
}

fn fill(data: &Path, draft: &Path, now: i64) -> io::Result<bool> {
    let mut zip = Writer::new(BufWriter::new(fs::File::create(draft)?), now);
    for f in &FILES {
        match patient(6, || fs::read(data.join(f.name))) {
            Ok(text) if (f.fits)(&text) => zip.add(f.name, &text)?,
            Ok(_) => return Ok(false),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    for (folder, kind) in FOLDERS {
        for name in names(&data.join(folder), kind) {
            zip.add(&format!("{folder}/{name}"), &patient(6, || fs::read(data.join(folder).join(&name)))?)?;
        }
    }
    zip.finish()?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    Ok(true)
}

/// Nama berkas biasa, jadi tidak bisa menunjuk ke folder lain.
fn plain(name: &str, kind: &str) -> bool {
    let odd = |c: char| c.is_control() || "<>:\"/\\|?*".contains(c);
    !name.contains(odd) && Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case(kind))
}
fn names(folder: &Path, kind: &str) -> Vec<String> {
    let Ok(files) = fs::read_dir(folder) else { return vec![] };
    let mut all: Vec<String> = files.flatten().filter(|f| f.file_type().is_ok_and(|t| t.is_file())).filter_map(|f| f.file_name().into_string().ok()).filter(|n| plain(n, kind)).collect();
    all.sort();
    all
}

fn open(file: &Path) -> Option<Vec<u8>> {
    let about = fs::metadata(file).ok()?;
    (about.is_file() && about.len() <= LARGEST as u64).then(|| fs::read(file).ok()).flatten()
}

/// Isi berkas ini dari cadangan terbaru yang masih utuh, untuk mengganti yang rusak.
pub fn rescue(path: &Path) -> Option<Vec<u8>> {
    let (data, name) = (path.parent()?, path.file_name()?.to_str()?);
    let file = FILES.iter().find(|f| f.name == name)?;
    let chosen = fs::read(data.join(SETTINGS)).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok()).and_then(|s| s["BackupFolder"].as_str().filter(|f| !f.is_empty()).map(PathBuf::from));
    let mut all: Vec<Backup> = chosen.into_iter().chain([default_folder(data)]).flat_map(|f| list(&f)).collect();
    all.sort_by_key(|b| std::cmp::Reverse(b.at));
    all.iter().find_map(|b| {
        let zip = open(&b.path)?;
        zip::entries(&zip)?.iter().find(|e| e.name == name)?.whole(LARGEST).filter(|t| (file.fits)(t))
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Refusal {
    /// Bukan cadangan, atau tidak utuh.
    Broken,
    /// Dibuat versi C#, yang menyimpan datanya dengan cara lain.
    Other,
}

/// Membuka cadangan ke folder tunggu. Datanya sedang dipakai, jadi baru ditukar oleh `apply` saat KCG Notch dimulai lagi.
/// Yang ditolak tidak mengubah apa pun.
pub fn prepare(data: &Path, file: &Path) -> Result<(), Refusal> {
    let done = unpack(&data.join(WAITING), file);
    if done.is_err() {
        discard(data);
    }
    done
}

fn unpack(waiting: &Path, file: &Path) -> Result<(), Refusal> {
    let io = |_: io::Error| Refusal::Broken;
    if waiting.exists() {
        fs::remove_dir_all(waiting).map_err(io)?;
    }
    let bytes = open(file).ok_or(Refusal::Broken)?;
    let all = zip::entries(&bytes).ok_or(Refusal::Broken)?;
    if all.iter().any(|e| e.name == OTHER) {
        return Err(Refusal::Other);
    }
    if !all.iter().any(|e| e.name == SETTINGS) {
        return Err(Refusal::Broken);
    }
    // Hanya nama yang dikenal yang diambil, jadi berkasnya tidak bisa menulis ke tempat lain.
    let mut room = LARGEST;
    for e in &all {
        let fits: fn(&[u8]) -> bool = match FILES.iter().find(|f| f.name == e.name) {
            Some(f) => f.fits,
            None if FOLDERS.iter().any(|(folder, kind)| e.name.strip_prefix(folder).and_then(|n| n.strip_prefix('/')).is_some_and(|n| plain(n, kind))) => |_| true,
            None => continue,
        };
        let text = e.whole(room).filter(|t| fits(t)).ok_or(Refusal::Broken)?;
        room -= text.len();
        let to = waiting.join(&e.name);
        fs::create_dir_all(to.parent().unwrap_or(waiting)).and_then(|()| write(&to, &text)).map_err(io)?;
    }
    write(&waiting.join(READY), b"").map_err(io)
}

/// Membatalkan yang sudah disiapkan.
pub fn discard(data: &Path) {
    let _ = fs::remove_dir_all(data.join(WAITING));
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Applied {
    Nothing,
    Restored,
    /// Ada berkas yang tidak bisa diganti; semuanya dikembalikan seperti semula.
    Failed,
}

/// Menukar data dengan cadangan yang sudah disiapkan. Dipanggil sebelum datanya dibuka.
pub fn apply(data: &Path) -> Applied {
    let waiting = data.join(WAITING);
    if !waiting.is_dir() {
        return Applied::Nothing;
    }
    let ready = waiting.join(READY);
    if !ready.is_file() {
        discard(data); // penyiapannya terhenti di tengah
        return Applied::Nothing;
    }
    // Tandanya dihapus paling akhir: bila komputernya mati di tengah penukaran, saat dibuka lagi diulang dari awal.
    let done = swap(data, &waiting);
    let _ = patient(6, || fs::remove_file(&ready));
    discard(data);
    if done.is_ok() { Applied::Restored } else { Applied::Failed }
}

fn swap(data: &Path, waiting: &Path) -> io::Result<()> {
    let old = waiting.join("lama");
    fs::create_dir_all(&old)?;
    // Semua yang diganti, dan apakah ada penggantinya.
    let mut all: Vec<(String, bool)> = FILES.iter().map(|f| (f, waiting.join(f.name).is_file())).filter(|(f, new)| *new || f.whole).map(|(f, new)| (f.name.to_owned(), new)).collect();
    for (folder, kind) in FOLDERS {
        let found = names(&waiting.join(folder), kind);
        if !found.is_empty() {
            fs::create_dir_all(data.join(folder))?;
            fs::create_dir_all(old.join(folder))?;
        }
        all.extend(found.into_iter().map(|n| (format!("{folder}/{n}"), true)));
    }
    let draft = |name: &str| data.join(format!("{name}.pulih"));
    // Disalin semua ke sebelah yang lama dulu, jadi disk yang penuh ketahuan sebelum ada yang diganti.
    let mut done = all.iter().filter(|x| x.1).try_for_each(|(name, _)| write(&draft(name), &fs::read(waiting.join(name))?));
    // Penukaran yang sudah terjadi: dari mana ke mana.
    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    for (name, new) in &all {
        let to = data.join(name);
        let mut step = |from: PathBuf, to: PathBuf| patient(20, || fs::rename(&from, &to)).map(|()| moved.push((from, to)));
        done = done.and_then(|()| if to.exists() { step(to.clone(), old.join(name)) } else { Ok(()) }).and_then(|()| if *new { step(draft(name), to) } else { Ok(()) });
    }
    if done.is_err() {
        for (from, to) in moved.iter().rev() {
            let _ = patient(20, || fs::rename(to, from));
        }
        for (name, _) in &all {
            let _ = fs::remove_file(draft(name));
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use crate::core::safe;
    use crate::{settings::Store, win::secrets::Secrets};
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;

    const NOW: i64 = 20_811 * DAY + 14 * 3600 + 5 * 60; // 24 Desember 2026, 14.05

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let p = std::env::temp_dir().join(format!("kcgnotch-arsip-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            let d = Dir(p);
            assert!(Store(d.0.clone()).save(SETTINGS, &Settings::default()));
            d
        }
        fn put(&self, name: &str, text: &str) {
            let to = self.0.join(name);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(to, text).unwrap();
        }
        fn get(&self, name: &str) -> Option<String> {
            fs::read_to_string(self.0.join(name)).ok()
        }
        fn note(&self, text: &str) {
            let mut n = Notes::default();
            let id = n.add(0);
            n.update(id, text, 1);
            assert!(Store(self.0.clone()).save("catatan.json", &n));
        }
        fn has(&self, name: &str, text: &str) -> bool {
            self.get(name).is_some_and(|t| t.contains(text))
        }
        fn safe(&self) -> PathBuf {
            default_folder(&self.0)
        }
        fn back_up(&self, now: i64) -> Backup {
            create(&self.0, &self.safe(), now).unwrap().unwrap()
        }
        /// Semua berkas di folder data, tanpa cadangannya.
        fn files(&self) -> Vec<(String, Vec<u8>)> {
            fn walk(at: &Path, root: &Path, out: &mut Vec<(String, Vec<u8>)>) {
                for f in fs::read_dir(at).unwrap().flatten() {
                    let (path, name) = (f.path(), f.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
                    if path.is_dir() && name != "cadangan" { walk(&path, root, out) } else if path.is_file() { out.push((name, fs::read(path).unwrap())) }
                }
            }
            let mut out = vec![];
            walk(&self.0, &self.0, &mut out);
            out.sort();
            out
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn contents(b: &Backup) -> Vec<(String, Vec<u8>)> {
        let zip = fs::read(&b.path).unwrap();
        zip::entries(&zip).unwrap().iter().map(|e| (e.name.clone(), e.whole(LARGEST).unwrap())).collect()
    }
    fn pack(files: &[(&str, &str)]) -> Vec<u8> {
        let mut w = Writer::new(vec![], NOW);
        for (name, text) in files {
            w.add(name, text.as_bytes()).unwrap();
        }
        w.finish().unwrap()
    }

    const KERJA: &str = if cfg!(target_os = "linux") { "pintasan/Kerja é.desktop" } else { "pintasan/Kerja é.lnk" };
    #[test]
    fn semua_data_pengguna_ikut_dan_yang_rahasia_tidak() {
        let d = Dir::new("isi");
        d.note("Belanja susu");
        for (name, text) in [
            ("tugas.json", "{}"), ("uang.json", "{}"), ("air.json", "{}"), ("baterai.json", "[]"), ("pengingat.json", "{}"), ("rak.json", "{}"), ("waktu.json", "{}"),
            ("naskah.txt", "Selamat pagi semua"), ("kalender/a1b2.ics", "BEGIN:VCALENDAR"), (KERJA, "L"),
            // Yang tidak boleh atau tidak perlu ikut.
            ("hook-token.txt", "Authorization: Bearer RAHASIA-NGODING"), ("cuaca.json", "null"), ("kurs.json", "{}"), ("lirik/x.json", "{}"), ("wallpaper/asli.json", "{}"), ("kalender/a1b2.tmp", "x"), ("catatan.rusak", "x"), ("taskbar-asli.txt", "1"), ("menu-mulai.json", "{}"), ("pembaruan.json", "{}"),
        ] {
            d.put(name, text);
        }
        let secrets = Secrets::of(&d.0);
        assert!(secrets.write("ai/Claude", "RAHASIA-KUNCI") && secrets.write("kalender/a1b2", "https://contoh.test/RAHASIA-ALAMAT.ics"));
        let b = d.back_up(NOW);
        assert_eq!((b.path.file_name().unwrap().to_str().unwrap(), b.at, list(&d.safe())), ("KCG Notch Rust 2026-12-24 140500.zip", NOW, vec![b.clone()]));
        let all = contents(&b);
        let names: Vec<&str> = all.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(names, ["pengaturan.json", "tugas.json", "catatan.json", "uang.json", "air.json", "baterai.json", "pengingat.json", "rak.json", "waktu.json", "naskah.txt", "kalender/a1b2.ics", KERJA]);
        assert!(all.iter().all(|x| !String::from_utf8_lossy(&x.1).contains("RAHASIA")));
        assert_eq!(fs::read_dir(d.safe()).unwrap().count(), 1, "tidak ada sisa berkas sementara");
        fs::rename(&b.path, d.safe().join("HanzDeck Rust 2026-12-24 140500.zip")).unwrap();
        assert_eq!(list(&d.safe()).iter().map(|b| b.at).collect::<Vec<_>>(), [NOW], "cadangan dengan nama lama tetap terdaftar");
    }

    /// Fitur baru yang menyimpan data harus didaftarkan di `FILES`, atau di sini beserta alasannya.
    #[test]
    fn tidak_ada_data_yang_terlupa() {
        let skipped = ["cuaca.json", "kurs.json", "asli.json", "pembaruan.json"];
        fn walk(at: &Path, out: &mut Vec<String>) {
            for f in fs::read_dir(at).unwrap().flatten() {
                if f.path().is_dir() {
                    walk(&f.path(), out);
                } else if let Ok(text) = fs::read_to_string(f.path()) {
                    out.extend(text.split("save(\"").skip(1).filter_map(|t| t.split_once('"')).map(|t| t.0.to_owned()).filter(|n| n.ends_with(".json")));
                }
            }
        }
        let mut found = vec![];
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        assert!(found.len() > 15);
        for name in found {
            assert!(known(&name) || skipped.contains(&name.as_str()), "{name} belum ikut dicadangkan");
        }
    }

    #[test]
    fn yang_tertua_dibuang_dan_berkas_orang_lain_tidak_disentuh() {
        let d = Dir::new("putar");
        // Foto pengguna, dan cadangan versi C# di folder yang sama.
        let others = ["KCG Notch foto liburan.zip", "KCG Notch 2020-01-01 120000.zip", "HanzDeck 2020-01-01 120000.zip", "HanzDeck Rust 2020-13-01 120000.zip", "HanzDeck Rust 2020-01-01 120000.zip.bak"];
        others.iter().for_each(|n| d.put(&format!("cadangan/{n}"), "milik orang lain"));
        (0..KEEP as i64 + 3).for_each(|i| drop(d.back_up(NOW + i * DAY)));
        let all = list(&d.safe());
        assert_eq!((all.len(), all[0].at, all[KEEP - 1].at), (KEEP, NOW + (KEEP as i64 + 2) * DAY, NOW + 3 * DAY));
        assert!(others.iter().all(|n| d.safe().join(n).exists()));
    }

    #[test]
    fn data_yang_rusak_tidak_dicadangkan() {
        let d = Dir::new("rusak");
        let good = d.back_up(NOW);
        d.put("uang.json", "{ setengah");
        assert_eq!(create(&d.0, &d.safe(), NOW + DAY).unwrap(), None);
        assert_eq!(list(&d.safe()), [good]);
        assert_eq!(fs::read_dir(d.safe()).unwrap().count(), 1);
        assert!(create(&d.0, &d.0.join("pengaturan.json"), NOW).is_err(), "foldernya tidak bisa ditulis");
    }

    #[test]
    fn dipulihkan_saat_dibuka_lagi_dan_hanya_bila_utuh() {
        let d = Dir::new("pulih");
        d.note("sebelum");
        d.put("pengingat.json", r#"{"items":[]}"#);
        d.put("kalender/a.ics", "lama");
        let b = d.back_up(NOW);
        d.note("sesudah");
        d.put("pengingat.json", "{}");
        d.put("uang.json", r#"{"last":1,"items":[]}"#);
        d.put("rak.json", "{}");
        d.put("kalender/a.ics", "baru");
        d.put("kalender/b.ics", "tetap");
        d.put("hook-token.txt", "token");
        let before = d.files();

        assert_eq!((prepare(&d.0, &b.path), apply(&d.0.join("tidak ada"))), (Ok(()), Applied::Nothing));
        assert!(d.has("catatan.json", "sesudah"), "belum ditukar");
        assert_eq!(apply(&d.0), Applied::Restored);
        assert!(d.has("catatan.json", "sebelum") && !d.has("catatan.json", "sesudah"));
        assert_eq!((d.get("pengingat.json").as_deref(), d.get("kalender/a.ics").as_deref()), (Some(r#"{"items":[]}"#), Some("lama")));
        assert_eq!(d.get("uang.json"), None, "waktu itu belum ada catatan keuangan");
        assert!(d.get("rak.json").is_some() && d.get("kalender/b.ics").is_some() && d.get("hook-token.txt").is_some());
        assert_eq!((apply(&d.0), d.0.join(WAITING).exists()), (Applied::Nothing, false), "hanya sekali");
        assert!(d.files().len() == before.len() - 1, "tidak ada sisa berkas sementara");
    }

    #[test]
    fn yang_bukan_cadangan_ditolak_tanpa_mengubah_apa_pun() {
        let d = Dir::new("tolak");
        d.note("aman");
        let good = fs::read(d.back_up(NOW).path).unwrap();
        let settings = d.get(SETTINGS).unwrap();
        let before = d.files();
        let mut bent = good.clone();
        bent[60] ^= 4;
        let cases: [(&str, &[u8], Refusal); 8] = [
            ("teks", b"bukan zip", Refusal::Broken),
            ("kosong", b"", Refusal::Broken),
            ("terpotong", &good[..good.len() - 30], Refusal::Broken),
            ("satu bita berubah", &bent, Refusal::Broken),
            ("zip biasa", &pack(&[("foto.jpg", "x")]), Refusal::Broken),
            ("isi salah", &pack(&[(SETTINGS, &settings), ("catatan.json", r#"{"items":5}"#)]), Refusal::Broken),
            ("setelan rusak", &pack(&[(SETTINGS, "[]")]), Refusal::Broken),
            ("versi C#", &pack(&[(OTHER, "SQLite format 3"), (SETTINGS, &settings)]), Refusal::Other),
        ];
        let bad = std::env::temp_dir().join(format!("kcgnotch-bukan-cadangan-{}.zip", std::process::id()));
        for (name, bytes, why) in cases {
            fs::write(&bad, bytes).unwrap();
            assert_eq!(prepare(&d.0, &bad), Err(why), "{name}");
            assert_eq!((apply(&d.0), d.files() == before), (Applied::Nothing, true), "{name}");
        }
        fs::remove_file(&bad).unwrap();
        assert_eq!(prepare(&d.0, &bad), Err(Refusal::Broken), "berkasnya tidak ada");
        // Yang sudah siap bisa dibatalkan, dan penyiapan yang terhenti dibuang.
        fs::write(&bad, &good).unwrap();
        prepare(&d.0, &bad).unwrap();
        discard(&d.0);
        assert!(d.files() == before);
        prepare(&d.0, &bad).unwrap();
        fs::remove_file(d.0.join(WAITING).join(READY)).unwrap();
        assert_eq!((apply(&d.0), d.files() == before), (Applied::Nothing, true));
        fs::remove_file(bad).unwrap();
    }

    #[test]
    fn isi_cadangan_tidak_bisa_menulis_ke_luar_foldernya() {
        let d = Dir::new("luar");
        let zip = d.0.join("jahat.zip");
        fs::write(&zip, pack(&[(SETTINGS, "{}"), ("../jahat.txt", "x"), ("kalender/../../jahat.ics", "x"), ("kalender\\..\\jahat.ics", "x"), ("kalender/a.ics:jahat", "x"), ("kalender/jahat.exe", "x"), ("pintasan/jahat.ics", "x"), ("hook-token.txt", "jahat"), ("program.exe", "jahat"), ("kalender/baik.ics", "b")])).unwrap();
        prepare(&d.0, &zip).unwrap();
        fs::remove_file(&zip).unwrap();
        assert_eq!(apply(&d.0), Applied::Restored);
        assert_eq!(d.files().into_iter().map(|f| f.0).collect::<Vec<_>>(), ["kalender/baik.ics", SETTINGS]);
        assert!(!d.0.parent().unwrap().join("jahat.txt").exists() && !d.0.parent().unwrap().join("jahat.ics").exists());
    }

    // Di Linux dan macOS berkas yang sedang dipakai program lain tetap bisa diganti, jadi keadaannya tidak bisa dibuat.
    #[cfg(windows)]
    #[test]
    fn yang_gagal_di_tengah_dikembalikan_semuanya() {
        let d = Dir::new("gagal");
        d.note("sebelum");
        d.put("waktu.json", "{}");
        let b = d.back_up(NOW);
        d.note("sesudah");
        d.put("uang.json", "{}");
        d.put("waktu.json", r#"{"timer":{}}"#);
        let before = d.files();
        prepare(&d.0, &b.path).unwrap();
        // Berkas terakhir dipegang program lain, jadi yang sudah terlanjur diganti harus kembali.
        let hold = fs::OpenOptions::new().read(true).share_mode(1).open(d.0.join("waktu.json")).unwrap();
        assert_eq!(apply(&d.0), Applied::Failed);
        drop(hold);
        assert!(d.files() == before, "{:?}", d.files().iter().map(|f| &f.0).collect::<Vec<_>>());
        assert_eq!(apply(&d.0), Applied::Nothing, "tidak diulang diam-diam setelah pengguna bekerja lagi");
        // Komputer yang mati di tengah penukaran: tandanya masih ada, jadi diulang dari awal.
        prepare(&d.0, &b.path).unwrap();
        fs::create_dir_all(d.0.join(WAITING).join("lama")).unwrap();
        fs::rename(d.0.join("catatan.json"), d.0.join(WAITING).join("lama/catatan.json")).unwrap();
        assert_eq!(apply(&d.0), Applied::Restored);
        assert!(d.has("catatan.json", "sebelum") && d.get("uang.json").is_none() && safe::troubles(&d.0).is_empty());
    }
}
