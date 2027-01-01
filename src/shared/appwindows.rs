//! Jendela aplikasi lain.

/// Letak dalam piksel layar: kiri, atas, lebar, tinggi.
pub type Place = (i32, i32, i32, i32);

#[derive(Clone, PartialEq, Debug)]
pub struct AppWindow {
    pub hwnd: isize,
    /// AppUserModelID; kosong bila tidak ada.
    pub id: String,
    pub path: String,
    pub title: String,
    pub minimized: bool,
    /// Nama perangkat layarnya.
    pub monitor: String,
}
