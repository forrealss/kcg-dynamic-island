//! Tulisan dan setelan yang berbeda di tiap sistem. Sumbernya memang ditulis untuk Windows, jadi di sini tidak ada yang diubah.
pub fn adapt(_key: &str, _code: &str, text: String) -> String {
    text
}
/// Setelan dengan nama ini tidak ada artinya di sistem ini.
pub fn skips(_label: &str) -> bool {
    false
}
/// Bagian Pengaturan ini tidak ada di sistem ini.
pub fn absent(_section: &str) -> bool {
    false
}
