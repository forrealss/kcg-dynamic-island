//! Jendela notch: berlapis, selalu di atas, dan tidak merebut fokus.
//! Pesan Windows hanya dicatat di antrean; yang mengolahnya lingkaran utama, jadi keadaan aplikasi tidak pernah diubah dari dua tempat.
use crate::gfx::Surface;
use std::{
    cell::RefCell,
    collections::VecDeque,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::*,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Controls::WM_MOUSELEAVE,
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::{KeyboardAndMouse::*, *},
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

pub const CLASS: PCWSTR = w!("HanzDeckRust.Notch");
/// Ada kabar dari thread latar.
pub const WM_NEWS: u32 = WM_APP + 1;
pub const WM_TRAY: u32 = WM_APP + 2;
/// Dikirim aplikasi yang dijalankan kedua kalinya.
pub const WM_SHOW: u32 = WM_APP + 3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Move(i32, i32),
    Leave,
    Down(i32, i32),
    Up(i32, i32),
    /// Klik kanan di notch.
    Right(i32, i32),
    /// Putaran roda, 1 untuk satu langkah ke atas.
    Wheel(f32),
    Key(u16),
    Char(u16),
    Blur,
    Display,
    /// Tema, wallpaper, atau setelan Windows lain berubah.
    Look,
    /// Jendela lain menjadi aktif.
    Foreground(isize),
    /// Kabar dari shell tentang jendela aplikasi: kejadiannya dan jendelanya.
    Shell(u32, isize),
    /// Explorer dimulai ulang; ikon dan tempat yang dipesan di tepi layar hilang.
    Explorer,
    /// Caps Lock baru saja ditekan.
    Caps,
    /// Tombol lain di aplikasi mana pun, dan apakah sedang ditekan; hanya datang bila diminta lewat `hear_keys`.
    Raw(u16, bool),
    /// Pintasan global bernomor ini ditekan.
    Hotkey(i32),
    /// Dari jendela Pengaturan.
    Pane(Pane),
    /// Dari jendela `Layer` dengan nomor ini.
    Layer(isize, Pane),
    News,
    Tray(u32),
    Show,
    Quit,
}

static TASKBAR: AtomicU32 = AtomicU32::new(u32::MAX);
static SHELL: AtomicU32 = AtomicU32::new(u32::MAX);

/// Letak ikon tiap jendela di Dock, tujuan animasi saat jendelanya diperkecil. Dibaca langsung saat Windows bertanya.
pub static ICONS: std::sync::Mutex<Vec<(isize, RECT)>> = std::sync::Mutex::new(vec![]);

/// Kejadian shell yang dipakai: lihat `Input::Shell`.
pub mod shell_event {
    pub const MINIMIZE: u32 = 5;
    pub const FLASH: u32 = 0x8006;
    pub const KNOWN: [u32; 9] = [1, 2, 4, 5, 6, 13, 16, 0x8004, 0x8006];
}
/// Semua tombol diteruskan, bukan hanya Caps Lock.
static RAW: AtomicBool = AtomicBool::new(false);

/// Masukan untuk jendela biasa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pane {
    Move(i32, i32),
    Leave,
    Down(i32, i32),
    Up(i32, i32),
    Double(i32, i32),
    Right(i32, i32),
    Middle(i32, i32),
    Wheel(f32),
    Key(u16),
    Char(u16),
    Paint,
    Blur,
    Close,
    /// Tempat yang dipesan di tepi layar perlu dihitung ulang.
    Moved,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Input>> = const { RefCell::new(VecDeque::new()) };
}

