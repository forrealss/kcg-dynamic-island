//! Notifikasi aplikasi lain. macOS tidak menyediakan cara membacanya, jadi fitur ini selalu kosong di sini.
pub use crate::shared::notices::*;

/// Berubah setiap kali daftarnya berubah; None bila tidak bisa dibaca.
pub fn stamp() -> Option<(u32, u32)> {
    None
}
/// Meminta izin membacanya.
pub fn request(done: impl FnOnce(bool) + Send + 'static) {
    done(false);
}
/// Semua notifikasi yang masih ada, terbaru lebih dulu; None bila gagal dibaca.
pub fn read() -> Option<Vec<Notice>> {
    None
}
pub fn remove(_ids: Vec<u32>) {}
