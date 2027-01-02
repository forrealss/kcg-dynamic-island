//! Aplikasi yang terpasang, dan cara membuka apa saja.
pub use crate::shared::apps::*;
use super::{
    ask::{self, Mark},
    sys::{self, ns},
};
use crate::{core::search::fold, lang::f};
use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_foundation::{NSArray, NSBundle, NSError, NSFileManager, NSURL};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

/// Awalan alamat aplikasi; sisanya pengenalnya, misalnya "com.apple.Safari", atau letaknya bila tidak punya.
pub const FOLDER: &str = "app:";

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// Membaca semuanya menurut namanya; dipanggil dari thread sendiri.
pub fn read() -> Vec<Installed> {
    if cfg!(test) {
        return vec![];
    }
    let mut all = vec![];
    for folder in ["/Applications".into(), home().join("Applications"), "/System/Applications".into(), "/System/Library/CoreServices/Applications".into()] {
        collect(&folder, 2, &mut all);
    }
    all.extend(about(Path::new("/System/Library/CoreServices/Finder.app")));
    all.sort_by_cached_key(|a| fold(&a.name));
    let mut seen = std::collections::HashSet::new();
    all.retain(|a| seen.insert(a.target.clone()));
    all
}
/// Sebagian aplikasi ada di dalam folder pembuatnya, misalnya Utilities.
fn collect(folder: &Path, deep: u32, all: &mut Vec<Installed>) {
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = e.path();
        if is_app(&path) {
            all.extend(about(&path));
        } else if deep > 0 && path.is_dir() && !e.file_name().to_string_lossy().starts_with('.') {
            collect(&path, deep - 1, all);
        }
    }
}
fn is_app(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"))
}
/// Nama terjemahannya seperti di Finder, pengenalnya, dan berkas programnya.
pub fn about(path: &Path) -> Option<Installed> {
    autoreleasepool(|_| {
        let place = ns(&path.to_string_lossy());
        let bundle = NSBundle::bundleWithPath(&place)?;
        let name = NSFileManager::defaultManager().displayNameAtPath(&place).to_string();
        let name = name.strip_suffix(".app").unwrap_or(&name).to_owned();
        let id = bundle.bundleIdentifier().map_or_else(|| path.to_string_lossy().into_owned(), |t| t.to_string());
        let program = bundle.executablePath().map_or_else(String::new, |t| t.to_string());
        (!name.is_empty()).then(|| Installed { name, target: format!("{FOLDER}{id}"), path: program })
    })
}
/// Folder .app dari alamat aplikasi, atau yang memuat berkas program ini.
pub fn bundle_of(target: &str) -> Option<PathBuf> {
    if let Some(id) = target.strip_prefix(FOLDER) {
        if id.starts_with('/') {
            return Some(id.into());
        }
        return autoreleasepool(|_| sys::path(&*NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&ns(id))?)).map(PathBuf::from);
    }
    Path::new(target).ancestors().find(|p| is_app(p)).map(Path::to_path_buf)
}

// ---------------------------------------------------------------- membuka

