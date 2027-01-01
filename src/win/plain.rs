//! Jendela biasa dengan judul, tombol perkecil, dan tombol tutup; isinya digambar sendiri.
//! Masukannya sampai ke fitur pemiliknya lewat `Part::layer`, sama seperti jendela `Layer`.
use super::window::{Input, Pane, cursor, keep_cursor, monitor_at, push};
use crate::{geom::Rect, gfx::Surface, theme::Color};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::{MARGINS, WM_MOUSELEAVE},
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

/// Yang membedakan satu jendela dari yang lain.
pub struct Kind<'a> {
    pub title: &'a str,
    /// Ukuran isinya tanpa skala.
    pub size: (f32, f32),
    /// Ukuran terkecil seluruh jendelanya; None bila ukurannya tetap.
    pub least: Option<(u16, u16)>,
    /// Dialog milik jendela ini, atau berdiri sendiri bila kosong. Dialog tidak tampil di taskbar, dan pemiliknya menunggu sampai ditutup.
    pub dialog: Option<HWND>,
    /// Warna latarnya bila Windows tidak menyediakan Mica.
    pub back: Color,
    pub dark: bool,
}

pub struct Plain {
    pub hwnd: HWND,
    /// Latarnya Mica dari Windows, jadi isinya digambar di atas dasar tembus pandang.
    pub glass: bool,
    surface: Option<Surface>,
    /// Pemilik yang sedang menunggu, dan pemilik tersembunyi yang membuat jendelanya tidak tampil di taskbar.
    waits: HWND,
    hidden: HWND,
}

impl Plain {
    /// Jendelanya di tengah pemiliknya atau di tengah layar tempat mouse berada, dan belum ditampilkan.
    pub fn new(kind: &Kind) -> Result<Plain> {
        let style = if kind.least.is_some() { WS_OVERLAPPEDWINDOW } else { WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX };
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let name = w!("HanzDeckRust.Jendela");
            let icon = LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default();
            let class = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(procedure), hInstance: instance, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon, lpszClassName: name, ..Default::default() };
            RegisterClassExW(&class);
            let waits = kind.dialog.filter(|h| !h.is_invalid()).unwrap_or_default();
            let hidden = if kind.dialog.is_some() && waits.is_invalid() { CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)? } else { HWND::default() };
            let work = monitor_at(if waits.is_invalid() { cursor() } else { middle(waits) }).work;
            let owner = [waits, hidden].into_iter().find(|h| !h.is_invalid());
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), name, &HSTRING::from(kind.title), style, work.0, work.1, 100, 100, owner, None, Some(instance), None)?;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, kind.least.map_or(0, |(w, h)| (w as isize) << 16 | h as isize));
            let mut plain = Plain { hwnd, glass: false, surface: None, waits, hidden };
            let k = plain.scale();
            let mut r = RECT { left: 0, top: 0, right: (kind.size.0 * k).round() as i32, bottom: (kind.size.1 * k).round() as i32 };
            let _ = AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), GetDpiForWindow(hwnd));
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let (x, y) = if waits.is_invalid() { ((work.0 + work.2) / 2, (work.1 + work.3) / 2) } else { middle(waits) };
            let (x, y) = ((x - w / 2).min(work.2 - w).max(work.0), (y - h / 2).min(work.3 - h).max(work.1));
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            plain.dress(kind.back, kind.dark);
            if !cfg!(test) && !waits.is_invalid() {
                let _ = EnableWindow(waits, false);
            }
            Ok(plain)
        }
    }
    /// Mica di seluruh jendelanya. Tanpa Mica, baris judulnya menyatu dengan warna isinya.
    pub fn dress(&mut self, back: Color, dark: bool) {
        let (dark, mica) = (BOOL::from(dark), if contrast() { DWMSBT_NONE } else { DWMSBT_MAINWINDOW });
        let color = |c: Color| COLORREF([c.b, c.g, c.r].iter().fold(0, |all, v| all << 8 | (v * 255.0).round() as u32));
        unsafe {
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
            self.glass = DwmSetWindowAttribute(self.hwnd, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const mica).cast(), 4).is_ok() && mica == DWMSBT_MAINWINDOW;
            let spread = if self.glass { -1 } else { 0 };
            let _ = DwmExtendFrameIntoClientArea(self.hwnd, &MARGINS { cxLeftWidth: spread, cxRightWidth: spread, cyTopHeight: spread, cyBottomHeight: spread });
            let caption = if self.glass { COLORREF(DWMWA_COLOR_DEFAULT) } else { color(back) };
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

/// Tema kontras tinggi Windows sedang dipakai.
fn contrast() -> bool {
    let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, Some((&raw mut h).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.is_ok() && h.dwFlags.contains(HCF_HIGHCONTRASTON)
}
/// Titik tengah sebuah jendela di layar.
fn middle(hwnd: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut r) };
    ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
}

impl Drop for Plain {
    fn drop(&mut self) {
        unsafe {
            // Pemiliknya hidup lagi sebelum dialognya hilang, supaya fokusnya kembali ke sana.
            if !self.waits.is_invalid() {
                let _ = EnableWindow(self.waits, true);
            }
            let _ = DestroyWindow(self.hwnd);
            if !self.hidden.is_invalid() {
                let _ = DestroyWindow(self.hidden);
            }
        }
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
        WM_LBUTTONDBLCLK => Pane::Double(x, y),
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
        WM_GETMINMAXINFO => {
            let (least, k) = unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA), GetDpiForWindow(hwnd).max(96) as f32 / 96.0) };
            if least == 0 {
                return unsafe { DefWindowProcW(hwnd, msg, w, l) };
            }
            let size = |v: isize| (v as u16 as f32 * k).round() as i32;
            unsafe { (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: size(least >> 16), y: size(least) } };
            return LRESULT(0);
        }
        WM_SETCURSOR if keep_cursor(hwnd, l) => return LRESULT(1),
        WM_CLOSE => Pane::Close,
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    push(Input::Layer(hwnd.0 as isize, pane));
    LRESULT(0)
}
