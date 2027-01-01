//! Pintasan aplikasi.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcut {
    pub name: String,
    pub path: String,
    /// AppUserModelID yang tertulis di pintasannya; kosong bila tidak ada.
    pub id: String,
    /// Berkas program tujuannya.
    pub target: String,
    pub arguments: String,
}
