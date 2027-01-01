//! Menyisakan tempat di tepi layar, sehingga jendela maksimal berhenti di sana. Caranya sama dengan taskbar.
use super::window::Monitor;
use windows::Win32::{Foundation::*, UI::Shell::*};

/// Pesan dari Windows saat tempatnya perlu dihitung ulang.
pub const MOVED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 77;

/// Tempat yang diberikan Windows: kiri, atas, lebar, tinggi.
type Place = (i32, i32, i32, i32);

pub struct AppBar {
    hwnd: HWND,
    added: bool,
    asked: Option<(bool, Place, i32)>,
    granted: Place,
}

impl AppBar {
    pub fn new(hwnd: HWND) -> AppBar {
        AppBar { hwnd, added: false, asked: None, granted: Place::default() }
    }
    fn data(&self) -> APPBARDATA {
        APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.hwnd, uCallbackMessage: MOVED, ..Default::default() }
    }
    /// Memesan tepi atas atau bawah setebal `thick` piksel; `again` memaksa bertanya ulang ke Windows.
    pub fn reserve(&mut self, top: bool, m: &Monitor, thick: i32, again: bool) -> Place {
        let ask = (top, (m.left, m.top, m.w, m.h), thick);
        if self.added && !again && self.asked == Some(ask) {
            return self.granted;
        }
        let edge = |r: &mut RECT| if top { r.bottom = r.top + thick } else { r.top = r.bottom - thick };
        let mut d = APPBARDATA { uEdge: if top { ABE_TOP } else { ABE_BOTTOM }, rc: RECT { left: m.left, top: m.top, right: m.left + m.w, bottom: m.top + m.h }, ..self.data() };
        unsafe {
            // Windows juga menjawab gagal bila jendelanya masih terdaftar. Keduanya berarti tempatnya harus dilepas nanti.
            if !std::mem::replace(&mut self.added, true) {
                SHAppBarMessage(ABM_NEW, &mut d);
            }
            edge(&mut d.rc);
            SHAppBarMessage(ABM_QUERYPOS, &mut d);
            // Windows hanya menggeser tepi yang bertabrakan; tebalnya ditentukan sendiri.
            edge(&mut d.rc);
            let wanted = (d.rc.left, d.rc.top, d.rc.right - d.rc.left, d.rc.bottom - d.rc.top);
            if wanted != self.granted || self.asked.is_none_or(|a| a.0 != top) {
                SHAppBarMessage(ABM_SETPOS, &mut d);
            }
            (self.asked, self.granted) = (Some(ask), wanted);
        }
        self.granted
    }
    /// Dipanggil setelah Explorer mulai lagi, sebelum memesan tempat yang baru.
    pub fn forget(&mut self) {
        (self.added, self.granted) = (false, Place::default());
    }
    pub fn release(&mut self) {
        if std::mem::take(&mut self.added) {
            (self.asked, self.granted) = (None, Place::default());
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut self.data()) };
        }
    }
}
impl Drop for AppBar {
    fn drop(&mut self) {
        self.release();
    }
}
