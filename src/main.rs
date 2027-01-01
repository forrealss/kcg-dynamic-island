#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod clock;
mod core;
mod field;
mod geom;
mod gfx;
mod motion;
mod news;
mod notch;
mod pages;
mod settings;
mod theme;
mod ui;
mod win;

pub use field::Field;
use serde::{Deserialize, Serialize};
use settings::{Look, Slot};
use std::path::PathBuf;
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM},
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            Threading::CreateMutexW,
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            WindowsAndMessaging::{FindWindowW, PostMessageW},
        },
    },
    core::w,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Page {
    Home,
    Control,
    Music,
    Timer,
    Tasks,
    Notes,
    Prayer,
    Weather,
    System,
    /// Dibuka lewat tombol roda gigi, tidak ada di baris navigasi.
    Settings,
}

impl Page {
    pub const NAV: [(Page, &str, &str); 9] = [
        (Page::Home, "Beranda", "\u{E80F}"),
        (Page::Control, "Pusat Kontrol", "\u{E9E9}"),
        (Page::Music, "Musik", "\u{E8D6}"),
        (Page::Timer, "Waktu", "\u{E916}"),
        (Page::Tasks, "Tugas", "\u{E9D5}"),
        (Page::Notes, "Catatan", "\u{E70B}"),
        (Page::Prayer, "Salat", "\u{E823}"),
        (Page::Weather, "Cuaca", "\u{E753}"),
        (Page::System, "Sistem", "\u{E9D9}"),
    ];
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FieldId {
    Task,
    Note,
    City,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ScrollId {
    Tasks,
    Notes,
    Words,
    Cities,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clockwork {
    Timer,
    Pomodoro,
    Stopwatch,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Daya {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// Semua yang bisa dilakukan lewat klik.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Nav(Page),
    Pin,
    Dismiss,
    Focus(FieldId),
    Open(&'static str),
    // Musik
    Previous,
    Toggle,
    Next,
    Seek,
    LyricAt(i64),
    LyricShift(i64),
    LyricRetry,
    // Pusat Kontrol
    Volume,
    Mute,
    Brightness,
    Wifi(bool),
    Bluetooth(bool),
    Light(bool),
    WinKey(u16),
    PowerMenu(bool),
    Power(Daya),
    // Waktu
    Kind(Clockwork),
    Preset(i64),
    AddMinutes(i64),
    Run,
    Reset,
    Extra,
    // Tugas dan catatan
    Done(u64, bool),
    EditTask(u64),
    RemoveTask(u64),
    Undo,
    NewNote,
    OpenNote(u64),
    CopyNote,
    RemoveNote,
    // Kota
    PickCity(bool),
    City(usize),
    Refresh,
    // Pengaturan
    Look(Look),
    Accent(u32),
    Scale(u32),
    ByClick(bool),
    LeftSlot(Slot),
    RightSlot(Slot),
    HideFullscreen(bool),
    LyricsOnline(bool),
    PrayerAlerts(bool),
    Early(i64),
    Hijri(i64),
    Startup(bool),
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    // Folder data sendiri berarti salinan yang berdiri sendiri, misalnya untuk mencoba tanpa mengganggu yang sedang dipakai.
    let own = after("--data");
    let single = own.is_none();
    let folder = own.unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("HanzDeck Rust"));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // Dijalankan dua kali berarti meminta yang sudah berjalan memperlihatkan diri.
        let lock = CreateMutexW(None, false, w!("HanzDeckRust.Satu"));
        if single && lock.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(hwnd) = FindWindowW(win::window::CLASS, None) {
                let _ = PostMessageW(Some(hwnd), win::window::WM_SHOW, WPARAM(0), LPARAM(0));
            }
            return;
        }
    }
    if let Err(e) = app::App::new(folder).map(|mut a| a.run()) {
        let _ = std::fs::write(std::env::temp_dir().join("hanzdeck-galat.txt"), e.to_string());
    }
}