pub fn next() -> Option<Input> {
    QUEUE.with_borrow_mut(|q| q.pop_front())
}
pub fn push(i: Input) {
    QUEUE.with_borrow_mut(|q| {
        // Gerakan mouse yang beruntun cukup diwakili yang terakhir.
        let same = matches!((i, q.back()), (Input::Layer(a, Pane::Move(..)), Some(Input::Layer(b, Pane::Move(..)))) if a == *b) || matches!((i, q.back()), (Input::Move(..), Some(Input::Move(..))) | (Input::Pane(Pane::Move(..)), Some(Input::Pane(Pane::Move(..)))) | (Input::Pane(Pane::Paint), Some(Input::Pane(Pane::Paint))));
        if let (true, Some(last)) = (same, q.back_mut()) {
            *last = i;
            return;
        }
        q.push_back(i);
    });
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Monitor {
    /// Nama perangkatnya, misalnya \\.\DISPLAY1.
    pub device: String,
    pub primary: bool,
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
    /// Area tanpa taskbar: kiri, atas, kanan, bawah.
    pub work: (i32, i32, i32, i32),
    pub dpi: f32,
    pub hz: u32,
}

fn measure(handle: HMONITOR) -> Monitor {
    unsafe {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let _ = GetMonitorInfoW(handle, (&raw mut info).cast());
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let _ = EnumDisplaySettingsW(PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode);
        let (r, w) = (info.monitorInfo.rcMonitor, info.monitorInfo.rcWork);
        Monitor {
            device: String::from_utf16_lossy(info.szDevice.split(|c| *c == 0).next().unwrap_or_default()),
            primary: info.monitorInfo.dwFlags & 1 != 0,
            left: r.left,
            top: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
            work: (w.left, w.top, w.right, w.bottom),
            dpi: x as f32 / 96.0,
            hz: mode.dmDisplayFrequency.clamp(30, 240),
        }
    }
}

/// Semua layar, yang utama lebih dulu.
pub fn monitors() -> Vec<Monitor> {
    extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
        unsafe { (*(all.0 as *mut Vec<Monitor>)).push(measure(m)) };
        TRUE
    }
    let mut all: Vec<Monitor> = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut all as isize)) };
    all.sort_by_key(|m| !m.primary);
    all
}
/// Layar pilihan pengguna, atau layar utama bila yang dipilih sedang dilepas.
pub fn monitor(device: &str) -> Monitor {
    let mut all = monitors();
    let at = all.iter().position(|m| m.device == device).unwrap_or(0);
    if all.is_empty() { measure(unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }) } else { all.swap_remove(at) }
}

pub struct Window {
    pub hwnd: HWND,
    tracking: bool,
}

impl Window {
    pub fn new() -> Result<Window> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(procedure), hInstance: instance, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: CLASS, ..Default::default() };
            RegisterClassExW(&class);
            TASKBAR.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
            let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(style, CLASS, w!("HanzDeck"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)?;
            Ok(Window { hwnd, tracking: false })
        }
    }

    pub fn show(&self, on: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            if on {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// Mengirim gambar ke layar, sekaligus memindahkan dan mengubah ukuran jendelanya.
    pub fn present(&self, s: &Surface, x: i32, y: i32) {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let (at, size, from) = (POINT { x, y }, SIZE { cx: s.w, cy: s.h }, POINT::default());
        let _ = unsafe { UpdateLayeredWindow(self.hwnd, None, Some(&at), Some(&size), Some(s.dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA) };
    }

    /// Meminta kabar saat mouse meninggalkan notch.
    pub fn track(&mut self, on: bool) {
        if on && !self.tracking {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut t) };
        }
        self.tracking = on;
    }

    /// Letak mouse dihitung dari sudut kiri atas jendelanya, dalam piksel.
    pub fn cursor(&self) -> (f32, f32) {
        let (c, r) = (cursor(), bounds(self.hwnd));
        ((c.0 - r.left) as f32, (c.1 - r.top) as f32)
    }
    /// Mouse benar-benar di atas bagian notch yang terlihat.
    pub fn under_mouse(&self) -> bool {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == self.hwnd }
    }

    /// Overlay biasanya tidak merebut fokus; saat mengetik, untuk sementara boleh.
    pub fn typing(&self, on: bool) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let flag = WS_EX_NOACTIVATE.0 as isize;
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if on { style & !flag } else { style | flag });
            // Saat menguji, jendela yang sedang dipakai pengguna tidak boleh kehilangan fokus.
            if on && !cfg!(test) {
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(Some(self.hwnd));
            }
        }
    }
}

