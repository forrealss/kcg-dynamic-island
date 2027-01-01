//! Jendela aplikasi lain: daftarnya, identitasnya, dan perintah untuknya.
use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::{EnhancedStorage::PKEY_AppUserModel_ID, Packaging::Appx::GetApplicationUserModelId},
        System::{Com::CoTaskMemFree, Threading::*},
        UI::{
            Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

/// Letak dalam piksel layar: kiri, atas, lebar, tinggi.
pub type Place = (i32, i32, i32, i32);

#[derive(Clone, PartialEq, Debug)]
pub struct AppWindow {
    pub hwnd: isize,
    /// AppUserModelID; kosong bila tidak ada.
    pub id: String,
    pub path: String,
    pub title: String,
    pub minimized: bool,
    /// Nama perangkat layarnya.
    pub monitor: String,
}

fn h(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

fn each(mut f: impl FnMut(HWND) -> bool) {
    extern "system" fn next(hwnd: HWND, l: LPARAM) -> BOOL {
        let f = unsafe { &mut *(l.0 as *mut &mut dyn FnMut(HWND) -> bool) };
        f(hwnd).into()
    }
    let mut f: &mut dyn FnMut(HWND) -> bool = &mut f;
    let _ = unsafe { EnumWindows(Some(next), LPARAM(&raw mut f as isize)) };
}

/// Jendela yang juga akan muncul di taskbar. Identitasnya diingat, karena mencarinya jauh lebih lama daripada mendaftar jendelanya.
#[derive(Default)]
pub struct AppWindows(HashMap<isize, (u32, String, String)>);

impl AppWindows {
    pub fn read(&mut self) -> Vec<AppWindow> {
        let mut found = vec![];
        each(|w| {
            let hwnd = w.0 as isize;
            if !on_taskbar(hwnd) {
                return true;
            }
            let title = title(hwnd);
            if title.is_empty() {
                return true;
            }
            let process = process_of(hwnd);
            let known = self.0.get(&hwnd).filter(|k| k.0 == process).cloned().unwrap_or_else(|| identify(hwnd, process));
            self.0.insert(hwnd, known.clone());
            found.push(AppWindow { hwnd, id: known.1, path: known.2, title, minimized: minimized(hwnd), monitor: monitor_of(hwnd) });
            true
        });
        self.0.retain(|k, _| found.iter().any(|w: &AppWindow| w.hwnd == *k));
        found
    }
}

/// Jendela yang tampak di satu layar, yang terdepan lebih dulu.
pub fn visible_on(monitor: &str, most: usize) -> Vec<Place> {
    let mut found = vec![];
    each(|w| {
        let hwnd = w.0 as isize;
        if on_taskbar(hwnd) && !minimized(hwnd) && monitor_of(hwnd) == monitor {
            let b = bounds(hwnd);
            if b.2 > 120 && b.3 > 120 {
                found.push(b);
            }
        }
        found.len() < most
    });
    found
}

fn extended(hwnd: isize) -> WINDOW_EX_STYLE {
    WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(h(hwnd), GWL_EXSTYLE) } as u32)
}

