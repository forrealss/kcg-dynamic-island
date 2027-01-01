//! Jendela biasa dengan judul, tombol perkecil, dan tombol tutup; isinya digambar sendiri.
use super::{
    os::view::{self, View},
    window::{Handle, cursor, monitor_at},
};
use crate::{
    geom::Rect,
    gfx::{Result, Surface},
    theme::Color,
};

/// Yang membedakan satu jendela dari yang lain.
pub struct Kind<'a> {
    pub title: &'a str,
    /// Ukuran isinya tanpa skala.
    pub size: (f32, f32),
    /// Di sini ukurannya selalu tetap.
    pub least: Option<(u16, u16)>,
    /// Dialog milik jendela ini, atau berdiri sendiri bila kosong.
    pub dialog: Option<Handle>,
    pub back: Color,
    pub dark: bool,
}

pub struct Plain {
    pub hwnd: Handle,
    /// Latar Mica hanya ada di Windows.
    pub glass: bool,
    view: View,
    surface: Option<Surface>,
}

impl Plain {
    /// Jendelanya di tengah layar tempat mouse berada, dan belum ditampilkan.
    pub fn new(kind: &Kind) -> Result<Plain> {
        let view = View::new(kind.title, view::Kind::Plain, true)?;
        let m = monitor_at(cursor());
        let (w, h) = ((kind.size.0 * m.dpi).round() as i32, (kind.size.1 * m.dpi).round() as i32);
        view.place(m.work.0 + (m.work.2 - m.work.0 - w) / 2, (m.work.1 + (m.work.3 - m.work.1 - h) / 2).max(m.work.1), w, h);
        if let Some(owner) = kind.dialog.filter(|h| !h.is_invalid()) {
            view.own(owner.0);
        }
        view.dress(kind.dark);
        Ok(Plain { hwnd: Handle(view.id()), glass: false, view, surface: None })
    }
    /// Baris judulnya mengikuti terang gelapnya isi.
    pub fn dress(&self, _back: Color, dark: bool) {
        self.view.dress(dark);
    }
    pub fn id(&self) -> isize {
        self.hwnd.0
    }
    /// Menampilkan dan membawanya ke depan. Saat memotret tampilan, jendelanya tidak pernah muncul di layar pengguna.
    pub fn front(&self) {
        self.view.front();
    }
    pub fn scale(&self) -> f32 {
        monitor_at(self.view.at()).dpi
    }
    /// Ukuran isinya dalam piksel.
    pub fn size(&self) -> (i32, i32) {
        self.view.size()
    }
    pub fn track(&self) {}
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
        let (x, y) = self.view.at();
        self.view.present(&s, x, y, 1.0, part);
        self.surface = Some(s);
    }
}
