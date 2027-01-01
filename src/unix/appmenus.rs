//! Menu aplikasi lain tidak bisa dibaca di sini; tiap aplikasi menggambarnya sendiri, atau sudah ada di bar menu macOS.
pub use crate::shared::appmenus::*;

pub fn top(_window: isize) -> Vec<Entry> {
    vec![]
}
pub fn open(_window: isize, _submenu: isize, _position: usize) -> Vec<Entry> {
    vec![]
}
pub fn run(_window: isize, _command: u32) -> bool {
    false
}
