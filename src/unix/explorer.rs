//! Pengelola berkas desktopnya tidak memberi tahu berkas yang dipilih, jadi pratinjau dengan Spasi tidak ada.
use super::window::Handle;
pub use super::window::modified;

pub fn is_explorer(_window: Handle) -> bool {
    false
}
pub fn list_focused() -> bool {
    false
}
pub fn selected(_window: isize) -> Option<String> {
    None
}
