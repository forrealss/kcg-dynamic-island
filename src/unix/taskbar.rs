//! Panel bawaan desktop tidak bisa disembunyikan dengan cara yang sama di semua desktop, jadi dibiarkan.
use std::path::Path;

pub const WATCH: &str = "--jaga-taskbar";
pub const RECOVER: &str = "--pulihkan-taskbar";

pub fn windows() -> Vec<super::window::Handle> {
    vec![]
}
pub fn hidden() -> bool {
    false
}
pub fn undo(_folder: &Path) -> bool {
    true
}
pub fn want(_hide: bool) {}
pub fn settle(_folder: &Path) -> Result<(), String> {
    Ok(())
}
pub fn reach<T>(work: impl FnOnce() -> T) -> T {
    work()
}
pub fn keep() {}
pub fn leave(_folder: &Path) {}
pub fn watch(_process: u32, _folder: &Path, _original: bool) {}
pub fn recover(_folder: &Path, _running: impl Fn() -> bool) {}
