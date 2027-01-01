//! Jendela notch: berlapis, selalu di atas, dan tidak merebut fokus.
//! Pesan Windows hanya dicatat di antrean; yang mengolahnya lingkaran utama, jadi keadaan aplikasi tidak pernah diubah dari dua tempat.
use crate::gfx::Surface;
use std::{
    cell::RefCell,
    collections::VecDeque,
    sync::atomic::{AtomicU32, Ordering},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::*,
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
    /// Putaran roda, 1 untuk satu langkah ke atas.
    Wheel(f32),
    Key(u16),
    Char(u16),
    Blur,
    Display,
    News,
    Tray(u32),
    Show,
    Quit,
}

static TASKBAR: AtomicU32 = AtomicU32::new(u32::MAX);

thread_local! {
    static QUEUE: RefCell<VecDeque<Input>> = const { RefCell::new(VecDeque::new()) };
}

pub fn next() -> Option<Input> {
    QUEUE.with_borrow_mut(|q| q.pop_front())
}
fn push(i: Input) {
    QUEUE.with_borrow_mut(|q| {
        // Gerakan mouse yang beruntun cukup diwakili yang terakhir.
        if let (Input::Move(..), Some(last @ Input::Move(..))) = (i, q.back_mut()) {
            *last = i;
            return;
        }
        q.push_back(i);
    });
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Monitor {
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
    pub dpi: f32,
    pub hz: u32,
}

/// Layar utama.
pub fn monitor() -> Monitor {
    unsafe {
        let handle = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(handle, &mut info);
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let _ = EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode);
        let r = info.rcMonitor;
        Monitor { left: r.left, top: r.top, w: r.right - r.left, h: r.bottom - r.top, dpi: x as f32 / 96.0, hz: mode.dmDisplayFrequency.clamp(30, 240) }
    }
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
            if on {
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(Some(self.hwnd));
            }
        }
    }
}

pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}
pub fn activate(hwnd: HWND) {
    let _ = unsafe { SetForegroundWindow(hwnd) };
}
pub fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

/// Aplikasi lain sedang memenuhi seluruh layar utama.
pub fn fullscreen(m: &Monitor, own: HWND) -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() || hwnd == own || hwnd == GetShellWindow() || hwnd == GetDesktopWindow() {
            return false;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut name) as usize;
        let name = String::from_utf16_lossy(&name[..n]);
        if ["WorkerW", "Progman", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame", "Windows.UI.Core.CoreWindow"].contains(&name.as_str()) {
            return false;
        }
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r).is_ok() && r.left <= m.left && r.top <= m.top && r.right >= m.left + m.w && r.bottom >= m.top + m.h
    }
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
        WM_MOUSEWHEEL => push(Input::Wheel((w.0 >> 16) as i16 as f32 / 120.0)),
        WM_KEYDOWN => push(Input::Key(w.0 as u16)),
        WM_CHAR => push(Input::Char(w.0 as u16)),
        WM_KILLFOCUS => push(Input::Blur),
        WM_DISPLAYCHANGE | WM_DPICHANGED => push(Input::Display),
        WM_NEWS => push(Input::News),
        WM_TRAY => push(Input::Tray(l.0 as u32)),
        WM_SHOW => push(Input::Show),
        WM_CLOSE | WM_ENDSESSION => push(Input::Quit),
        // Explorer dimulai ulang: ikon di dekat jam harus dipasang lagi.
        _ if msg == TASKBAR.load(Ordering::Relaxed) => push(Input::Display),
        WM_MOUSEACTIVATE if unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } & WS_EX_NOACTIVATE.0 as isize != 0 => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(0)
}
