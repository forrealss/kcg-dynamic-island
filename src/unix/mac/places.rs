//! Folder khusus, Tempat Sampah, dan desktop.
use super::{
    ask, shell,
    sys::{self, ns},
};
use crate::{
    lang::t,
    win::{program, window::Handle},
};
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask, NSUserDefaults};
use std::path::PathBuf;

pub const RECYCLE_BIN: &str = "trash:///";

fn folder(which: NSSearchPathDirectory) -> String {
    if cfg!(test) {
        return String::new();
    }
    autoreleasepool(|_| NSFileManager::defaultManager().URLsForDirectory_inDomains(which, NSSearchPathDomainMask::UserDomainMask).iter().find_map(|u| sys::path(&u))).unwrap_or_default()
}
pub fn downloads() -> String {
    folder(NSSearchPathDirectory::DownloadsDirectory)
}
pub fn documents() -> String {
    folder(NSSearchPathDirectory::DocumentDirectory)
}
/// Folder untuk tangkapan layar: pilihan pengguna di macOS, atau di dalam Pictures. Desktop, tempat bawaannya, butuh izin sendiri.
pub fn screenshots() -> String {
    let own = || {
        autoreleasepool(|_| {
            let set = NSUserDefaults::standardUserDefaults().persistentDomainForName(&ns("com.apple.screencapture"))?;
            set.objectForKey(&ns("location"))?.downcast::<objc2_foundation::NSString>().ok().map(|t| t.stringByExpandingTildeInPath().to_string())
        })
    };
    let pictures = || PathBuf::from(folder(NSSearchPathDirectory::PicturesDirectory)).join("Screenshots").to_string_lossy().into_owned();
    if cfg!(test) { String::new() } else { own().filter(|p| std::path::Path::new(p).is_dir()).unwrap_or_else(pictures) }
}
/// Tanpa izin akses penuh ke disk, macOS menolak membaca isinya; itu dianggap kosong.
pub fn recycle_bin_empty() -> bool {
    let bin = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".Trash");
    cfg!(test) || !std::fs::read_dir(bin).is_ok_and(|d| d.flatten().any(|f| f.file_name() != ".DS_Store"))
}
/// Ditanyakan dulu sebelum benar-benar menghapus.
pub fn empty_recycle_bin(owner: Handle) {
    if ask::agree(owner.0, &format!("{}?", t("Kosongkan Tempat Sampah"))) {
        shell::script("tell application \"Finder\" to empty trash".into());
    }
}
/// Memindahkan ke Tempat Sampah, jadi masih bisa dipulihkan.
pub fn recycle(paths: &[String]) {
    if cfg!(test) {
        return;
    }
    autoreleasepool(|_| {
        for p in paths {
            let _ = NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&sys::file(p), None);
        }
    });
}
/// Menurunkan semua jendela, atau mengembalikannya.
pub fn toggle_desktop() {
    if !cfg!(test) {
        std::thread::spawn(|| program::run("open", &["-a", "Mission Control", "--args", "1"]));
    }
}