/// Aturan yang sama dengan taskbar: tampak, tidak dimiliki jendela lain, dan ada di desktop virtual ini.
pub fn on_taskbar(hwnd: isize) -> bool {
    unsafe {
        if !IsWindowVisible(h(hwnd)).as_bool() {
            return false;
        }
        let style = extended(hwnd);
        if !style.contains(WS_EX_APPWINDOW) && (style.0 & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).0 != 0 || GetWindow(h(hwnd), GW_OWNER).is_ok_and(|o| !o.is_invalid())) {
            return false;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h(hwnd), DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4).is_err() || cloaked == 0
    }
}
/// Jendela teratas yang memiliki kotak dialog ini, atau jendela itu sendiri.
pub fn owner_of(hwnd: isize) -> isize {
    unsafe { GetAncestor(h(hwnd), GA_ROOTOWNER).0 as isize }
}
pub fn process_of(hwnd: isize) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(h(hwnd), Some(&mut process)) };
    process
}
pub fn activate(hwnd: isize) {
    unsafe {
        if minimized(hwnd) {
            let _ = ShowWindowAsync(h(hwnd), SW_RESTORE);
        }
        // Dialog yang sedang terbuka milik jendela ini yang harus maju, bukan jendela di belakangnya.
        let popup = GetLastActivePopup(h(hwnd));
        let _ = SetForegroundWindow(if !popup.is_invalid() && IsWindowVisible(popup).as_bool() { popup } else { h(hwnd) });
    }
}
pub fn minimize(hwnd: isize) {
    let _ = unsafe { ShowWindowAsync(h(hwnd), SW_MINIMIZE) };
}
pub fn maximize(hwnd: isize) {
    let _ = unsafe { ShowWindowAsync(h(hwnd), if maximized(hwnd) { SW_RESTORE } else { SW_MAXIMIZE }) };
}
pub fn maximized(hwnd: isize) -> bool {
    unsafe { IsZoomed(h(hwnd)).as_bool() }
}
pub fn minimized(hwnd: isize) -> bool {
    unsafe { IsIconic(h(hwnd)).as_bool() }
}
pub fn exists(hwnd: isize) -> bool {
    unsafe { IsWindow(Some(h(hwnd))).as_bool() }
}
pub fn shown(hwnd: isize) -> bool {
    unsafe { IsWindowVisible(h(hwnd)).as_bool() && !minimized(hwnd) }
}
pub fn topmost(hwnd: isize) -> bool {
    extended(hwnd).contains(WS_EX_TOPMOST)
}
pub fn set_topmost(hwnd: isize, on: bool) {
    let _ = unsafe { SetWindowPos(h(hwnd), Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
}
/// Menaruh jendela tepat di belakang jendela lain; ikut selalu di atas bila jendela itu juga.
pub fn place_below(hwnd: isize, above: isize) {
    let _ = unsafe { SetWindowPos(h(hwnd), Some(h(above)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}
/// Sama seperti menekan tombol silang: aplikasinya masih bisa bertanya soal pekerjaan yang belum disimpan.
/// Salah bila Windows menolaknya, yaitu untuk aplikasi yang berjalan sebagai administrator.
pub fn close(hwnd: isize) -> bool {
    unsafe { PostMessageW(Some(h(hwnd)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)).is_ok() || !exists(hwnd) }
}
/// Mengembalikan fokus ke jendela yang tadi dipakai. Yang sudah ditutup, diperkecil, atau tersembunyi diganti jendela terdepan.
pub fn hand_back(before: isize) {
    super::window::activate(h(if shown(before) { before } else { front() }));
}
/// Jendela aplikasi lain yang paling depan; 0 bila semuanya diperkecil.
fn front() -> isize {
    let (mut found, mine) = (0, unsafe { GetCurrentProcessId() });
    each(|w| {
        let hwnd = w.0 as isize;
        if minimized(hwnd) || !on_taskbar(hwnd) || process_of(hwnd) == mine {
            return true;
        }
        found = hwnd;
        false
    });
    found
}

/// Batas jendela yang terlihat mata, tanpa bingkai bayangannya.
pub fn bounds(hwnd: isize) -> Place {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h(hwnd), DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32).is_err() {
            let _ = GetWindowRect(h(hwnd), &mut r);
        }
    }
    (r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// Menaruh jendela di separuh area kerja monitornya. Menunggu aplikasinya, jadi dijalankan di thread sendiri.
pub fn snap(hwnd: isize, left: bool) {
    std::thread::spawn(move || unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if IsHungAppWindow(h(hwnd)).as_bool() || !GetMonitorInfoW(MonitorFromWindow(h(hwnd), MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            return;
        }
        if maximized(hwnd) || minimized(hwnd) {
            let _ = ShowWindow(h(hwnd), SW_RESTORE);
        }
        // Bingkai yang tidak terlihat dihitung supaya jendelanya benar-benar rapat ke tepi.
        let mut o = RECT::default();
        let _ = GetWindowRect(h(hwnd), &mut o);
        let (seen, work) = (bounds(hwnd), info.rcWork);
        let half = (work.right - work.left) / 2;
        let x = if left { work.left } else { work.left + half };
        let (l, t, r, b) = (seen.0 - o.left, seen.1 - o.top, o.right - seen.0 - seen.2, o.bottom - seen.1 - seen.3);
        let _ = SetWindowPos(h(hwnd), None, x - l, work.top - t, half + l + r, work.bottom - work.top + t + b, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    });
}

pub fn title(hwnd: isize) -> String {
    let mut text = [0u16; 256];
    // Membaca judul yang disimpan Windows, tanpa menunggu aplikasinya menjawab.
    let n = unsafe { InternalGetWindowText(h(hwnd), &mut text) };
    String::from_utf16_lossy(&text[..n.max(0) as usize])
}
pub fn class_of(hwnd: isize) -> String {
    let mut text = [0u16; 128];
    let n = unsafe { GetClassNameW(h(hwnd), &mut text) };
    String::from_utf16_lossy(&text[..n.max(0) as usize])
}
/// Jendela ini desktopnya sendiri.
pub fn is_desktop(hwnd: isize) -> bool {
    matches!(class_of(hwnd).as_str(), "Progman" | "WorkerW")
}
/// Pengguna masih di desktop: yang aktif desktopnya sendiri, atau panel HanzDeck yang selalu di atas.
pub fn on_desktop(front: isize) -> bool {
    is_desktop(front) || front != 0 && topmost(front) && process_of(front) == unsafe { GetCurrentProcessId() }
}
/// Desktop sedang berada di depan jendela ini, misalnya setelah Win+D.
pub fn behind_desktop(window: isize) -> bool {
    unsafe {
        let mut at = GetTopWindow(None).unwrap_or_default();
        for _ in 0..2000 {
            let hwnd = at.0 as isize;
            if hwnd == 0 || hwnd == window {
                return false;
            }
            let mut r = RECT::default();
            if IsWindowVisible(at).as_bool() && is_desktop(hwnd) && GetWindowRect(at, &mut r).is_ok() && r.right - r.left > 400 {
                return true;
            }
            at = GetWindow(at, GW_HWNDNEXT).unwrap_or_default();
        }
        false
    }
}
pub fn monitor_of(hwnd: isize) -> String {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let found = unsafe { GetMonitorInfoW(MonitorFromWindow(h(hwnd), MONITOR_DEFAULTTONEAREST), (&raw mut info).cast()) };
    if !found.as_bool() {
        return String::new();
    }
    String::from_utf16_lossy(&info.szDevice).trim_end_matches('\0').to_owned()
}

/// Identitas dan program jendela ini, misalnya untuk nama aplikasi di bar atas.
pub fn identity(hwnd: isize) -> (String, String) {
    let (_, id, path) = identify(hwnd, process_of(hwnd));
    (id, path)
}
fn identify(hwnd: isize, owner: u32) -> (u32, String, String) {
    let (mut id, mut process) = (window_id(hwnd), owner);
    unsafe {
        // Aplikasi Store dibungkus jendela milik ApplicationFrameHost; programnya ada di jendela anaknya.
        if class_of(hwnd) == "ApplicationFrameWindow"
            && let Ok(child) = FindWindowExW(Some(h(hwnd)), None, w!("Windows.UI.Core.CoreWindow"), None)
        {
            process = process_of(child.0 as isize);
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else { return (owner, id, String::new()) };
        let (mut text, mut n) = ([0u16; 1024], 1024);
        let path = if QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut n).is_ok() { String::from_utf16_lossy(&text[..n as usize]) } else { String::new() };
        if id.is_empty() {
            n = 1024;
            if GetApplicationUserModelId(handle, &mut n, Some(PWSTR(text.as_mut_ptr()))).is_ok() {
                id = String::from_utf16_lossy(&text[..(n as usize).saturating_sub(1)]);
            }
        }
        let _ = CloseHandle(handle);
        (owner, id, path)
    }
}
fn window_id(hwnd: isize) -> String {
    unsafe {
        let read = || -> Result<String> {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(h(hwnd))?;
            let text = windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc(&store.GetValue(&PKEY_AppUserModel_ID)?)?;
            let out = text.to_string().unwrap_or_default();
            CoTaskMemFree(Some(text.0.cast()));
            Ok(out)
        };
        read().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jendela_terbaca_tanpa_menyentuhnya() {
        // Hanya bentuknya yang diperiksa; isi layar pengguna tidak pernah dicetak.
        let all = AppWindows::default().read();
        assert!(all.iter().all(|w| exists(w.hwnd) && !w.title.is_empty() && !w.monitor.is_empty()));
        assert!(!on_taskbar(0) && title(0).is_empty() && !exists(0));
    }
}
