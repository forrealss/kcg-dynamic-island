//! Penyimpan rahasia milik desktopnya.
pub fn read(_target: &str) -> Option<String> {
    None
}
pub fn write(_target: &str, _value: &str) -> bool {
    false
}
pub fn delete(_target: &str) -> bool {
    true
}
/// Menghapus semua yang namanya berawalan ini.
pub fn clear(_start: &str) {}