const FOLDER: PCWSTR = w!("HanzDeck.Folder");
fn folder_mark(folder: &std::path::Path) -> isize {
    let hash = folder.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    (hash | 1) as isize
}
/// Menandai notch ini dengan folder datanya, supaya perintah untuk folder yang sama menemukannya.
pub fn mark_folder(hwnd: HWND, folder: &std::path::Path) {
    let _ = unsafe { SetPropW(hwnd, FOLDER, Some(HANDLE(folder_mark(folder) as *mut _))) };
}
/// Notch HanzDeck yang sedang berjalan dengan folder data ini. Versi sebelum ada tandanya memakai folder yang biasa.
pub fn of_folder(folder: &std::path::Path) -> Option<HWND> {
    let (wanted, usual, mut at) = (folder_mark(folder), folder == crate::default_folder(), None);
    while let Ok(hwnd) = unsafe { FindWindowExW(None, at, CLASS, PCWSTR::null()) } {
        let mark = unsafe { GetPropW(hwnd, FOLDER) }.0 as isize;
        if mark == wanted || mark == 0 && usual {
            return Some(hwnd);
        }
        at = Some(hwnd);
    }
    None
}
/// Mulai atau berhenti menerima kabar shell di jendela ini.
pub fn watch_shell(hwnd: HWND, on: bool) {
    unsafe {
        SHELL.store(RegisterWindowMessageW(w!("SHELLHOOK")), Ordering::Relaxed);
        let _ = if on { RegisterShellHookWindow(hwnd) } else { DeregisterShellHookWindow(hwnd) };
    }
}
/// Kabar setiap kali pengguna berpindah jendela; tidak memantau terus. Berhenti saat dilepas.
pub struct ForegroundWatch(HWINEVENTHOOK);
impl ForegroundWatch {
    pub fn start() -> ForegroundWatch {
        extern "system" fn changed(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
            push(Input::Foreground(hwnd.0 as isize));
        }
        ForegroundWatch(unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(changed), 0, 0, WINEVENT_OUTOFCONTEXT) })
    }
}
impl Drop for ForegroundWatch {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}
/// Menaruh jendela di bawah semua jendela yang selalu di atas, misalnya taskbar, Dock, dan notch, tetapi di atas jendela biasa.
pub fn lowest_topmost(hwnd: HWND) {
    unsafe {
        let (mut at, mut last) = (GetTopWindow(None).unwrap_or_default(), HWND_TOPMOST);
        for _ in 0..2000 {
            if at.is_invalid() || GetWindowLongPtrW(at, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
                break;
            }
            if at != hwnd && IsWindowVisible(at).as_bool() {
                last = at;
            }
            at = GetWindow(at, GW_HWNDNEXT).unwrap_or_default();
        }
        let _ = SetWindowPos(hwnd, Some(last), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
/// Menyembunyikan kursor di atas jendela milik HanzDeck, atau menampilkannya lagi.
pub fn show_cursor(on: bool) {
    unsafe { ShowCursor(on) };
}
/// Pilihan "Efek animasi" di Pengaturan Windows.
pub fn animates() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    on.as_bool()
}
/// Menaruh jendela tepat di bawah jendela lain, kecuali sudah di bawahnya.
pub fn place_below(hwnd: HWND, above: HWND) {
    unsafe {
        let mut at = GetWindow(hwnd, GW_HWNDPREV).unwrap_or_default();
        for _ in 0..500 {
            if at.is_invalid() {
                break;
            }
            if at == above {
                return;
            }
            at = GetWindow(at, GW_HWNDPREV).unwrap_or_default();
        }
        let _ = SetWindowPos(hwnd, Some(above), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}
pub fn activate(hwnd: HWND) {
    let _ = unsafe { SetForegroundWindow(hwnd) };
}
/// Mendaftarkan pintasan global; salah bila kombinasinya sudah dipakai aplikasi lain. Saat diuji tidak ada yang didaftarkan.
pub fn bind_key(hwnd: HWND, id: i32, held: u32, key: u16) -> bool {
    cfg!(test) || unsafe { RegisterHotKey(Some(hwnd), id, HOT_KEY_MODIFIERS(held) | MOD_NOREPEAT, key as u32) }.is_ok()
}
pub fn free_key(hwnd: HWND, id: i32) {
    if !cfg!(test) {
        let _ = unsafe { UnregisterHotKey(Some(hwnd), id) };
    }
}
/// Tombol sedang ditekan saat ini juga, di jendela mana pun.
pub fn held_now(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) as u16 & 0x8000 != 0 }
}
pub fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

/// Bentuk kursor mouse.
#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Arrow,
    Hand,
    No,
    Text,
    Sideways,
    UpDown,
}
pub fn set_cursor(shape: Shape) {
    let id = match shape {
        Shape::Arrow => IDC_ARROW,
        Shape::Hand => IDC_HAND,
        Shape::No => IDC_NO,
        Shape::Text => IDC_IBEAM,
        Shape::Sideways => IDC_SIZEWE,
        Shape::UpDown => IDC_SIZENS,
    };
    unsafe { SetCursor(LoadCursorW(None, id).ok()) };
}
thread_local! {
    /// Jendela yang meminta bentuk kursor sendiri, dan bentuknya.
    static WANTED: std::cell::Cell<(isize, Shape)> = const { std::cell::Cell::new((0, Shape::Arrow)) };
}
/// Bentuk kursor di tempat mouse sekarang di jendela ini. Dipanggil setiap kali mouse bergerak di sana.
pub fn cursor_over(hwnd: HWND, shape: Shape) {
    let now = (hwnd.0 as isize, shape);
    if WANTED.replace(now) != now {
        set_cursor(shape);
    }
}
/// Menjawab WM_SETCURSOR, supaya Windows tidak mengembalikan kursornya ke panah setiap kali mouse bergerak.
pub fn keep_cursor(hwnd: HWND, l: LPARAM) -> bool {
    let (at, shape) = WANTED.get();
    let mine = at == hwnd.0 as isize && shape != Shape::Arrow && l.0 as u32 & 0xFFFF == HTCLIENT;
    if mine {
        set_cursor(shape);
    }
    mine
}
/// Animasi Windows menyala di pengaturan aksesibilitasnya.
pub fn animations() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    on.as_bool()
}
/// Sejauh ini mouse harus bergeser, dalam piksel, sebelum tekanannya menjadi seretan.
pub fn drag_distance() -> f32 {
    unsafe { GetSystemMetrics(SM_CXDRAG) }.max(4) as f32
}
/// Gerakan hiasan diizinkan di Pengaturan Windows, bagian Aksesibilitas.
pub fn lively() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    on.as_bool()
}

