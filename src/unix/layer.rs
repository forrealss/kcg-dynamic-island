//! Jendela tambahan: widget, Dock, bar, lirik melayang, dan lainnya.
//! Masukannya sampai ke fitur pemiliknya lewat `Part::layer`.
use super::{
    os::view::{Kind, View},
    window::Handle,
};
use crate::{
    geom::Rect,
    gfx::{Result, Surface},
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
    pub hwnd: Handle,
    pub level: Level,
    view: View,
    surface: Option<Surface>,
}

impl Layer {
    /// `focus` berarti boleh mengambil fokus, misalnya karena punya kolom ketik.
    pub fn new(title: &str, level: Level, focus: bool) -> Result<Layer> {
        let view = View::new(title, Kind::Layer(level), focus)?;
        Ok(Layer { hwnd: Handle(view.id()), level, view, surface: None })
    }
    pub fn id(&self) -> isize {
        self.hwnd.0
    }
    /// Bitmap seukuran ini, dipakai ulang selama ukurannya tetap. Kembalikan lewat `present`.
    pub fn take(&mut self, w: i32, h: i32) -> Option<Surface> {
        self.surface.take().filter(|s| (s.w, s.h) == (w, h)).or_else(|| Surface::new(w.max(1), h.max(1)).ok())
    }
    /// Mengirim gambarnya ke layar di letak ini (piksel), dengan kepekatan 0 sampai 1.
    pub fn present(&mut self, s: Surface, x: i32, y: i32, opacity: f32) {
        self.view.present(&s, x, y, opacity, None);
        self.surface = Some(s);
    }
    /// Masih menyimpan gambar seukuran ini dari `present` terakhir.
    pub fn holds(&self, w: i32, h: i32) -> bool {
        self.surface.as_ref().is_some_and(|s| (s.w, s.h) == (w, h))
    }
    /// Seperti `present`, tetapi hanya daerah ini (piksel) yang berubah.
    pub fn present_part(&mut self, s: Surface, x: i32, y: i32, opacity: f32, part: Rect) {
        self.view.present(&s, x, y, opacity, Some(part));
        self.surface = Some(s);
    }
    pub fn move_to(&self, x: i32, y: i32) {
        self.view.move_to(x, y);
    }
    pub fn show(&self, on: bool) {
        self.view.show(on);
    }
    pub fn focus(&self) {
        self.view.focus();
    }
    /// Jendela `Level::Bottom` dinaikkan ke lapisan paling bawah dari yang selalu di atas, atau dikembalikan.
    pub fn lift(&self, up: bool) {
        self.view.lift(up);
    }
    /// Jendela yang dibuat tanpa fokus boleh mengambil fokus, misalnya selama teksnya disunting, lalu dibawa ke depan.
    pub fn accept_focus(&self, on: bool) {
        self.view.accept(on);
        if on && !cfg!(test) {
            self.view.focus();
        }
    }
    /// Selalu di depan jendela `owner`, dan ikut diperkecil bersamanya.
    pub fn own(&self, owner: Handle) {
        self.view.own(owner.0);
    }
    /// Klik diteruskan ke jendela di bawahnya.
    pub fn click_through(&self, on: bool) {
        self.view.click_through(on);
    }
    /// Kabar saat mouse meninggalkannya selalu datang.
    pub fn track(&self) {}
}
