#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod clock;
mod core;
mod field;
mod geom;
mod lang;
mod gfx;
mod motion;
mod news;
mod notch;
mod options;
mod pages;
mod parts;
mod settings;
mod theme;
mod ui;
mod win;

pub use field::Field;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM},
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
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
    Today,
    Control,
    Search,
    Chat,
    Translate,
    Music,
    Timer,
    Tasks,
    Notes,
    Calendar,
    Water,
    Shelf,
    Prayer,
    Weather,
    Reminders,
    Notifications,
    Money,
    Prompter,
    Color,
    Ai,
    System,
}

impl Page {
    /// Semua halaman menurut urutan bawaannya, beserta nama dan ikonnya.
    pub const NAV: [(Page, &str, &str); 22] = [
        (Page::Home, "Beranda", "\u{E80F}"),
        (Page::Today, "Hari ini", "\u{E706}"),
        (Page::Control, "Pusat Kontrol", "\u{E9E9}"),
        (Page::Search, "Cari", "\u{E721}"),
        (Page::Chat, "Tanya AI", "\u{E8F2}"),
        (Page::Translate, "Terjemahan", "\u{E8C1}"),
        (Page::Music, "Musik", "\u{E8D6}"),
        (Page::Timer, "Waktu", "\u{E916}"),
        (Page::Tasks, "Tugas", "\u{E9D5}"),
        (Page::Notes, "Catatan", "\u{E70B}"),
        (Page::Calendar, "Kalender", "\u{E787}"),
        (Page::Water, "Air minum", "\u{EB42}"),
        (Page::Shelf, "Rak", "\u{E8C8}"),
        (Page::Prayer, "Ibadah", "\u{E823}"),
        (Page::Weather, "Cuaca", "\u{E753}"),
        (Page::Reminders, "Pengingat", "\u{EA8F}"),
        (Page::Notifications, "Notifikasi", "\u{E91C}"),
        (Page::Money, "Keuangan", "\u{E8C7}"),
        (Page::Prompter, "Prompter", "\u{E8E4}"),
        (Page::Color, "Kamera warna", "\u{E790}"),
        (Page::Ai, "AI coding", "\u{E943}"),
        (Page::System, "Sistem", "\u{E9D9}"),
    ];
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FieldId {
    Task,
    Note,
    /// Kolom milik sebuah fitur, diawali namanya, misalnya "kalender.baru".
    Part(&'static str),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ScrollId {
    Tasks,
    Notes,
    Words,
    Cities,
    Nav,
    Part(&'static str),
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
    AllPages(bool),
    /// Perintah untuk sebuah fitur: nama, perintah, dan satu angka.
    Part(&'static str, &'static str, i64),
    /// Penggeser milik sebuah fitur; nilainya dikirim sebagai 0 sampai 10000.
    PartSlide(&'static str, &'static str),
    /// Tombol di kartu peringatan.
    Answer(usize),
    Pin,
    Dismiss,
    Focus(FieldId),
    Open(&'static str),
    Launch(String),
    Settings,
    WebPlayer,
    // Musik
    Previous,
    Toggle,
    Next,
    Seek,
    LyricAt(i64),
    LyricShift(i32),
    LyricRetry,
    // Pusat Kontrol
    Volume,
    Mute,
    Brightness,
    Wifi(bool),
    Bluetooth(bool),
    Airplane(bool),
    Hotspot(bool),
    Quiet(bool),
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
    Refresh,
}

const SINGLE: windows::core::PCWSTR = w!("HanzDeckRust.Satu");

/// HanzDeck sudah berjalan, dengan folder data yang biasa.
fn running() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, SINGLE).map(|h| CloseHandle(h)).is_ok() }
}

/// Folder data yang dipakai bila tidak ada `--data`.
pub fn default_folder() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("HanzDeck Rust")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Penjaga taskbar dan pemulihannya: tanpa tampilan, dan selesai sendiri.
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [win::taskbar::WATCH, process, folder, original] => return win::taskbar::watch(process.parse().unwrap_or(0), folder.as_ref(), original == "1"),
        [win::taskbar::RECOVER, folder] => return win::taskbar::recover(folder.as_ref(), || PathBuf::from(folder) == default_folder() && running()),
        _ => {}
    }
    // Layanan pembaca kipas, serta pemasang dan penghapusnya, memakai program yang sama.
    if let Some(code) = win::fans::command(&args) {
        std::process::exit(code);
    }
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    // Dimulai lagi oleh dirinya sendiri: yang lama ditunggu dulu, supaya datanya selesai ditulis.
    if let Some(old) = after(win::program::AFTER).and_then(|p| p.to_str()?.parse().ok()) {
        win::program::wait(old);
    }
    // Folder data sendiri berarti salinan yang berdiri sendiri, misalnya untuk mencoba tanpa mengganggu yang sedang dipakai.
    let own = after("--data");
    let single = own.is_none();
    let folder = own.unwrap_or_else(default_folder);
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // Dijalankan dua kali berarti meminta yang sudah berjalan memperlihatkan diri.
        let lock = CreateMutexW(None, false, SINGLE);
        if single && lock.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(hwnd) = FindWindowW(win::window::CLASS, None) {
                let _ = PostMessageW(Some(hwnd), win::window::WM_SHOW, WPARAM(0), LPARAM(0));
            }
            return;
        }
    }
    let run = || {
        // Cadangan yang dipilih pengguna sebelum memulai ulang, sebelum datanya dibuka.
        let applied = core::backups::apply(&folder);
        let mut a = app::App::new(folder)?;
        a.part_mut::<parts::backup::Backup>().into_iter().for_each(|b| b.applied = applied);
        if let Some(section) = after(win::program::OPEN) {
            a.open_options(section.to_str());
        }
        a.run();
        windows::core::Result::Ok(())
    };
    if let Err(e) = run() {
        let _ = std::fs::write(std::env::temp_dir().join("hanzdeck-galat.txt"), e.to_string());
    }
}