/// Layar tempat titik ini berada, atau layar utama.
pub fn monitor_at((x, y): (i32, i32)) -> Monitor {
    measure(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) })
}
/// Jendela paling atas di bawah mouse.
pub fn at_mouse() -> isize {
    let (x, y) = cursor();
    unsafe { WindowFromPoint(POINT { x, y }) }.0 as isize
}
/// Jeda sebelum anak menu terbuka sesudah ditunjuk, dalam milidetik, menurut pengaturan Windows.
pub fn menu_delay() -> f64 {
    let mut ms = 400u32;
    let _ = unsafe { SystemParametersInfoW(SPI_GETMENUSHOWDELAY, 0, Some((&raw mut ms).cast()), Default::default()) };
    ms.into()
}
pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

fn bounds(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut r) };
    r
}
fn style(hwnd: HWND, which: WINDOW_LONG_PTR_INDEX) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, which) as u32 }
}

pub fn class_of(hwnd: HWND) -> String {
    let mut name = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    String::from_utf16_lossy(&name[..n])
}

/// Jendela milik aplikasi lain, bukan desktop atau taskbar.
fn is_app(hwnd: HWND) -> bool {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut id));
        !hwnd.is_invalid() && hwnd != GetShellWindow() && id != std::process::id() && !["WorkerW", "Progman", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&class_of(hwnd).as_str())
    }
}

fn covers(hwnd: HWND, m: &Monitor) -> bool {
    let (r, s) = (bounds(hwnd), style(hwnd, GWL_STYLE));
    // Jendela maksimal biasa juga menutupi layar saat taskbar bersembunyi.
    let whole = m.work == (m.left, m.top, m.left + m.w, m.top + m.h);
    let maximized = s & WS_MAXIMIZE.0 != 0 && (s & WS_CAPTION.0 == WS_CAPTION.0 || s & WS_THICKFRAME.0 != 0 && whole);
    !maximized && r.left <= m.left && r.top <= m.top && r.right >= m.left + m.w && r.bottom >= m.top + m.h
}

