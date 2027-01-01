//! Dijalankan tanpa tampilan saat HanzDeck dihapus atau akan diperbarui: menutup yang masih berjalan, lalu mengembalikan semua
//! yang pernah diubah di luar foldernya sendiri.
use crate::{
    default_folder,
    parts::{coding, wallpaper},
    win::{secrets::Secrets, shell, taskbar, window},
};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::*,
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            ProcessStatus::EnumProcesses,
            Threading::*,
        },
        UI::WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
    },
    core::PWSTR,
};

/// Mengembalikan semuanya; diikuti `--data` tanpa nama folder, pengaturan, tugas, catatan, dan API key ikut dihapus.
const CLEAN: &str = "--bersihkan";
/// Hanya menutup HanzDeck yang sedang berjalan, misalnya sebelum diperbarui.
const QUIT: &str = "--tutup";

/// Hasilnya kode keluar program, atau None bila perintahnya bukan urusan berkas ini.
pub fn command(args: &[String], folder: &Path) -> Option<i32> {
    match args.first()?.as_str() {
        // 2 berarti baru saja ditutup, jadi pemasang tahu harus membukanya lagi.
        QUIT => Some(if stop(folder).is_some() {
            leave();
            2
        } else {
            0
        }),
        CLEAN => Some(run(folder, args.last().is_some_and(|a| a == "--data"))),
        _ => None,
    }
}

fn run(folder: &Path, data: bool) -> i32 {
    let usual = folder == default_folder();
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut steps: Vec<Box<dyn FnOnce() -> bool>> = vec![
        Box::new(|| {
            let answered = stop(folder) != Some(false);
            leave();
            answered
        }),
        Box::new(|| taskbar::undo(folder)),
        // Salinan dengan folder data sendiri tidak pernah didaftarkan, jadi milik yang asli tidak disentuh.
        Box::new(move || !usual || shell::set_starts(false)),
        Box::new(|| coding::clean(folder)),
        Box::new(|| {
            if !cfg!(test) {
                wallpaper::undo(folder);
            }
            true
        }),
    ];
    if data {
        steps.push(Box::new(|| {
            Secrets::of(folder).delete_all();
            true
        }));
        steps.push(Box::new(move || delete(folder, usual).is_ok()));
    }
    // Satu langkah yang gagal tidak boleh membatalkan langkah lainnya.
    let clean = steps.into_iter().fold(true, |clean, step| step() & clean);
    i32::from(!clean)
}

/// Meminta HanzDeck dengan folder data ini menutup dirinya sendiri, lalu menunggu sampai berkasnya lepas.
/// None bila memang tidak sedang berjalan, salah bila harus dihentikan paksa.
fn stop(folder: &Path) -> Option<bool> {
    let hwnd = window::of_folder(folder).filter(|_| !cfg!(test))?;
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut id));
        let process = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, id).ok()?;
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        let answered = WaitForSingleObject(process, 15_000) == WAIT_OBJECT_0;
        if !answered {
            // Tidak menjawab: dihentikan paksa. Penjaganya mengembalikan taskbar.
            let _ = TerminateProcess(process, 1);
            WaitForSingleObject(process, 5_000);
        }
        let _ = CloseHandle(process);
        Some(answered)
    }
}

