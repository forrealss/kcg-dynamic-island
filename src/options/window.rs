//! Bingkai jendela biasa untuk Pengaturan.
use crate::{
    gfx::Surface,
    win::window::{Input, Pane, push},
};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::WM_MOUSELEAVE, HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub struct Frame {
    pub hwnd: HWND,
}

impl Frame {
    /// `work` area kerja layar: kiri, atas, kanan, bawah.
    pub fn new(work: (i32, i32, i32, i32)) -> Result<Frame> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let name = w!("HanzDeckRust.Pengaturan");
            let icon = LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default();
            let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(procedure), hInstance: instance, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon, lpszClassName: name, ..Default::default() };
            RegisterClassExW(&class);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), name, w!("Pengaturan HanzDeck"), WS_OVERLAPPEDWINDOW, work.0, work.1, 100, 100, None, None, Some(instance), None)?;
            let k = GetDpiForWindow(hwnd) as f32 / 96.0;
            let fit = |want: f32, room: i32| ((want * k) as i32).min(room - (24.0 * k) as i32);
            let (w, h) = (fit(1006.0, work.2 - work.0), fit(821.0, work.3 - work.1));
            let dark = BOOL(1);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
            let _ = SetWindowPos(hwnd, None, work.0 + (work.2 - work.0 - w) / 2, work.1 + (work.3 - work.1 - h) / 2, w, h, SWP_NOZORDER);
            let f = Frame { hwnd };
            // Saat memotret tampilan, jendelanya tidak pernah muncul di layar pengguna.
            if !cfg!(test) {
                let _ = ShowWindow(hwnd, SW_SHOW);
                f.front();
            }
            Ok(f)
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
    pub fn track(&self) {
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
        WM_MOUSEWHEEL => Pane::Wheel((w.0 >> 16) as i16 as f32 / 120.0),
        WM_KEYDOWN => Pane::Key(w.0 as u16),
        // Selama merekam pintasan, kombinasi dengan Alt juga ditangkap di sini, dan Print Screen hanya dikabarkan saat dilepas.
        WM_SYSKEYDOWN if RECORDING.load(Relaxed) => Pane::Key(w.0 as u16),
        WM_KEYUP if RECORDING.load(Relaxed) && w.0 as u16 == VK_SNAPSHOT.0 => Pane::Key(w.0 as u16),
        WM_SYSKEYUP | WM_SYSCHAR | WM_CHAR if RECORDING.load(Relaxed) => return LRESULT(0),
        WM_CHAR => Pane::Char(w.0 as u16),
        WM_KILLFOCUS => Pane::Blur,
        WM_SIZE | WM_DPICHANGED => Pane::Paint,
        WM_PAINT => {
            unsafe {
                let mut p = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut p);
                let _ = EndPaint(hwnd, &p);
            }
            Pane::Paint
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_GETMINMAXINFO => {
            let k = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0;
            let m = unsafe { &mut *(l.0 as *mut MINMAXINFO) };
            m.ptMinTrackSize = POINT { x: (720.0 * k) as i32, y: (440.0 * k) as i32 };
            return LRESULT(0);
        }
        WM_CLOSE => Pane::Close,
        WM_SETCURSOR if crate::win::window::keep_cursor(hwnd, l) => return LRESULT(1),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    push(Input::Pane(pane));
    LRESULT(0)
}
