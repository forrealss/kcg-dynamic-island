//! Keadaan jaringan.

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Net {
    pub online: bool,
    pub name: String,
    pub wifi: bool,
    /// Kekuatan sinyal Wi-Fi 0 sampai 5; None bila bukan Wi-Fi.
    pub bars: Option<u8>,
}
