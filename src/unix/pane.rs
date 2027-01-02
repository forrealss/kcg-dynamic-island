//! Bingkai jendela biasa untuk Pengaturan.
use super::{
    layer::{Layer, Level},
    os::view::{Kind, View},
    window::{Handle, cursor, foreground, monitor_at},
};
use crate::{
    geom::{Rect, rect},
    gfx::{Result, Surface},
    theme::Color,
};
use std::cell::Cell;

/// Ukuran isinya saat dibuka dan yang terkecil.
const SIZE: (f32, f32) = (974.0, 743.0);
pub const LEAST: (f32, f32) = (704.0, 401.0);

pub struct Frame {
    pub hwnd: Handle,
    view: View,
    dark: Cell<Option<bool>>,
}

impl Frame {
    /// Dibuka di tengah layar tempat mouse berada.
    pub fn new(dark: bool, _title: Option<[Color; 3]>) -> Result<Frame> {
        let view = View::new(&crate::lang::t("Pengaturan KCG Notch"), Kind::Options, true)?;
        let m = monitor_at(cursor());
        let fit = |want: f32, least: f32, room: i32| ((want * m.dpi) as i32).min((room - (64.0 * m.dpi) as i32).max((least * m.dpi) as i32));
        let (l, t, r, b) = m.work;
        let (w, h) = (fit(SIZE.0, LEAST.0, r - l), fit(SIZE.1, LEAST.1, b - t));
        view.place(l + (r - l - w) / 2, t + (b - t - h) / 2, w, h);
        let f = Frame { hwnd: Handle(view.id()), view, dark: Cell::new(None) };
        f.dress(dark, || None);
        f.front();
        Ok(f)
    }
    /// Sedang dipakai, jadi judulnya tidak diredupkan.
    pub fn active(&self) -> bool {
        cfg!(test) || foreground() == self.hwnd
    }
    /// Bingkainya digambar desktopnya; yang bisa diminta hanya terang atau gelapnya.
    pub fn dress(&self, dark: bool, _title: impl FnOnce() -> Option<[Color; 3]>) {
        if self.dark.replace(Some(dark)) != Some(dark) {
            self.view.dress(dark);
        }
    }
    pub fn front(&self) {
        self.view.front();
    }
    pub fn scale(&self) -> f32 {
        monitor_at(self.view.at()).dpi
    }
    pub fn size(&self) -> (i32, i32) {
        self.view.size()
    }
    /// Sudut kiri atas isinya di layar.
    pub fn corner(&self) -> (i32, i32) {
        self.view.at()
    }
    /// Layar tempat jendela ini berada, dilihat dari sudut isinya dan dalam satuan tampilan.
    pub fn bounds(&self, k: f32) -> Rect {
        let ((x, y), m) = (self.corner(), monitor_at(self.corner()));
        rect((m.left - x) as f32 / k, (m.top - y) as f32 / k, m.w as f32 / k, m.h as f32 / k)
    }
    pub fn track(&self) {}
    pub fn present(&self, s: &Surface) {
        let (x, y) = self.view.at();
        self.view.present(s, x, y, 1.0, None);
    }
}

/// Tema kontras tinggi; di sini warnanya selalu dari temanya sendiri.
pub fn contrast() -> Option<[Color; 6]> {
    None
}

/// Jendela menu pilihan, di atas jendela Pengaturan.
pub struct Popup(pub Layer);
impl Popup {
    pub fn new(owner: &Frame) -> Result<Popup> {
        let layer = Layer::new("KCG Notch", Level::Normal, false)?;
        layer.own(owner.hwnd);
        Ok(Popup(layer))
    }
}

/// Selama merekam pintasan, tombolnya sampai ke jendelanya seperti biasa. Di macOS Command berhenti dihitung sebagai Ctrl.
pub fn recording(on: bool) {
    #[cfg(target_os = "macos")]
    super::os::keymap::record(on);
    let _ = on;
}