/// Jendela aplikasi yang tampak di layar ini, yang terdepan lebih dulu.
fn visible(m: &Monitor, most: usize) -> Vec<HWND> {
    extern "system" fn add(hwnd: HWND, all: LPARAM) -> BOOL {
        unsafe { (*(all.0 as *mut Vec<HWND>)).push(hwnd) };
        TRUE
    }
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut all as isize)) };
    all.into_iter()
        .filter(|h| unsafe { IsWindowVisible(*h).as_bool() && !IsIconic(*h).as_bool() })
        .filter(|h| style(*h, GWL_EXSTYLE) & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT).0 == 0)
        .filter(|h| {
            let mut hidden = 0u32;
            unsafe { DwmGetWindowAttribute(*h, DWMWA_CLOAKED, (&raw mut hidden).cast(), 4) }.is_err() || hidden == 0
        })
        .filter(|h| {
            let r = bounds(*h);
            r.left < m.left + m.w && r.right > m.left && r.top < m.top + m.h && r.bottom > m.top && r.right > r.left && r.bottom > r.top
        })
        .filter(|h| is_app(*h))
        .take(most)
        .collect()
}

/// Nama program aplikasi yang memenuhi layar ini, juga saat pengguna sedang memakai layar lain.
pub fn fullscreen(m: &Monitor) -> Option<String> {
    let front = foreground();
    let found = if is_app(front) && covers(front, m) {
        front
    } else {
        // Panel kecil yang selalu di atas tidak ikut menentukan.
        *visible(m, 8).iter().find(|h| covers(**h, m) || style(**h, GWL_EXSTYLE) & WS_EX_TOPMOST.0 == 0).filter(|h| covers(**h, m))?
    };
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(found, Some(&mut id));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok();
        let (mut path, mut n) = ([0u16; 520], 520u32);
        if let Some(p) = p {
            let _ = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n);
            let _ = CloseHandle(p);
        } else {
            n = 0;
        }
        let path = String::from_utf16_lossy(&path[..n as usize]).to_lowercase();
        Some(path.rsplit('\\').next().unwrap_or_default().trim_end_matches(".exe").to_owned())
    }
}

/// Dua jendela terdepan berdampingan memenuhi lebar layar, seperti setelah Win+Kiri dan Win+Kanan.
pub fn split(m: &Monitor) -> bool {
    let all = visible(m, 2);
    let [a, b] = all.as_slice() else { return false };
    let frame = |h: HWND| {
        let mut r = RECT::default();
        if unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32) }.is_err() {
            r = bounds(h);
        }
        r
    };
    let (mut a, mut b) = (frame(*a), frame(*b));
    if a.left > b.left {
        std::mem::swap(&mut a, &mut b);
    }
    side_by_side([a.left, a.top, a.right, a.bottom], [b.left, b.top, b.right, b.bottom], m.work)
}
fn side_by_side(a: [i32; 4], b: [i32; 4], (l, t, r, bottom): (i32, i32, i32, i32)) -> bool {
    let (w, h) = ((r - l) as f32, (bottom - t) as f32);
    let side = |x: [i32; 4]| (x[1] - t).abs() <= 16 && (x[3] - x[1]) as f32 >= h * 0.45 && (0.18..=0.82).contains(&((x[2] - x[0]) as f32 / w));
    side(a) && side(b) && (a[0] - l).abs() <= 16 && (b[2] - r).abs() <= 16 && (a[2] - b[0]).abs() <= 24
}

/// Mendengar Caps Lock dari semua aplikasi, dan tombol lain bila `all`, misalnya untuk pratinjau Spasi.
/// Windows mengirim setiap ketukan, tetapi tidak ada yang disimpan atau dicatat.
pub fn hear_keys(hwnd: HWND, caps: bool, all: bool) {
    RAW.store(all, Ordering::Relaxed);
    let on = caps || all;
    let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { hwnd } else { HWND::default() } };
    let _ = unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) };
}
/// Kode tombolnya, dan apakah sedang ditekan.
fn raw_key(l: LPARAM) -> Option<(u16, bool)> {
    let (mut raw, mut size) = (RAWINPUT::default(), size_of::<RAWINPUT>() as u32);
    unsafe {
        let n = GetRawInputData(HRAWINPUT(l.0 as *mut _), RID_INPUT, Some((&raw mut raw).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32);
        (n != u32::MAX && raw.header.dwType == RIM_TYPEKEYBOARD.0).then(|| (raw.data.keyboard.VKey, raw.data.keyboard.Flags & 1 == 0))
    }
}
pub fn caps_on() -> bool {
    unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0 }
}

extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let point = || (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
    match msg {
        WM_MOUSEMOVE => {
            let (x, y) = point();
            push(Input::Move(x, y));
        }
        WM_MOUSELEAVE => push(Input::Leave),
        WM_LBUTTONDOWN => {
            let (x, y) = point();
            unsafe { SetCapture(hwnd) };
            push(Input::Down(x, y));
        }
        WM_LBUTTONUP => {
            let (x, y) = point();
            let _ = unsafe { ReleaseCapture() };
            push(Input::Up(x, y));
        }
        WM_RBUTTONUP => {
            let (x, y) = point();
            push(Input::Right(x, y));
        }
        WM_MOUSEWHEEL => push(Input::Wheel((w.0 >> 16) as i16 as f32 / 120.0)),
        WM_KEYDOWN => push(Input::Key(w.0 as u16)),
        WM_CHAR => push(Input::Char(w.0 as u16)),
        WM_KILLFOCUS => push(Input::Blur),
        WM_DISPLAYCHANGE | WM_DPICHANGED => push(Input::Display),
        WM_NEWS => push(Input::News),
        WM_TRAY => push(Input::Tray(l.0 as u32)),
        WM_SHOW => push(Input::Show),
        WM_HOTKEY => push(Input::Hotkey(w.0 as i32)),
        WM_INPUT => {
            match raw_key(l) {
                Some((key, down)) if key == VK_CAPITAL.0 => {
                    if !down {
                        push(Input::Caps);
                    }
                }
                Some((key, down)) if RAW.load(Ordering::Relaxed) => push(Input::Raw(key, down)),
                _ => {}
            }
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        WM_SETCURSOR if keep_cursor(hwnd, l) => return LRESULT(1),
        WM_SETTINGCHANGE => push(Input::Look),
        WM_CLOSE | WM_ENDSESSION => push(Input::Quit),
        // Explorer dimulai ulang: ikon di dekat jam harus dipasang lagi.
        _ if msg == TASKBAR.load(Ordering::Relaxed) => {
            push(Input::Display);
            push(Input::Explorer);
        }
        _ if msg == SHELL.load(Ordering::Relaxed) => {
            let what = w.0 as u32;
            if what == shell_event::MINIMIZE && l.0 != 0 {
                // Dokumentasinya menulis RECT, tetapi yang dikirim Windows adalah empat angka 16-bit sesudah jendelanya.
                let info = l.0 as *mut isize;
                let window = unsafe { *info };
                push(Input::Shell(what, window));
                if let Some((_, r)) = ICONS.lock().ok().and_then(|i| i.iter().find(|i| i.0 == window).copied()) {
                    for (i, v) in [r.left, r.top, r.right, r.bottom].into_iter().enumerate() {
                        unsafe { info.add(1).cast::<i16>().add(i).write_unaligned(v as i16) };
                    }
                    return LRESULT(1);
                }
            } else if shell_event::KNOWN.contains(&what) {
                push(Input::Shell(what, l.0));
            }
        }
        WM_MOUSEACTIVATE if unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } & WS_EX_NOACTIVATE.0 as isize != 0 => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::side_by_side;

    #[test]
    fn dua_jendela_berbagi_layar() {
        let work = (0, 0, 1920, 1032);
        assert!(side_by_side([0, 0, 960, 1032], [960, 0, 1920, 1032], work));
        assert!(side_by_side([0, 0, 1280, 1032], [1287, 0, 1920, 1032], work));
        assert!(!side_by_side([0, 0, 1920, 1032], [960, 0, 1920, 1032], work), "satu jendela maksimal");
        assert!(!side_by_side([100, 200, 900, 800], [960, 0, 1920, 1032], work), "jendela biasa");
    }
}
