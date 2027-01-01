//! Jendela biasa dengan judul, tombol perkecil, dan tombol tutup; isinya digambar sendiri.
//! Masukannya sampai ke fitur pemiliknya lewat `Part::layer`, sama seperti jendela `Layer`.
use super::window::{Input, Pane, cursor, monitors, push};
use crate::{geom::Rect, gfx::Surface, theme::Color};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

pub struct Plain {
    pub hwnd: HWND,
    surface: Option<Surface>,
}

impl Plain {
    /// `size` ukuran isinya tanpa skala. Jendelanya di tengah layar tempat mouse berada, dan belum ditampilkan.
    pub fn new(title: &str, size: (f32, f32), back: Color, dark: bool) -> Result<Plain> {
        const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let name = w!("HanzDeckRust.Jendela");
            let icon = LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default();
            let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(procedure), hInstance: instance, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon, lpszClassName: name, ..Default::default() };
            RegisterClassExW(&class);
            let (all, (x, y)) = (monitors(), cursor());
            let work = all.iter().find(|m| x >= m.left && x < m.left + m.w && y >= m.top && y < m.top + m.h).or(all.first()).map_or((0, 0, 1920, 1080), |m| m.work);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), name, &HSTRING::from(title), STYLE, work.0, work.1, 100, 100, None, None, Some(instance), None)?;
            let plain = Plain { hwnd, surface: None };
            let k = plain.scale();
            let mut r = RECT { left: 0, top: 0, right: (size.0 * k).round() as i32, bottom: (size.1 * k).round() as i32 };
            let _ = AdjustWindowRectExForDpi(&mut r, STYLE, false, WINDOW_EX_STYLE(0), GetDpiForWindow(hwnd));
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let _ = SetWindowPos(hwnd, None, work.0 + (work.2 - work.0 - w) / 2, (work.1 + (work.3 - work.1 - h) / 2).max(work.1), w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            plain.dress(back, dark);
            Ok(plain)
        }
    }
    /// Baris judulnya menyatu dengan warna isinya.
    pub fn dress(&self, back: Color, dark: bool) {
        let (dark, caption) = (BOOL::from(dark), COLORREF([back.b, back.g, back.r].iter().fold(0, |c, v| c << 8 | (v * 255.0).round() as u32)));
        unsafe {
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_CAPTION_COLOR, (&raw const caption).cast(), 4);
        }
    }
    pub fn id(&self) -> isize {
        self.hwnd.0 as isize
    }
    /// Menampilkan dan membawanya ke depan. Saat memotret tampilan, jendelanya tidak pernah muncul di layar pengguna.
    pub fn front(&self) {
        if cfg!(test) {
            return;
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, if IsIconic(self.hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(self.hwnd);
        }
    }
    pub fn scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0 }
    }
    /// Ukuran isinya dalam piksel.
    pub fn size(&self) -> (i32, i32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        (r.right, r.bottom)
    }
    pub fn track(&self) {
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut t) };
    }
    /// Kursornya berbentuk tangan, misalnya di atas ubin yang bisa dipilih.
    pub fn hand(&self, on: bool) {
        unsafe { SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, isize::from(on)) };
    }
    /// Bitmap seukuran isinya, dipakai ulang selama ukurannya tetap. Kembalikan lewat `present`.
    pub fn take(&mut self) -> Option<Surface> {
        let (w, h) = self.size();
        self.surface.take().filter(|s| (s.w, s.h) == (w, h)).or_else(|| Surface::new(w.max(1), h.max(1)).ok())
    }
    /// Masih menyimpan gambar seukuran isinya dari `present` terakhir.
    pub fn holds(&self) -> bool {
        self.surface.as_ref().is_some_and(|s| (s.w, s.h) == self.size())
    }
    /// Mengirim gambarnya ke layar; `part` daerah yang berubah (piksel), bila bukan semuanya.
    pub fn present(&mut self, s: Surface, part: Option<Rect>) {
        let (x, y, w, h) = part.map_or((0, 0, s.w, s.h), |r| (r.x as i32, r.y as i32, r.w as i32, r.h as i32));
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let _ = BitBlt(dc, x, y, w, h, Some(s.dc), x, y, SRCCOPY);
            ReleaseDC(Some(self.hwnd), dc);
        }
        self.surface = Some(s);
    }
}

impl Drop for Plain {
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
        WM_MOUSEWHEEL => Pane::Wheel((w.0 >> 16) as i16 as f32 / 120.0),
        WM_KEYDOWN => Pane::Key(w.0 as u16),
        WM_CHAR => Pane::Char(w.0 as u16),
        WM_KILLFOCUS => Pane::Blur,
        WM_SIZE => Pane::Paint,
        WM_DPICHANGED => {
            // Ukuran yang disarankan Windows untuk layar barunya.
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
        WM_ERASEBKGND => return LRESULT(1),
        WM_SETCURSOR if l.0 as u32 & 0xFFFF == HTCLIENT && unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } == 1 => {
            unsafe { SetCursor(LoadCursorW(None, IDC_HAND).ok()) };
            return LRESULT(1);
        }
        WM_CLOSE => Pane::Close,
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    push(Input::Layer(hwnd.0 as isize, pane));
    LRESULT(0)
}
