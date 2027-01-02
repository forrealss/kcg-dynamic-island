//! Berkas program ini sendiri: dijalankan lagi, dan diganti versi yang lebih baru.
use crate::{
    core::safe::{patient, write},
    win::program::hold,
};
use std::{
    fs,
    io::{self, ErrorKind, Read},
    path::{Path, PathBuf},
    process::Command,
};

// Versi lama memakai kedua argumen ini untuk memulai versi barunya, jadi bentuknya tidak boleh berubah.

/// Diikuti nomor proses lama yang ditunggu sampai selesai.
pub const AFTER: &str = "--lanjut";

/// Diikuti bagian Pengaturan yang dibuka lagi.
pub const OPEN: &str = "--buka";

/// Diikuti folder data selain yang biasa.
pub const DATA: &str = "--data";

/// Argumen yang mengikuti nama ini.
pub fn value<'a>(arguments: &'a [String], name: &str) -> Option<&'a str> {
    arguments.iter().position(|a| a == name).and_then(|i| arguments.get(i + 1)).map(String::as_str)
}

/// Di sebelah programnya, misalnya "kcgnotch.exe.lama".
fn beside(exe: &Path, tail: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(".");
    name.push(tail);
    PathBuf::from(name)
}

/// Foldernya bisa ditulis, dan programnya bukan hasil membangun sendiri, yang diperbarui dengan membangunnya lagi.
pub fn replaceable(exe: &Path) -> bool {
    if !exe.is_file() || exe.parent().is_none_or(|f| f.join("deps").is_dir()) {
        return false;
    }
    let test = beside(exe, "uji");
    let ok = fs::write(&test, b"").is_ok();
    let _ = fs::remove_file(test);
    ok
}

/// Mengganti programnya dengan `new`, lalu menjalankannya lewat `start`. `same` memeriksa berkas yang sudah ditulis ke
/// disk; yang tidak cocok tidak pernah dijalankan. Bila salah satu langkahnya gagal, program lama dikembalikan.
pub fn replace(exe: &Path, new: &[u8], same: impl Fn(&[u8]) -> bool, start: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let fresh = beside(exe, "baru");
    let done = swap(exe, &fresh, new, same, start);
    if done.is_err() {
        let _ = fs::remove_file(fresh);
    }
    done
}

fn swap(exe: &Path, fresh: &Path, new: &[u8], same: impl Fn(&[u8]) -> bool, start: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    write(fresh, new)?;
    // Ditahan sejak dicocokkan sampai dijalankan, jadi isinya tidak bisa ditukar di antaranya.
    let mut held = hold(fresh)?;
    let mut data = Vec::with_capacity(new.len());
    held.read_to_end(&mut data)?;
    if !same(&data) {
        return Err(ErrorKind::InvalidData.into());
    }
    // Program yang sedang berjalan boleh diganti nama, tetapi baru bisa dihapus setelah selesai.
    let old = (1..100).map(|i| beside(exe, &if i == 1 { "lama".into() } else { format!("lama{i}") })).find(|p| fs::remove_file(p).is_ok() || !p.exists()).ok_or(ErrorKind::AlreadyExists)?;
    patient(20, || fs::rename(exe, &old))?;
    patient(20, || fs::rename(fresh, exe)).and_then(|()| start()).inspect_err(|_| {
        let _ = fs::rename(exe, fresh);
        let _ = patient(20, || fs::rename(&old, exe));
    })
}

/// Membuang sisa penggantian sebelumnya; salah bila program lamanya masih ada yang memakai.
pub fn sweep(exe: &Path) -> bool {
    let (Some(folder), Some(name)) = (exe.parent(), exe.file_name().and_then(|n| n.to_str())) else { return true };
    let Ok(files) = fs::read_dir(folder) else { return true };
    let ours = |f: &str| f.strip_prefix(name).is_some_and(|t| t == ".baru" || t == ".uji" || t.strip_prefix(".lama").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())));
    files.flatten().filter(|f| f.file_name().to_str().is_some_and(ours)).fold(true, |all, f| fs::remove_file(f.path()).is_ok() && all)
}

