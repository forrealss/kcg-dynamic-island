//! Jendela notch dan pembantunya. Jendela sungguhannya milik tiap sistem, di `os::view`.
pub use super::os::window::*;
use super::{
    keys::*,
    os::view::{Kind, View},
    program,
};
pub use crate::events::*;
use crate::gfx::{Result, Surface};
use std::{path::Path, sync::Mutex};

/// Jendela, milik sendiri atau aplikasi lain; nol berarti tidak ada.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Handle(pub isize);
impl Handle {
    pub fn is_invalid(&self) -> bool {
        self.0 == 0
    }
}
pub const fn handle(id: isize) -> Handle {
    Handle(id)
}

/// Mengklik ikon di dekat jam: tombol kiri dan kanan.
pub const TRAY_LEFT: u32 = 1;
pub const TRAY_RIGHT: u32 = 2;

/// Masukan dari thread lain, menunggu dipindah ke antrean thread utama.
static POSTED: Mutex<Vec<Input>> = Mutex::new(vec![]);
/// Seperti `push`, dari thread mana pun.
pub fn post(i: Input) {
    if let Ok(mut all) = POSTED.lock() {
        all.push(i);
    }
    wake(0);
}
/// Menerima semua yang sedang menunggu dari sistemnya; hasilnya diambil lewat `next`.
pub fn pump() {
    super::os::view::pump();
    let all = POSTED.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default();
    all.into_iter().for_each(push);
}

pub struct Window {
    pub hwnd: Handle,
    view: View,
}

impl Window {
    pub fn new() -> Result<Window> {
        let view = View::new("KCG Notch", Kind::Notch, false)?;
        Ok(Window { hwnd: Handle(view.id()), view })
    }
    pub fn show(&self, on: bool) {
        if on != self.view.is_shown() {
            self.view.show(on);
        }
    }
    /// Mengirim gambar ke layar, sekaligus memindahkan dan mengubah ukuran jendelanya.
    pub fn present(&self, s: &Surface, x: i32, y: i32) {
        self.view.present(s, x, y, 1.0, None);
    }
    /// Kabar saat mouse meninggalkan notch selalu datang.
    pub fn track(&mut self, _on: bool) {}
    /// Letak mouse dihitung dari sudut kiri atas jendelanya, dalam piksel.
    pub fn cursor(&self) -> (f32, f32) {
        let (c, at) = (cursor(), self.view.at());
        ((c.0 - at.0) as f32, (c.1 - at.1) as f32)
    }
    /// Mouse benar-benar di atas bagian notch yang terlihat.
    pub fn under_mouse(&self) -> bool {
        !self.hwnd.is_invalid() && at_mouse() == self.hwnd.0
    }
    /// Overlay biasanya tidak merebut fokus; saat mengetik, untuk sementara boleh.
    pub fn typing(&self, on: bool) {
        self.view.accept(on);
        if on && !cfg!(test) {
            self.view.focus();
        }
    }
}

/// Menerima perintah untuk KCG Notch dengan folder data ini dari KCG Notch yang dijalankan sesudahnya.
pub fn mark_folder(_window: Handle, folder: &Path) {
    if !cfg!(test) {
        program::listen(folder, |order| match order {
            "tampil" => post(Input::Show),
            "tutup" => post(Input::Quit),
            _ => {}
        });
    }
}
/// KCG Notch yang sedang berjalan dengan folder data ini.
pub fn of_folder(folder: &Path) -> Option<Handle> {
    program::of_folder(folder)
}
/// Meminta KCG Notch lain yang sedang berjalan memperlihatkan diri.
pub fn call(other: Handle) {
    program::call(other);
}
/// Lapisan paling atas sudah diatur saat jendelanya dibuat.
pub fn lowest_topmost(_window: Handle) {}
pub fn animations() -> bool {
    animates()
}
/// Gerakan hiasan diizinkan di pengaturan desktopnya.
pub fn lively() -> bool {
    animates()
}
/// Dua klik dalam waktu ini (milidetik) dihitung klik ganda.
pub fn double_click() -> f64 {
    400.0
}
/// Sejauh ini mouse harus bergeser, dalam piksel, sebelum tekanannya menjadi seretan.
pub fn drag_distance() -> f32 {
    5.0
}
thread_local! {
    /// Jendela yang meminta bentuk kursor sendiri, dan bentuknya.
    static WANTED: std::cell::Cell<(isize, Shape)> = const { std::cell::Cell::new((0, Shape::Arrow)) };
}
/// Bentuk kursor di jendela yang sedang ditunjuk.
pub fn set_cursor(shape: Shape) {
    let window = at_mouse();
    WANTED.set((window, shape));
    shape_cursor(window, shape);
}
/// Jeda sebelum anak menu terbuka sesudah ditunjuk, dalam milidetik.
pub fn menu_delay() -> f64 {
    200.0
}
/// Bentuk kursor di tempat mouse sekarang di jendela ini. Dipanggil setiap kali mouse bergerak di sana.
pub fn cursor_over(window: Handle, shape: Shape) {
    let now = (window.0, shape);
    if WANTED.replace(now) != now {
        shape_cursor(window.0, shape);
    }
}
/// Ctrl, Shift, Alt, atau tombol Windows sedang ditahan.
pub fn modified() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(held_now)
}
