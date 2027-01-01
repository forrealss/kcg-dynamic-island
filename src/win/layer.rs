//! Jendela tambahan: widget, Dock, bar, lirik melayang, pratinjau, dan lainnya.
//! Masukannya sampai ke fitur pemiliknya lewat `Part::layer`.
use super::window::{Input, Pane, push};
use crate::gfx::Surface;
use std::sync::Once;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// Letaknya terhadap jendela lain.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level {
    /// Di atas semua jendela biasa.
    Top,
    Normal,
    /// Di bawah semua jendela, tepat di atas desktop.
    Bottom,
}

/// Jendela tanpa bingkai yang isinya digambar sendiri dengan latar tembus pandang.
pub struct Layer {
    pub hwnd: HWND,
    pub level: Level,
    surface: Option<Surface>,
}

impl Layer {
    /// `focus` berarti boleh mengambil fokus, misalnya karena punya kolom ketik.
    pub fn new(title: &str, level: Level, focus: bool) -> Result<Layer> {
        static CLASS: Once = Once::new();
        const NAME: PCWSTR = w!("HanzDeckRust.Lapisan");
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            CLASS.call_once(|| {
                let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(procedure), hInstance: instance, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: NAME, ..Default::default() };
                RegisterClassExW(&class);
            });
            let mut style = WS_EX_LAYERED | WS_EX_TOOLWINDOW;
            if level == Level::Top {
                style |= WS_EX_TOPMOST;
            }
            if !focus {
                style |= WS_EX_NOACTIVATE;
            }
            let hwnd = CreateWindowExW(style, NAME, &HSTRING::from(title), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)?;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, isize::from(level == Level::Bottom));
            Ok(Layer { hwnd, level, surface: None })
        }
    }
    pub fn id(&self) -> isize {
        self.hwnd.0 as isize
    }
    /// Bitmap seukuran ini, dipakai ulang selama ukurannya tetap. Kembalikan lewat `present`.
    pub fn take(&mut self, w: i32, h: i32) -> Option<Surface> {
        self.surface.take().filter(|s| (s.w, s.h) == (w, h)).or_else(|| Surface::new(w.max(1), h.max(1)).ok())
    }
    /// Mengirim gambarnya ke layar di letak ini (piksel), dengan kepekatan 0 sampai 1.
    pub fn present(&mut self, s: Surface, x: i32, y: i32, opacity: f32) {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let (at, size, from) = (POINT { x, y }, SIZE { cx: s.w, cy: s.h }, POINT::default());
        let _ = unsafe { UpdateLayeredWindow(self.hwnd, None, Some(&at), Some(&size), Some(s.dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA) };
        self.surface = Some(s);
    }
    /// Masih menyimpan gambar seukuran ini dari `present` terakhir.
    pub fn holds(&self, w: i32, h: i32) -> bool {
        self.surface.as_ref().is_some_and(|s| (s.w, s.h) == (w, h))
    }
    /// Seperti `present`, tetapi hanya daerah ini (piksel) yang berubah.
    pub fn present_part(&mut self, s: Surface, x: i32, y: i32, opacity: f32, part: crate::geom::Rect) {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let (at, size, from) = (POINT { x, y }, SIZE { cx: s.w, cy: s.h }, POINT::default());
        let dirty = RECT { left: part.x as i32, top: part.y as i32, right: part.right() as i32, bottom: part.bottom() as i32 };
        let info = UPDATELAYEREDWINDOWINFO { cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32, pptDst: &at, psize: &size, hdcSrc: s.dc, pptSrc: &from, pblend: &blend, dwFlags: ULW_ALPHA, prcDirty: &dirty, ..Default::default() };
        let _ = unsafe { UpdateLayeredWindowIndirect(self.hwnd, &info) };
        self.surface = Some(s);
    }
    pub fn move_to(&self, x: i32, y: i32) {
        let _ = unsafe { SetWindowPos(self.hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }
    pub fn show(&self, on: bool) {
        unsafe {
            // Saat memotret tampilan, jendelanya tidak pernah muncul di layar pengguna.
            let _ = ShowWindow(self.hwnd, if on && !cfg!(test) { SW_SHOWNOACTIVATE } else { SW_HIDE });
            if on {
                let after = if self.level == Level::Bottom { HWND_BOTTOM } else if self.level == Level::Top { HWND_TOPMOST } else { HWND_TOP };
                let _ = SetWindowPos(self.hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
    pub fn focus(&self) {
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
        }
    }
    /// Jendela `Level::Bottom` biasanya dikunci tepat di atas desktop. Dengan `up` ia dinaikkan ke lapisan paling bawah dari
    /// yang selalu di atas, dan tidak ditarik turun lagi sampai dikembalikan.
    pub fn lift(&self, up: bool) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, isize::from(!up));
            if up {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                super::window::lowest_topmost(self.hwnd);
            } else {
                let _ = SetWindowPos(self.hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
    /// Jendela yang dibuat tanpa fokus boleh mengambil fokus, misalnya selama teksnya disunting, lalu dibawa ke depan.
    pub fn accept_focus(&self, on: bool) {
        unsafe {
            let (style, flag) = (GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE), WS_EX_NOACTIVATE.0 as isize);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if on { style & !flag } else { style | flag });
            if on && !cfg!(test) {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                self.focus();
            }
        }
    }
    /// Selalu di depan jendela `owner`, dan ikut diperkecil bersamanya.
    pub fn own(&self, owner: HWND) {
        unsafe { SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, owner.0 as isize) };
    }
    /// Klik diteruskan ke jendela di bawahnya.
    pub fn click_through(&self, on: bool) {
        unsafe {
            let (style, flag) = (GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE), WS_EX_TRANSPARENT.0 as isize);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if on { style | flag } else { style & !flag });
        }
    }
    pub fn track(&self) {
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut t) };
    }
}

impl Drop for Layer {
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
        WM_MBUTTONUP => Pane::Middle(x, y),
        WM_MOUSEWHEEL => Pane::Wheel((w.0 >> 16) as i16 as f32 / 120.0),
        WM_KEYDOWN | WM_SYSKEYDOWN => Pane::Key(w.0 as u16),
        WM_CHAR => Pane::Char(w.0 as u16),
        WM_KILLFOCUS => Pane::Blur,
        WM_CLOSE => Pane::Close,
        WM_SETCURSOR if super::window::keep_cursor(hwnd, l) => return LRESULT(1),
        super::appbar::MOVED if w.0 == 1 => Pane::Moved,
        super::appbar::MOVED => return LRESULT(0),
        // Apa pun yang mengubah urutannya, lapisan desktop tetap paling bawah.
        WM_WINDOWPOSCHANGING if unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } == 1 => {
            let p = unsafe { &mut *(l.0 as *mut WINDOWPOS) };
            if !p.flags.contains(SWP_NOZORDER) {
                p.hwndInsertAfter = HWND_BOTTOM;
            }
            return LRESULT(0);
        }
        WM_MOUSEACTIVATE if unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } & WS_EX_NOACTIVATE.0 as isize != 0 => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    push(Input::Layer(hwnd.0 as isize, pane));
    LRESULT(0)
}