/// Yang benar-benar dibuka untuk sebuah alamat.
#[derive(Debug, PartialEq)]
enum Goal {
    /// Aplikasi menurut alamatnya.
    App(String),
    /// Berkas ini diperlihatkan di foldernya.
    Show(String),
    Path(String),
    Web(String),
}
/// Halaman Pengaturan Sistem untuk halaman Pengaturan Windows ini; kosong berarti halaman utamanya.
fn settings(page: &str) -> &'static str {
    match page {
        "display" | "nightlight" => "com.apple.Displays-Settings.extension",
        "network" | "network-status" => "com.apple.Network-Settings.extension",
        "network-vpn" => "com.apple.NetworkExtensionSettingsUI.NESettingsUIExtension",
        "network-wifi" => "com.apple.wifi-settings-extension",
        "bluetooth" => "com.apple.BluetoothSettings",
        "sound" => "com.apple.Sound-Settings.extension",
        "batterysaver" | "powersleep" => "com.apple.Battery-Settings.extension",
        "regionlanguage" => "com.apple.Localization-Settings.extension",
        "dateandtime" => "com.apple.Date-Time-Settings.extension",
        "yourinfo" => "com.apple.Users-Groups-Settings.extension",
        "notifications" | "privacy-notifications" => "com.apple.Notifications-Settings.extension",
        "privacy-webcam" => "com.apple.preference.security?Privacy_Camera",
        "privacy-microphone" => "com.apple.preference.security?Privacy_Microphone",
        "storagesense" => "com.apple.settings.Storage",
        "startupapps" => "com.apple.LoginItems-Settings.extension",
        "personalization-background" => "com.apple.Wallpaper-Settings.extension",
        "personalization-colors" => "com.apple.Appearance-Settings.extension",
        "lockscreen" => "com.apple.Lock-Screen-Settings.extension",
        "mousetouchpad" => "com.apple.Trackpad-Settings.extension",
        "typing" => "com.apple.Keyboard-Settings.extension",
        "printers" => "com.apple.Print-Scan-Settings.extension",
        "windowsupdate" => "com.apple.Software-Update-Settings.extension",
        "about" => "com.apple.SystemProfiler.AboutExtension",
        "privacy-location" => "com.apple.preference.security?Privacy_LocationServices",
        _ => "",
    }
}
/// Kode bersamanya menyebut program dan halaman pengaturan dengan nama di Windows.
fn goal(target: &str, arguments: &str, home: &Path) -> Goal {
    let app = |id: &str| Goal::App(format!("{FOLDER}{id}"));
    if let Some(page) = target.strip_prefix("ms-settings:") {
        return Goal::Web(format!("x-apple.systempreferences:{}", settings(page)));
    }
    match target.to_lowercase().as_str() {
        "explorer.exe" => {
            let file = arguments.strip_prefix("/select,").map(|p| p.trim_matches('"'));
            return file.map_or_else(|| app("com.apple.finder"), |p| Goal::Show(p.to_owned()));
        }
        "taskmgr.exe" => return app("com.apple.ActivityMonitor"),
        "wt.exe" => return app("com.apple.Terminal"),
        "calc.exe" => return app("com.apple.calculator"),
        _ => {}
    }
    if target.starts_with(FOLDER) {
        return Goal::App(target.to_owned());
    }
    if target == super::places::RECYCLE_BIN {
        return Goal::Path(home.join(".Trash").to_string_lossy().into_owned());
    }
    if let Some(rest) = target.strip_prefix("~/") {
        return Goal::Path(home.join(rest).to_string_lossy().into_owned());
    }
    // Skema alamat: huruf, angka, dan beberapa tanda sampai titik dua.
    let scheme = target.split_once(':').is_some_and(|(s, _)| s.len() > 1 && s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')));
    if scheme {
        Goal::Web(target.to_owned())
    } else if target.to_lowercase().starts_with("www.") {
        Goal::Web(format!("https://{target}"))
    } else {
        Goal::Path(target.to_owned())
    }
}

/// Membuka aplikasi, folder, berkas, atau alamat, tanpa menahan pemanggilnya. Yang tidak bisa dibuka dijelaskan ke pengguna.
pub fn open(target: &str, arguments: &str) {
    open_or(target, arguments, || {});
}
/// Seperti `open`; `failed` dijalankan di thread latar bila tidak bisa dibuka.
pub fn open_or(target: &str, arguments: &str, failed: impl FnOnce() + Send + 'static) {
    if cfg!(test) {
        return;
    }
    let (target, arguments) = (target.to_owned(), arguments.to_owned());
    std::thread::spawn(move || {
        if let Err(why) = autoreleasepool(|_| launch(goal(&target, &arguments, &home()), &arguments)) {
            failed();
            ask::tell(0, &format!("{}\n{why}", f("Tidak bisa membuka {0}.", &[&target])), Mark::Warning);
        }
    });
}
fn launch(goal: Goal, arguments: &str) -> Result<(), String> {
    let (space, set) = (NSWorkspace::sharedWorkspace(), NSWorkspaceOpenConfiguration::configuration());
    let (done, answer) = reply();
    match goal {
        Goal::App(target) => {
            let place = bundle_of(&target).filter(|p| p.exists()).ok_or_else(String::new)?;
            let app = sys::file(&place.to_string_lossy());
            // Yang dititipkan berupa alamat atau berkas dibuka dengan aplikasi itu; selain itu argumen biasa.
            match Some(arguments.trim()).filter(|a| !a.is_empty()).map(|a| (a, address(a))) {
                Some((_, Some(url))) => space.openURLs_withApplicationAtURL_configuration_completionHandler(&NSArray::from_slice(&[&*url]), &app, &set, Some(&done)),
                other => {
                    if let Some((a, _)) = other {
                        set.setArguments(&NSArray::from_retained_slice(&a.split_whitespace().map(ns).collect::<Vec<_>>()));
                    }
                    space.openApplicationAtURL_configuration_completionHandler(&app, &set, Some(&done));
                }
            }
        }
        Goal::Show(file) => {
            if !Path::new(&file).exists() {
                return Err(String::new());
            }
            space.activateFileViewerSelectingURLs(&NSArray::from_slice(&[&*sys::file(&file)]));
            return Ok(());
        }
        Goal::Path(file) => space.openURL_configuration_completionHandler(&sys::file(&file), &set, Some(&done)),
        Goal::Web(text) => space.openURL_configuration_completionHandler(&*NSURL::URLWithString(&ns(&text)).ok_or_else(String::new)?, &set, Some(&done)),
    }
    finish(&answer)
}
fn address(text: &str) -> Option<Retained<NSURL>> {
    if Path::new(text).is_absolute() { Path::new(text).exists().then(|| sys::file(text)) } else { text.contains("://").then(|| NSURL::URLWithString(&ns(text))).flatten() }
}
type Done = RcBlock<dyn Fn(*mut NSRunningApplication, *mut NSError)>;
/// Jawabannya datang di thread lain: kosong bila berhasil, atau sebab gagalnya.
fn reply() -> (Done, Receiver<Option<String>>) {
    let (to, answer) = channel();
    let done = RcBlock::new(move |_: *mut NSRunningApplication, problem: *mut NSError| {
        let _ = to.send(unsafe { problem.as_ref() }.map(|p| p.localizedDescription().to_string()));
    });
    (done, answer)
}
/// Aplikasi yang lambat dibuka tidak dianggap gagal.
fn finish(answer: &Receiver<Option<String>>) -> Result<(), String> {
    answer.recv_timeout(Duration::from_secs(60)).ok().flatten().map_or(Ok(()), Err)
}
/// Membuka berkas dengan aplikasi tertentu. Salah bila aplikasinya tidak menerimanya.
pub fn open_files(id: &str, files: &[String]) -> bool {
    if cfg!(test) {
        return false;
    }
    autoreleasepool(|_| {
        let Some(app) = bundle_of(&format!("{FOLDER}{id}")).map(|p| sys::file(&p.to_string_lossy())) else { return false };
        let urls: Vec<_> = files.iter().map(|f| sys::file(f)).collect();
        let (done, answer) = reply();
        NSWorkspace::sharedWorkspace().openURLs_withApplicationAtURL_configuration_completionHandler(&NSArray::from_retained_slice(&urls), &app, &NSWorkspaceOpenConfiguration::configuration(), Some(&done));
        finish(&answer).is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alamat_windows_diartikan() {
        let of = |t: &str, a: &str| goal(t, a, Path::new("/Users/a"));
        assert_eq!(of("ms-settings:sound", ""), Goal::Web("x-apple.systempreferences:com.apple.Sound-Settings.extension".into()));
        assert_eq!(of("ms-settings:", ""), Goal::Web("x-apple.systempreferences:".into()));
        assert_eq!(of("explorer.exe", "/select,\"/Users/a/b c.png\""), Goal::Show("/Users/a/b c.png".into()));
        assert_eq!((of("explorer.exe", ""), of("calc.exe", "")), (Goal::App("app:com.apple.finder".into()), Goal::App("app:com.apple.calculator".into())));
        assert_eq!((of("trash:///", ""), of("~/Unduhan", "")), (Goal::Path("/Users/a/.Trash".into()), Goal::Path("/Users/a/Unduhan".into())));
        assert_eq!((of("https://contoh.id", ""), of("www.contoh.id", ""), of("mailto:a@contoh.id", "")), (Goal::Web("https://contoh.id".into()), Goal::Web("https://www.contoh.id".into()), Goal::Web("mailto:a@contoh.id".into())));
        assert_eq!((of("/tmp/a: b", ""), of("app:com.apple.Safari", "")), (Goal::Path("/tmp/a: b".into()), Goal::App("app:com.apple.Safari".into())));
    }

    #[test]
    fn halaman_yang_bisa_dicari_punya_padanan() {
        for p in crate::core::search::pages::all() {
            assert!(!settings(p.address).is_empty(), "{}", p.address);
        }
    }

    #[test]
    fn folder_aplikasi_dari_programnya() {
        assert_eq!(bundle_of("/Applications/A.app/Contents/MacOS/a"), Some("/Applications/A.app".into()));
        assert_eq!((bundle_of("app:/Applications/B.app"), bundle_of("/usr/bin/true")), (Some("/Applications/B.app".into()), None));
    }
}
