//! Bingkai jendela biasa untuk Pengaturan.
use crate::{
    geom::{Rect, rect},
    gfx::Surface,
    theme::{Color, rgb},
    win::{
        layer::{Layer, Level},
        window::{self, Input, Pane, push},
    },
};
use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::WM_MOUSELEAVE,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

/// Ukuran jendelanya saat dibuka dan yang terkecil, termasuk bingkainya.
const SIZE: (f32, f32) = (990.0, 782.0);
const LEAST: (f32, f32) = (720.0, 440.0);

pub struct Frame {
    pub hwnd: HWND,
    /// Warna judulnya yang terakhir dipasang.
    dressed: Cell<(bool, bool, Option<[Color; 3]>)>,
}

impl Frame {
    /// Dibuka di tengah layar tempat mouse berada. `dark` dan `title` warna bingkainya, lihat `dress`.
    pub fn new(dark: bool, title: Option<[Color; 3]>) -> Result<Frame> {
        unsafe {
            let (mouse, all) = (window::cursor(), window::monitors());
            let on = |m: &&window::Monitor| (m.left..m.left + m.w).contains(&mouse.0) && (m.top..m.top + m.h).contains(&mouse.1);
            let work = all.iter().find(on).or(all.first()).map_or((0, 0, 1280, 720), |m| m.work);
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let name = w!("HanzDeckRust.Pengaturan");
            let icon = LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default();
            let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(procedure), hInstance: instance, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon, lpszClassName: name, ..Default::default() };
            RegisterClassExW(&class);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), name, &HSTRING::from(crate::lang::t("Pengaturan KCG Notch")), WS_OVERLAPPEDWINDOW, work.0, work.1, 100, 100, None, None, Some(instance), None)?;
            let k = GetDpiForWindow(hwnd) as f32 / 96.0;
            let fit = |want: f32, least: f32, room: i32| ((want * k) as i32).min((room - (24.0 * k) as i32).max((least * k) as i32));
            let (w, h) = (fit(SIZE.0, LEAST.0, work.2 - work.0), fit(SIZE.1, LEAST.1, work.3 - work.1));
            let _ = SetWindowPos(hwnd, None, work.0 + (work.2 - work.0 - w) / 2, work.1 + (work.3 - work.1 - h) / 2, w, h, SWP_NOZORDER);
            let f = Frame { hwnd, dressed: Cell::new((!dark, true, title)) };
            f.dress(dark, || title);
            // Saat memotret tampilan, jendelanya tidak pernah muncul di layar pengguna.
            if !cfg!(test) {
                let _ = ShowWindow(hwnd, SW_SHOW);
                f.front();
            }
            Ok(f)
        }
    }
    /// Sedang dipakai, jadi judulnya tidak diredupkan.
    pub fn active(&self) -> bool {
        unsafe { GetForegroundWindow() == self.hwnd }
    }
    /// Warna bingkai buatan Windows: latar judulnya, tulisannya, dan garis tepinya. None berarti menurut pilihan Windows.
    pub fn dress(&self, dark: bool, title: impl FnOnce() -> Option<[Color; 3]>) {
        let now = (dark, self.active(), title());
        if self.dressed.replace(now) == now {
            return;
        }
        let set = |what: DWMWINDOWATTRIBUTE, value: u32| {
            let _ = unsafe { DwmSetWindowAttribute(self.hwnd, what, (&raw const value).cast(), 4) };
        };
        // Windows menulis warnanya dari biru ke merah.
        let blue_first = |c: Color| [c.b, c.g, c.r].iter().fold(0, |all, v| all << 8 | (v * 255.0).round() as u32);
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, (dark && now.2.is_some()) as u32);
        for (i, what) in [DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_BORDER_COLOR].into_iter().enumerate() {
            set(what, now.2.map_or(DWMWA_COLOR_DEFAULT, |c| blue_first(c[i])));
        }
    }
    pub fn front(&self) {
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(self.hwnd);
        }
    }
    pub fn scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0 }
    }
    pub fn size(&self) -> (i32, i32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        (r.right, r.bottom)
    }
    /// Sudut kiri atas isinya di layar.
    pub fn corner(&self) -> (i32, i32) {
        let mut p = POINT::default();
        let _ = unsafe { ClientToScreen(self.hwnd, &mut p) };
        (p.x, p.y)
    }
    /// Layar tempat jendela ini berada, dilihat dari sudut isinya dan dalam satuan tampilan.
    pub fn bounds(&self, k: f32) -> Rect {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut info) };
        let ((x, y), m) = (self.corner(), info.rcMonitor);
        rect((m.left - x) as f32 / k, (m.top - y) as f32 / k, (m.right - m.left) as f32 / k, (m.bottom - m.top) as f32 / k)
    }
    /// Meminta kabar saat mouse meninggalkannya. Mouse yang sedang di atas menunya sudah bukan di sini.
    pub fn track(&self) {
        let mut p = POINT::default();
        if unsafe { GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) != self.hwnd } {
            return;
        }
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut t) };
    }
    pub fn present(&self, s: &Surface) {
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let _ = BitBlt(dc, 0, 0, s.w, s.h, Some(s.dc), 0, 0, SRCCOPY);
            ReleaseDC(Some(self.hwnd), dc);
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Warna tema kontras tinggi Windows bila sedang dipakai: latar, tulisan, tombol, tepi, sorotan, dan yang mati.
pub fn contrast() -> Option<[Color; 6]> {
    let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe {
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, Some((&raw mut h).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?;
        h.dwFlags.contains(HCF_HIGHCONTRASTON).then(|| {
            [COLOR_WINDOW, COLOR_WINDOWTEXT, COLOR_BTNFACE, COLOR_ACTIVEBORDER, COLOR_HIGHLIGHT, COLOR_GRAYTEXT].map(|c| {
                let c = GetSysColor(c);
                rgb((c & 255) << 16 | c & 0xFF00 | c >> 16 & 255)
            })
        })
    }
}

/// Jendela menu pilihan yang sedang tampil, atau 0.
static MENU: AtomicIsize = AtomicIsize::new(0);

/// Jendela menu pilihan, di atas jendela Pengaturan.
pub struct Popup(pub Layer);
impl Popup {
    pub fn new(owner: &Frame) -> Result<Popup> {
        let layer = Layer::new("KCG Notch", Level::Normal, false)?;
        layer.own(owner.hwnd);
        MENU.store(layer.id(), Relaxed);
        Ok(Popup(layer))
    }
}
impl Drop for Popup {
    fn drop(&mut self) {
        MENU.store(0, Relaxed);
    }
}

static RECORDING: AtomicBool = AtomicBool::new(false);
/// Jendela Pengaturan sedang merekam pintasan keyboard.
pub fn recording(on: bool) {
    RECORDING.store(on, Relaxed);
}

extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
    let pane = match msg {
        WM_MOUSEMOVE => Pane::Move(x, y),
        WM_MOUSELEAVE => Pane::Leave,
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(hwnd) };
            Pane::Down(x, y)
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            Pane::Up(x, y)
        }
        WM_RBUTTONUP => Pane::Right(x, y),
        WM_MOUSEWHEEL => Pane::Wheel((w.0 >> 16) as i16 as f32 / 120.0),
        WM_KEYDOWN => Pane::Key(w.0 as u16),
        // Selama merekam pintasan, kombinasi dengan Alt juga ditangkap di sini, dan Print Screen hanya dikabarkan saat dilepas.
        WM_SYSKEYDOWN if RECORDING.load(Relaxed) => Pane::Key(w.0 as u16),
        WM_KEYUP if RECORDING.load(Relaxed) && w.0 as u16 == VK_SNAPSHOT.0 => Pane::Key(w.0 as u16),
        WM_SYSKEYUP | WM_SYSCHAR | WM_CHAR if RECORDING.load(Relaxed) => return LRESULT(0),
        WM_CHAR => Pane::Char(w.0 as u16),
        WM_KILLFOCUS => Pane::Blur,
        WM_SIZE => Pane::Paint,
        // Dibawa ke layar yang skalanya lain: ukurannya ikut menyesuaikan.
        WM_DPICHANGED => {
            let r = unsafe { *(l.0 as *const RECT) };
            let _ = unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
            Pane::Paint
        }
        WM_PAINT => {
            unsafe {
                let mut p = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut p);
                let _ = EndPaint(hwnd, &p);
            }
            Pane::Paint
        }
        // Warna judulnya berbeda saat jendelanya ditinggalkan, dan semuanya berbeda di tema kontras tinggi.
        WM_ACTIVATE | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            push(Input::Pane(Pane::Paint));
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        // Judulnya dipegang atau jendelanya berpindah: menu yang terbuka tidak boleh tertinggal. Lingkaran utama berhenti
        // selama jendelanya digeser, jadi menunya disembunyikan di sini.
        WM_NCLBUTTONDOWN | WM_MOVE => {
            let menu = MENU.load(Relaxed);
            if menu != 0 {
                let _ = unsafe { ShowWindow(HWND(menu as *mut _), SW_HIDE) };
            }
            push(Input::Pane(Pane::Moved));
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_GETMINMAXINFO => {
            let k = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0;
            let m = unsafe { &mut *(l.0 as *mut MINMAXINFO) };
            m.ptMinTrackSize = POINT { x: (LEAST.0 * k) as i32, y: (LEAST.1 * k) as i32 };
            return LRESULT(0);
        }
        WM_CLOSE => Pane::Close,
        WM_SETCURSOR if crate::win::window::keep_cursor(hwnd, l) => return LRESULT(1),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    push(Input::Pane(pane));
    LRESULT(0)
}
