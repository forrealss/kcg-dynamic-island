//! Berkas data dibaca dan ditulis dengan hati-hati. Yang rusak disisihkan lalu diganti isi cadangan terakhir, dan yang
//! sedang dipegang program lain tidak ditimpa dengan yang kosong.
use super::backups;
use std::{
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// Tidak bisa dibuka, jadi isinya hanya di memori dan yang di disk tidak disentuh.
    Locked,
    /// Rusak, dan sudah diganti isi cadangan terakhir.
    Rescued,
    /// Rusak, dan tidak ada cadangan yang bisa dipakai, jadi dimulai dari kosong.
    Reset,
    /// Perubahannya tidak bisa disimpan, misalnya karena disknya penuh.
    Unsaved,
}

/// Yang belum dikabarkan ke pengguna.
static NEWS: Mutex<Vec<(PathBuf, Trouble)>> = Mutex::new(vec![]);
/// Yang tidak bisa dibuka; tidak ditulisi sampai aplikasinya dibuka lagi.
static LOCKED: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);

fn of<T>(all: &Mutex<Vec<T>>) -> std::sync::MutexGuard<'_, Vec<T>> {
    all.lock().unwrap_or_else(|e| e.into_inner())
}
fn note(path: &Path, what: Trouble) {
    // Cuaca dan kurs bisa diambil lagi, jadi hanya data pengguna yang dikabarkan.
    if path.file_name().and_then(|n| n.to_str()).is_some_and(backups::known) {
        of(&NEWS).push((path.to_owned(), what));
    }
}
/// Yang terjadi pada berkas di folder ini sejak terakhir ditanyakan, beserta namanya.
pub fn troubles(folder: &Path) -> Vec<(String, Trouble)> {
    let mut all = of(&NEWS);
    if all.is_empty() {
        return vec![];
    }
    let (mine, rest) = std::mem::take(&mut *all).into_iter().partition(|n| n.0.parent() == Some(folder));
    *all = rest;
    mine.into_iter().filter_map(|(path, what)| Some((path.file_name()?.to_str()?.to_owned(), what))).collect()
}
/// Ada data di folder ini yang tidak bisa dibuka.
pub fn locked(folder: &Path) -> bool {
    of(&LOCKED).iter().any(|p| p.parent() == Some(folder))
}

/// Pemindai virus atau pencadangan bisa memegang berkasnya sebentar, jadi dicoba beberapa kali.
pub fn patient<T>(tries: u64, work: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for i in 1..tries {
        match work() {
            Err(e) if e.kind() != ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(20 * i)),
            done => return done,
        }
    }
    work()
}

/// Isi berkas yang rusak disimpan di sebelahnya dengan nama ini.
pub fn aside(path: &Path) -> PathBuf {
    path.with_extension("rusak")
}

/// Membaca satu berkas data. None bila belum ada, atau tidak ada isi yang bisa dipakai.
pub fn load<T>(path: &Path, read: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
    // Bila sudah ada yang terkunci, yang lain tidak ditunggu lama lagi supaya aplikasinya tetap cepat terbuka.
    let tries = if locked(path.parent().unwrap_or(path)) { 3 } else { 20 };
    let data = match patient(tries, || fs::read(path)) {
        Ok(data) => data,
        Err(e) => {
            if e.kind() != ErrorKind::NotFound {
                of(&LOCKED).push(path.to_owned());
                note(path, Trouble::Locked);
            }
            return None;
        }
    };
    if let Some(found) = read(&data) {
        return Some(found);
    }
    let _ = fs::rename(path, aside(path));
    let saved = backups::rescue(path).and_then(|old| Some((read(&old)?, old)));
    note(path, if saved.is_some() { Trouble::Rescued } else { Trouble::Reset });
    let (found, old) = saved?;
    save(path, &old);
    Some(found)
}

/// Ditulis ke berkas sementara dulu, supaya mati listrik di tengah jalan tidak menghapus data lama.
pub fn save(path: &Path, data: &[u8]) -> bool {
    if of(&LOCKED).iter().any(|p| p == path) {
        return false;
    }
    let draft = path.with_extension("baru");
    let ok = patient(6, || write(&draft, data).and_then(|()| fs::rename(&draft, path))).is_ok();
    if !ok {
        note(path, Trouble::Unsaved);
    }
    ok
}

