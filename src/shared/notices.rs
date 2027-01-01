//! Notifikasi aplikasi lain.

#[derive(Clone, PartialEq, Debug)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    /// Bisa dipakai untuk membuka aplikasinya lewat shell:AppsFolder; kosong bila tidak diketahui.
    pub app_id: String,
    pub title: String,
    pub text: String,
    /// Jam setempat, detik sejak 1970.
    pub at: i64,
}