/// Proses lain dari berkas program yang sama, misalnya penjaga taskbar yang masih memulihkannya.
fn others() -> usize {
    let image = |id: u32| unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let (mut text, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(process);
        ok.then(|| String::from_utf16_lossy(&text[..n as usize]).to_lowercase())
    };
    let (me, mut all, mut size) = (std::process::id(), vec![0u32; 4096], 0);
    let (Some(mine), Ok(())) = (image(me), unsafe { EnumProcesses(all.as_mut_ptr(), (all.len() * 4) as u32, &mut size) }) else { return 0 };
    all[..size as usize / 4].iter().filter(|id| **id != me && image(**id).is_some_and(|i| i == mine)).count()
}
/// Menunggu sebentar sampai berkas programnya tidak dipakai siapa pun, supaya bisa diganti atau dihapus.
fn leave() {
    for _ in 0..50 {
        if cfg!(test) || others() == 0 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Folder yang ditunjuk sendiri bisa berisi berkas lain, jadi hanya milik HanzDeck yang dihapus di sana.
const FILES: [&str; 17] = ["pengaturan", "cuaca", "waktu", "tugas", "catatan", "rak", "air", "uang", "pengingat", "kurs", "baterai", "naskah", "menu-mulai", "hook-token", "taskbar-asli", "galat", "pembaruan"];
const KINDS: [&str; 5] = ["json", "txt", "baru", "rusak", "tmp"];
const FOLDERS: [&str; 7] = ["pintasan", "kalender", "lirik", "wallpaper", "pembaruan", "cadangan", "pulihkan"];

fn delete(folder: &Path, usual: bool) -> std::io::Result<()> {
    if !folder.is_dir() {
        return Ok(());
    }
    if usual && !cfg!(test) {
        return std::fs::remove_dir_all(folder);
    }
    let mut rest = 0;
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let part = |p: Option<&std::ffi::OsStr>| p.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let (stem, kind) = (part(path.file_stem()), part(path.extension()));
        if path.is_dir() && FOLDERS.contains(&part(path.file_name()).as_str()) {
            std::fs::remove_dir_all(path)?;
        } else if path.is_file() && FILES.contains(&stem.as_str()) && KINDS.contains(&kind.as_str()) {
            std::fs::remove_file(path)?;
        } else {
            rest += 1;
        }
    }
    if rest == 0 { std::fs::remove_dir(folder) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("hanzdeck-bersih-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join("wallpaper")).unwrap();
        std::fs::write(p.join("wallpaper").join("asli-0.jpg"), "gambar").unwrap();
        ["pengaturan.json", "tugas.json", "catatan.rusak", "hook-token.txt"].iter().for_each(|f| std::fs::write(p.join(f), "{}").unwrap());
        p
    }

    /// Hanya membaca daftar proses: satu salinan program uji ini dijalankan, lalu terlihat.
    #[test]
    fn proses_dari_berkas_yang_sama_ketahuan() {
        use std::process::{Command, Stdio};
        let mut copy = Command::new(std::env::current_exe().unwrap()).args(["cleanup::tests::salinan_yang_menunggu", "--exact", "--ignored"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let seen = (0..250).any(|_| {
            others() > 0 || {
                std::thread::sleep(std::time::Duration::from_millis(20));
                false
            }
        });
        // Salinannya selesai begitu masukannya ditutup.
        drop(copy.stdin.take());
        assert!(copy.wait().unwrap().success() && seen);
    }
    #[test]
    #[ignore = "dijalankan oleh proses_dari_berkas_yang_sama_ketahuan"]
    fn salinan_yang_menunggu() {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
    }

    #[test]
    fn hanya_milik_hanzdeck_yang_dihapus() {
        let p = folder("hapus");
        ["laporan.docx", "tugas.docx", "pengaturan-lain.json"].iter().for_each(|f| std::fs::write(p.join(f), "milik orang").unwrap());
        std::fs::create_dir(p.join("foto")).unwrap();
        delete(&p, false).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["foto", "laporan.docx", "pengaturan-lain.json", "tugas.docx"]);
        std::fs::remove_dir_all(&p).unwrap();
        delete(&p, false).unwrap();
        let empty = folder("kosong");
        delete(&empty, false).unwrap();
        assert!(!empty.exists(), "folder yang tidak berisi apa-apa lagi ikut dihapus");
    }

    /// Di tes, settings.json milik Claude Code ada di dalam folder sementaranya sendiri.
    #[test]
    fn hook_dilepas_tanpa_menghapus_data() {
        use crate::core::hooks;
        let p = folder("hook");
        let file = p.join("claude").join("settings.json");
        std::fs::create_dir(p.join("claude")).unwrap();
        std::fs::write(&file, hooks::install(Some(r#"{"model":"opus"}"#), "curl.exe", "t.txt").unwrap()).unwrap();
        assert_eq!(command(&["--bersihkan".to_owned()], &p), Some(0));
        let left = std::fs::read_to_string(&file).unwrap();
        assert!(!hooks::installed(&left) && left.contains("opus") && p.join("tugas.json").exists());
        std::fs::remove_dir_all(&p).unwrap();
    }

    /// Di tes, langkah yang menyentuh Windows tidak melakukan apa-apa; yang diuji urutan dan pembagian tugasnya.
    #[test]
    fn data_hanya_dihapus_bila_diminta() {
        let p = folder("data");
        let words = |all: &[&str]| all.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        assert_eq!(command(&words(&["--bersihkan"]), &p), Some(0));
        assert!(p.join("pengaturan.json").exists());
        assert_eq!(command(&words(&["--bersihkan", "--data", "x"]), &p), Some(0));
        assert!(p.join("pengaturan.json").exists(), "nama folder sesudah --data bukan izin menghapus isinya");
        assert_eq!(command(&words(&["--bersihkan", "--data"]), &p), Some(0));
        assert!(!p.exists());
        assert_eq!(command(&words(&["--tutup"]), &p), Some(0));
        assert_eq!((command(&words(&["--mulai"]), &p), command(&[], &p)), (None, None));
    }
}
