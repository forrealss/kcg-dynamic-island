//! Hubungan ke Linux dan macOS, dengan nama dan tanda tangan yang sama seperti `src/win`. Yang berbeda di tiap sistem ada di `os`.
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod os;
#[cfg(target_os = "macos")]
#[path = "mac/mod.rs"]
mod os;

pub mod appmenus;
pub mod explorer;
pub mod fans;
pub mod home;
pub mod http;
pub mod images;
pub mod keys;
pub mod layer;
pub mod live;
pub mod media;
pub mod pane;
pub mod plain;
pub mod program;
pub mod region;
pub mod secrets;
pub mod sheet;
pub mod svg;
pub mod taskbar;
pub mod time;
pub mod tone;
pub mod window;
pub mod wording;
pub mod words;
pub use os::{appbar, apps, appwindows, ask, audio, bluetooth, brightness, camera, capture, clip, drop, files, film, icons, keyboards, keyhook, net, night, notices, outputs, pdf, places, project, radio, senses, sensors, shell, shortcuts, snapshot, sound, speech, system, tray, user, vault, wallpaper, wifi};
use os::{locale, pictures};

/// COM hanya ada di Windows.
pub fn com_shared() -> bool {
    true
}
pub fn com_alone() -> bool {
    true
}
pub fn com_end() {}
pub fn keep_com() {}
/// Skala layarnya sudah dihitung sendiri.
pub fn sharp() {}

/// Penanda berkas milik macOS; di Linux tidak ada.
fn flagged(m: &std::fs::Metadata, flag: u32) -> bool {
    #[cfg(target_os = "macos")]
    return std::os::macos::fs::MetadataExt::st_flags(m) & flag != 0;
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (m, flag);
        false
    }
}
