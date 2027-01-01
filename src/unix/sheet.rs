//! Jendela tanpa bingkai yang isinya digambar sendiri: pratinjau berkas dan layar pilihan tangkapan.
//! Berbeda dari `Layer`, isinya boleh diperbarui sebagian dan boleh memuat jendela video. Masukannya juga datang lewat `Part::layer`.
use super::{
    os::view::{Kind, View},
    window::Handle,
};
use crate::{
    geom::rect,
    gfx::{Result, Surface},
};
use std::cell::Cell;

pub struct Sheet {
    pub hwnd: Handle,
    view: View,
    at: Cell<(i32, i32)>,
}

impl Sheet {
    /// `passive` tidak pernah mengambil fokus; `cross` memakai kursor silang.
    pub fn new(title: &str, passive: bool, cross: bool) -> Result<Sheet> {
        let view = View::new(title, Kind::Sheet { cross }, !passive)?;
        Ok(Sheet { hwnd: Handle(view.id()), view, at: Cell::default() })
    }
    pub fn id(&self) -> isize {
        self.hwnd.0
    }
    /// Sudutnya sudah membulat di gambarnya sendiri.
    pub fn round(&self) {}
    /// Letak dan ukurannya di layar, dalam piksel.
    pub fn place(&self, x: i32, y: i32, w: i32, h: i32) {
        self.at.set((x, y));
        self.view.place(x, y, w, h);
    }
    /// Menampilkannya langsung bersama isinya, tanpa sempat terlihat kosong.
    pub fn show(&self, s: &Surface) {
        if cfg!(test) {
            return;
        }
        self.present(s, (0, 0, s.w, s.h));
        self.view.show(true);
    }
    pub fn focus(&self) {
        if !cfg!(test) {
            self.view.focus();
        }
    }
    /// Mengirim sebagian gambarnya: kiri, atas, lebar, tinggi.
    pub fn present(&self, s: &Surface, (x, y, w, h): (i32, i32, i32, i32)) {
        let at = self.at.get();
        let part = ((x, y, w, h) != (0, 0, s.w, s.h)).then(|| rect(x as f32, y as f32, w as f32, h as f32));
        self.view.present(s, at.0, at.1, 1.0, part);
    }
    pub fn track(&self) {}
}
