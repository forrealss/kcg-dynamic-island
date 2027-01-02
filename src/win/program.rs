//! Berkas program ini sendiri: dijalankan lagi, dan diganti versi yang lebih baru.
use super::window::Handle;
pub use crate::shared::program::*;
use std::{
    fs::{self, OpenOptions},
    io,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::*,
        Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
        Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ, REPLACE_FILE_FLAGS, ReplaceFileW},
        System::{ProcessStatus::EnumProcesses, SystemInformation::GetSystemDirectoryW, Threading::*},
        UI::WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

/// Menunggu proses ini selesai, paling lama 15 detik.
pub fn wait(process: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) {
            WaitForSingleObject(p, 15_000);
            let _ = CloseHandle(p);
        }
    }
}

const SINGLE: PCWSTR = w!("HanzDeckRust.Satu");

/// KCG Notch sudah berjalan, dengan folder data yang biasa.
pub fn running() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, SINGLE).map(|h| CloseHandle(h)).is_ok() }
}
/// Menandai bahwa KCG Notch sedang berjalan; salah bila sudah ada yang lain. Tandanya lepas sendiri saat programnya selesai.
pub fn claim() -> bool {
    unsafe { CreateMutexW(None, false, SINGLE).is_err() || GetLastError() != ERROR_ALREADY_EXISTS }
}
/// Meminta KCG Notch pemilik jendela ini menutup dirinya sendiri, lalu menunggu sampai berkasnya lepas.
/// Salah bila harus dihentikan paksa, None bila prosesnya tidak bisa dibuka.
pub fn stop(window: Handle) -> Option<bool> {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&mut id));
        let process = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, id).ok()?;
        let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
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
pub fn others() -> usize {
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
/// Mengganti `file` dengan `draft` sekaligus, dan menyimpan yang lama di `backup`.
pub fn exchange(file: &Path, draft: &Path, backup: &Path) -> Result<(), String> {
    let text = |p: &Path| HSTRING::from(p.as_os_str());
    unsafe { ReplaceFileW(&text(file), &text(draft), &text(backup), REPLACE_FILE_FLAGS(0), None, None) }.map_err(|e| e.message())
}
/// Angka acak yang aman untuk kunci.
pub fn random(bytes: &mut [u8]) -> io::Result<()> {
    unsafe { BCryptGenRandom(None, bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|e| io::Error::other(e.message()))
}
/// Program curl bawaan Windows.
pub fn curl() -> String {
    let mut path = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    format!(r"{}\curl.exe", String::from_utf16_lossy(&path[..n.min(path.len())]))
}
/// Berkas tersembunyi atau milik sistem.
pub fn hidden(m: &fs::Metadata, _path: &Path) -> bool {
    m.file_attributes() & 6 != 0
}
/// Berkas OneDrive yang belum diunduh: membacanya akan mengunduh diam-diam.
pub fn in_cloud(m: &fs::Metadata) -> bool {
    m.file_attributes() & 0x40_0000 != 0
}
/// Tautan ke folder lain yang bukan pintasan biasa.
pub fn linked(m: &fs::Metadata) -> bool {
    m.file_attributes() & 0x400 != 0
}
/// Folder pengguna.
pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
}
/// Folder data yang dipakai bila tidak ada `--data`.
pub fn default_folder() -> PathBuf {
    data_folder(Path::new(&std::env::var_os("LOCALAPPDATA").unwrap_or_default()), "KCG Notch Rust", "HanzDeck Rust")
}

/// Membuka berkas tanpa mengizinkan siapa pun mengubah isinya selama dibuka.
pub fn hold(path: &Path) -> io::Result<fs::File> {
    OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0).open(path)
}
