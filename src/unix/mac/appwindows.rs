//! Aplikasi yang sedang terbuka. Jendela aplikasi lain tidak bisa diatur satu per satu tanpa izin Aksesibilitas, jadi satu
//! aplikasi mewakili semua jendelanya: nomornya nomor prosesnya yang dibuat negatif. Nomor positif berarti satu jendela sungguhan.
pub use crate::shared::appwindows::*;
use super::{
    view::{self, desk, inner},
    window,
};
use crate::win::window::Handle;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};

fn app(window: isize) -> Option<Retained<NSRunningApplication>> {
    let pid = process_of(window) as i32;
    if cfg!(test) || pid <= 0 { None } else { NSRunningApplication::runningApplicationWithProcessIdentifier(pid) }
}
fn ordinary(a: &NSRunningApplication) -> bool {
    a.activationPolicy() == NSApplicationActivationPolicy::Regular && !a.isTerminated()
}

#[derive(Default)]
pub struct AppWindows;
impl AppWindows {
    pub fn read(&mut self) -> Vec<AppWindow> {
        if cfg!(test) {
            return vec![];
        }
        let seen = window::seen();
        let of = |a: &NSRunningApplication| {
            let pid = a.processIdentifier();
            let at = seen.iter().find(|w| w.pid == pid && w.layer == 0).map(|w| w.at);
            let monitor = at.map(|b| window::monitor_at(((b[0] + b[2]) / 2, (b[1] + b[3]) / 2)).device).unwrap_or_default();
            let id = a.bundleIdentifier().map_or_else(String::new, |t| t.to_string());
            AppWindow { hwnd: -(pid as isize), id, path: window::program_path(pid), title: a.localizedName().map_or_else(String::new, |t| t.to_string()), minimized: a.isHidden(), monitor }
        };
        autoreleasepool(|_| NSWorkspace::sharedWorkspace().runningApplications().iter().filter(|a| ordinary(a)).map(|a| of(&a)).filter(|w| w.hwnd < 0 && !w.title.is_empty()).collect())
    }
}
pub fn on_taskbar(window: isize) -> bool {
    window < 0 && autoreleasepool(|_| app(window).is_some_and(|a| ordinary(&a)))
}
/// Jendela teratas yang memiliki kotak dialog ini, atau jendela itu sendiri.
pub fn owner_of(window: isize) -> isize {
    window
}
pub fn process_of(window: isize) -> u32 {
    match window {
        0 => 0,
        w if w < 0 => -w as u32,
        w if view::is_own(w) => std::process::id(),
        w => window::one(w).map_or(0, |s| s.pid as u32),
    }
}
pub fn activate(window: isize) {
    window::activate(Handle(window));
}
/// Di Mac yang disembunyikan seluruh aplikasinya.
pub fn minimize(window: isize) {
    autoreleasepool(|_| app(window).is_some_and(|a| a.hide()));
}
pub fn maximize(_window: isize) {}
pub fn maximized(_window: isize) -> bool {
    false
}
pub fn minimized(window: isize) -> bool {
    window < 0 && autoreleasepool(|_| app(window).is_some_and(|a| a.isHidden()))
}
pub fn exists(window: isize) -> bool {
    view::is_own(window) || autoreleasepool(|_| app(window).is_some_and(|a| !a.isTerminated()))
}
pub fn shown(window: isize) -> bool {
    match desk().and_then(|d| d.window(window)) {
        Some(w) => w.isVisible(),
        None => exists(window) && !minimized(window),
    }
}
pub fn topmost(window: isize) -> bool {
    view::is_own(window)
}
pub fn set_topmost(_window: isize, _on: bool) {}
/// Menaruh jendela sendiri tepat di belakang jendela lain.
pub fn place_below(window: isize, above: isize) {
    window::place_below(Handle(window), Handle(above));
}
/// Meminta aplikasinya berhenti; ia masih bisa bertanya soal pekerjaan yang belum disimpan.
pub fn close(window: isize) -> bool {
    autoreleasepool(|_| app(window).is_none_or(|a| a.terminate()))
}
/// Mengembalikan fokus ke yang tadi dipakai. Yang sudah ditutup atau disembunyikan diganti aplikasi yang terakhir aktif.
pub fn hand_back(before: isize) {
    activate(if shown(before) { before } else { -(view::before() as isize) });
}
/// Batas jendela yang terlihat mata, tanpa bayangannya; untuk aplikasi, jendelanya yang paling depan.
pub fn bounds(window: isize) -> Place {
    if let Some(w) = desk().and_then(|d| d.window(window)) {
        return inner(w.frame(), view::scale(), view::tall());
    }
    let pid = -window as i32;
    let found = if window < 0 { window::seen().into_iter().find(|w| w.pid == pid && w.layer == 0) } else { window::one(window) };
    found.map_or_else(Place::default, |w| (w.at[0], w.at[1], w.at[2] - w.at[0], w.at[3] - w.at[1]))
}
pub fn snap(_window: isize, _left: bool) {}
pub fn title(window: isize) -> String {
    let own = || desk().and_then(|d| d.window(window)).map(|w| w.title().to_string());
    autoreleasepool(|_| own().or_else(|| app(window)?.localizedName().map(|t| t.to_string())).unwrap_or_default())
}
/// Pengenal aplikasinya, misalnya "com.apple.finder".
pub fn class_of(window: isize) -> String {
    autoreleasepool(|_| app(window).and_then(|a| a.bundleIdentifier()).map(|t| t.to_string()).unwrap_or_default())
}
/// Jendela ini desktopnya sendiri.
pub fn is_desktop(window: isize) -> bool {
    window == 0
}
/// Pengguna masih di desktop: yang aktif desktopnya sendiri, atau panel KCG Notch yang selalu di atas.
pub fn on_desktop(front: isize) -> bool {
    is_desktop(front) || view::is_own(front)
}
/// Desktop sedang berada di depan jendela ini.
pub fn behind_desktop(_window: isize) -> bool {
    false
}
pub fn monitor_of(window: isize) -> String {
    let (l, t, w, h) = bounds(window);
    if w > 0 { window::monitor_at((l + w / 2, t + h / 2)).device } else { String::new() }
}