/// Folder data bawaan di dalam `base`. Yang sudah punya data dari sebelum aplikasinya berganti nama tetap memakai foldernya yang lama.
pub fn data_folder(base: &Path, now: &str, before: &str) -> PathBuf {
    let (now, before) = (base.join(now), base.join(before));
    if !now.is_dir() && before.is_dir() { before } else { now }
}

/// Menjalankan programnya tanpa menunggunya.
pub fn start(exe: &Path, arguments: &[String]) -> io::Result<()> {
    Command::new(exe).args(arguments).spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use crate::win::program::wait;
    use std::cell::Cell;

    fn folder(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("kcgnotch-program-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }
    fn names(folder: &Path) -> Vec<String> {
        let mut all: Vec<_> = fs::read_dir(folder).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }
    fn text(p: &Path) -> String {
        fs::read_to_string(p).unwrap()
    }

    #[test]
    fn diganti_lalu_dijalankan_dan_sisanya_dibuang() {
        let dir = folder("ganti");
        let exe = dir.join("kcgnotch.exe");
        fs::write(&exe, "versi lama").unwrap();
        fs::write(dir.join("kcgnotch.exe.lampiran"), "milik pengguna").unwrap();
        let ran = Cell::new(false);
        replace(&exe, b"versi baru", |d| d == b"versi baru", || {
            // Saat dijalankan, isinya sudah yang baru; di Windows juga tidak bisa ditulisi siapa pun.
            ran.set(text(&exe) == "versi baru" && (cfg!(unix) || fs::OpenOptions::new().write(true).open(&exe).is_err()));
            Ok(())
        })
        .unwrap();
        assert!(ran.get());
        assert_eq!(names(&dir), ["kcgnotch.exe", "kcgnotch.exe.lama", "kcgnotch.exe.lampiran"]);
        assert_eq!(text(&dir.join("kcgnotch.exe.lama")), "versi lama");
        assert!(sweep(&exe) && sweep(&exe));
        assert_eq!(names(&dir), ["kcgnotch.exe", "kcgnotch.exe.lampiran"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn yang_gagal_tidak_mengubah_apa_pun() {
        let dir = folder("gagal");
        let exe = dir.join("kcgnotch.exe");
        fs::write(&exe, "versi lama").unwrap();
        let never = || -> io::Result<()> { panic!("berkas yang tidak cocok tidak boleh dijalankan") };
        let kept = |why: &str| assert_eq!((names(&dir), text(&exe).as_str()), (vec!["kcgnotch.exe".to_owned()], "versi lama"), "{why}");
        assert_eq!(replace(&exe, b"lain", |d| d == b"versi baru", never).unwrap_err().kind(), ErrorKind::InvalidData);
        kept("sidiknya tidak cocok");
        assert!(replace(&exe, b"versi baru", |_| true, || Err(ErrorKind::PermissionDenied.into())).is_err());
        kept("Windows menolak menjalankannya");
        // Berkas yang bukan program sungguhan memang tidak bisa dijalankan; macOS mencobanya sebagai skrip.
        #[cfg(not(target_os = "macos"))]
        assert!(replace(&exe, b"versi baru", |_| true, || start(&exe, &[])).is_err());
        kept("bukan program");
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _held = fs::OpenOptions::new().read(true).share_mode(1).open(&exe).unwrap();
            assert!(replace(&exe, b"versi baru", |_| true, never).is_err());
        }
        kept("sedang dipegang program lain");
        fs::create_dir(dir.join("kcgnotch.exe.baru")).unwrap();
        assert!(replace(&exe, b"versi baru", |_| true, never).is_err());
        fs::remove_dir(dir.join("kcgnotch.exe.baru")).unwrap();
        kept("foldernya tidak bisa ditulis");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn data_lama_tetap_dipakai_setelah_berganti_nama() {
        let base = folder("data");
        let chosen = || data_folder(&base, "baru", "lama");
        assert_eq!(chosen(), base.join("baru"), "pemasangan baru");
        fs::create_dir(base.join("lama")).unwrap();
        assert_eq!(chosen(), base.join("lama"));
        fs::create_dir(base.join("baru")).unwrap();
        assert_eq!(chosen(), base.join("baru"), "yang baru didahulukan bila keduanya ada");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn yang_bisa_diperbarui_sendiri() {
        let dir = folder("boleh");
        let exe = dir.join("kcgnotch.exe");
        assert!(!replaceable(&exe), "programnya tidak ada");
        fs::write(&exe, "x").unwrap();
        assert!(replaceable(&exe));
        assert_eq!(names(&dir), ["kcgnotch.exe"], "percobaannya tidak meninggalkan apa-apa");
        fs::create_dir(dir.join("deps")).unwrap();
        assert!(!replaceable(&exe), "hasil membangun sendiri");
        assert!(!replaceable(&std::env::current_exe().unwrap().with_file_name("../kcgnotch.exe")));
        fs::remove_dir_all(dir).unwrap();
    }

    /// Memakai salinan ping.exe di folder sementara sebagai program yang sedang berjalan.
    #[cfg(windows)]
    #[test]
    fn program_yang_sedang_berjalan_bisa_diganti() {
        let dir = folder("jalan");
        let exe = dir.join("kcgnotch.exe");
        let ping = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32").join("PING.EXE");
        fs::copy(&ping, &exe).unwrap();
        let run = |n: &str| Command::new(&exe).args(["-n", n, "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let (mut first, new) = (run("60"), fs::read(&ping).unwrap());
        let second = Cell::new(None);
        replace(&exe, &new, |d| d == new, || {
            second.set(Some(run("60")));
            Ok(())
        })
        .unwrap();
        assert!(first.try_wait().unwrap().is_none(), "yang lama tetap berjalan sampai selesai sendiri");
        assert!(!sweep(&exe) && names(&dir).len() == 2, "yang masih berjalan belum bisa dibuang");
        // Diperbarui lagi sebelum sisa yang pertama sempat dibuang.
        replace(&exe, &new, |_| true, || Ok(())).unwrap();
        assert_eq!(names(&dir), ["kcgnotch.exe", "kcgnotch.exe.lama", "kcgnotch.exe.lama2"]);
        let mut second = second.take().unwrap();
        let from = std::time::Instant::now();
        let id = first.id();
        let end = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            first.kill().unwrap();
            first.wait().unwrap();
        });
        wait(id);
        assert!((150..10_000).contains(&from.elapsed().as_millis()), "ditunggu sampai selesai");
        end.join().unwrap();
        second.kill().unwrap();
        second.wait().unwrap();
        wait(id);
        assert!(patient(20, || if sweep(&exe) { Ok(()) } else { Err(ErrorKind::PermissionDenied.into()) }).is_ok());
        assert_eq!(names(&dir), ["kcgnotch.exe"]);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Di Linux dan macOS berkas program yang sedang berjalan langsung bisa diganti dan dibuang.
    #[cfg(not(windows))]
    #[test]
    fn program_yang_sedang_berjalan_bisa_diganti() {
        let dir = folder("jalan");
        let (exe, sleep) = (dir.join("sleep"), Path::new("/bin/sleep"));
        fs::copy(sleep, &exe).unwrap();
        let (mut first, new) = (Command::new(&exe).arg("60").spawn().unwrap(), fs::read(sleep).unwrap());
        replace(&exe, &new, |d| d == new, || Ok(())).unwrap();
        assert!(first.try_wait().unwrap().is_none(), "yang lama tetap berjalan sampai selesai sendiri");
        assert!(sweep(&exe) && names(&dir) == ["sleep"]);
        assert!(Command::new(&exe).arg("0").status().unwrap().success(), "yang baru bisa dijalankan");
        first.kill().unwrap();
        first.wait().unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}