/// Menulis sampai ke disk, supaya listrik padam tidak menyisakan berkas kosong.
pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut f = fs::File::create(path)?;
    f.write_all(data)?;
    f.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{core::notes::Notes, settings::Store};
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;

    fn folder(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("kcgnotch-data-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }
    /// Membuat berkasnya tidak bisa dibuka siapa pun selama nilainya hidup.
    #[cfg(windows)]
    fn shut(path: &Path) -> fs::File {
        fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap()
    }
    #[cfg(unix)]
    fn shut(path: &Path) -> Shut {
        fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0)).unwrap();
        Shut(path.to_owned())
    }
    #[cfg(unix)]
    struct Shut(PathBuf);
    #[cfg(unix)]
    impl Drop for Shut {
        fn drop(&mut self) {
            fs::set_permissions(&self.0, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        }
    }
    fn write_note(store: &Store, text: &str) {
        let mut n: Notes = store.load("catatan.json");
        let id = n.add(0);
        n.update(id, text, 1);
        assert!(store.save("catatan.json", &n));
    }
    fn notes(store: &Store) -> Vec<String> {
        let mut all: Vec<_> = store.load::<Notes>("catatan.json").items.into_iter().map(|n| n.text).collect();
        all.sort();
        all
    }

    #[test]
    fn yang_rusak_diganti_cadangan_terakhir_yang_masih_utuh() {
        let dir = folder("rusak");
        let store = Store(dir.clone());
        let safe = backups::default_folder(&dir);
        store.save("pengaturan.json", &crate::settings::Settings::default());
        write_note(&store, "a lama");
        backups::create(&dir, &safe, 1_000_000).unwrap().unwrap();
        write_note(&store, "b baru");
        backups::create(&dir, &safe, 2_000_000).unwrap().unwrap();
        let newest = backups::create(&dir, &safe, 3_000_000).unwrap().unwrap();
        fs::write(newest.path, "cadangan ini rusak").unwrap();
        assert!(troubles(&dir).is_empty());

        fs::write(dir.join("catatan.json"), "{ setengah jadi").unwrap();
        assert_eq!(notes(&store), ["a lama", "b baru"]);
        assert_eq!(fs::read_to_string(dir.join("catatan.rusak")).unwrap(), "{ setengah jadi");
        assert_eq!(troubles(&dir), [("catatan.json".into(), Trouble::Rescued)]);
        assert_eq!((notes(&store).len(), troubles(&dir)), (2, vec![]), "sudah ditulis lagi ke disk, dan dikabarkan sekali saja");

        // Isinya JSON yang sah, tetapi bukan catatan.
        fs::write(dir.join("catatan.json"), r#"{"items":5}"#).unwrap();
        assert_eq!(notes(&store).len(), 2);
        // Yang tidak pernah dicadangkan dimulai dari kosong, dan data yang bisa diambil lagi tidak perlu dikabarkan.
        troubles(&dir);
        fs::write(dir.join("uang.json"), [0xFF, 0xFE, 0]).unwrap();
        fs::write(dir.join("kurs.json"), "x").unwrap();
        let _: crate::core::money::Money = store.load("uang.json");
        let _: Vec<u8> = store.load("kurs.json");
        assert_eq!(troubles(&dir), [("uang.json".into(), Trouble::Reset)]);
        assert!(dir.join("uang.rusak").exists() && dir.join("kurs.rusak").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn yang_tidak_bisa_dibuka_tidak_ditimpa() {
        let dir = folder("kunci");
        let store = Store(dir.clone());
        write_note(&store, "aman");
        let hold = shut(&dir.join("catatan.json"));
        assert!(notes(&store).is_empty() && locked(&dir));
        assert_eq!(troubles(&dir), [("catatan.json".into(), Trouble::Locked)]);
        drop(hold);
        assert!(!store.save("catatan.json", &Notes::default()), "isinya belum pernah terbaca, jadi tidak boleh diganti");
        assert!(store.save("tugas.json", &5), "yang lain tetap bisa disimpan");
        assert!(fs::read_to_string(dir.join("catatan.json")).unwrap().contains("aman"));
        fs::remove_dir_all(dir).unwrap();
    }

    // Di Linux dan macOS berkas yang sedang dipakai program lain tetap bisa diganti.
    #[cfg(windows)]
    #[test]
    fn gagal_menyimpan_dikabarkan_dan_yang_sebentar_dipegang_ditunggu() {
        let dir = folder("simpan");
        let store = Store(dir.clone());
        write_note(&store, "satu");
        let hold = || fs::OpenOptions::new().read(true).share_mode(1).open(dir.join("catatan.json")).unwrap();
        let (file, wait) = (hold(), Duration::from_millis(60));
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            drop(file);
        });
        assert!(store.save("catatan.json", &Notes::default()) && troubles(&dir).is_empty());
        let file = hold();
        assert!(!store.save("catatan.json", &Notes::default()));
        drop(file);
        assert_eq!(troubles(&dir), [("catatan.json".into(), Trouble::Unsaved)]);
        fs::remove_dir_all(dir).unwrap();
    }
}
