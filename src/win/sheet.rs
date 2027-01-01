//! Jendela tanpa bingkai yang isinya digambar sendiri: pratinjau berkas dan layar pilihan tangkapan.
//! Berbeda dari `Layer`, isinya boleh diperbarui sebagian dan boleh memuat jendela video. Masukannya juga datang lewat `Part::layer`.
use super::window::{Input, Pane, push};
use crate::gfx::Surface;
use std::sync::Once;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub struct Sheet {
    pub hwnd: HWND,
}

impl Sheet {
    /// `passive` tidak pernah mengambil fokus; `cross` memakai kursor silang.
    pub fn new(title: &str, passive: bool, cross: bool) -> Result<Sheet> {
        static CLASS: Once = Once::new();
        const NAME: PCWSTR = w!("HanzDeckRust.Lembar");
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            CLASS.call_once(|| {
                let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(procedure), hInstance: instance, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: NAME, ..Default::default() };
                RegisterClassExW(&class);
            });
            let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | if passive { WS_EX_NOACTIVATE } else { WINDOW_EX_STYLE(0) };
            let hwnd = CreateWindowExW(style, NAME, &HSTRING::from(title), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 1, 1, None, None, Some(instance), None)?;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, isize::from(cross));
            Ok(Sheet { hwnd })
        }
    }
    pub fn id(&self) -> isize {
        self.hwnd.0 as isize
    }
    /// Sudut membulat dan bayangan bawaan Windows 11; di Windows 10 tidak berpengaruh.
    pub fn round(&self) {
        let round = DWMWCP_ROUND;
        let _ = unsafe { DwmSetWindowAttribute(self.hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4) };
    }
    /// Letak dan ukurannya di layar, dalam piksel.
    pub fn place(&self, x: i32, y: i32, w: i32, h: i32) {
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE) };
    }
    /// Menampilkannya langsung bersama isinya, tanpa sempat terlihat kosong.
    pub fn show(&self, s: &Surface) {
        // Saat memotret tampilan, jendelanya tidak pernah muncul di layar pengguna.
        if cfg!(test) {
            return;
        }
        let hide = |on: bool| {
            let on = BOOL::from(on);
            let _ = unsafe { DwmSetWindowAttribute(self.hwnd, DWMWA_CLOAK, (&raw const on).cast(), 4) };
        };
        hide(true);
        let _ = unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
        self.present(s, (0, 0, s.w, s.h));
        hide(false);
    }
    pub fn focus(&self) {
        if cfg!(test) {
            return;
        }
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
        }
    }
    /// Mengirim sebagian gambarnya: kiri, atas, lebar, tinggi.
    pub fn present(&self, s: &Surface, (x, y, w, h): (i32, i32, i32, i32)) {
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let _ = BitBlt(dc, x, y, w, h, Some(s.dc), x, y, SRCCOPY);
            ReleaseDC(Some(self.hwnd), dc);
        }
    }
    pub fn track(&self) {
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut t) };
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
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
        WM_LBUTTONDBLCLK => Pane::Double(x, y),
        WM_RBUTTONUP => Pane::Right(x, y),
        WM_MOUSEWHEEL => Pane::Wheel((w.0 >> 16) as i16 as f32 / 120.0),
        WM_KEYDOWN | WM_SYSKEYDOWN => Pane::Key(w.0 as u16),
        WM_CHAR => Pane::Char(w.0 as u16),
        WM_ACTIVATE if w.0 as u32 & 0xFFFF == WA_INACTIVE => Pane::Blur,
        WM_CLOSE => Pane::Close,
        WM_PAINT => {
            unsafe {
                let mut p = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut p);
                let _ = EndPaint(hwnd, &p);
            }
            Pane::Paint
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SETCURSOR if l.0 as u32 & 0xFFFF == HTCLIENT && unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } == 1 => {
            unsafe { SetCursor(LoadCursorW(None, IDC_CROSS).ok()) };
            return LRESULT(1);
        }
        WM_MOUSEACTIVATE if unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } & WS_EX_NOACTIVATE.0 as isize != 0 => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    push(Input::Layer(hwnd.0 as isize, pane));
    LRESULT(0)
}
