//! Menu aplikasi yang sedang dipakai.

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Entry {
    pub text: String,
    /// Pintasan yang tertulis di menunya, misalnya Ctrl+S.
    pub shortcut: String,
    /// 0 bila hanya membuka submenu.
    pub command: u32,
    pub submenu: isize,
    pub enabled: bool,
    pub checked: bool,
    pub separator: bool,
}
