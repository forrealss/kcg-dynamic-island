//! Perubahan radio yang bisa diminta, dan jaringan yang sedang dipakai.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Change {
    Wifi(bool),
    Bluetooth(bool),
    /// Windows tidak menyediakan sakelar mode pesawat untuk aplikasi, jadi radionya diubah satu per satu; None berarti dibiarkan.
    Airplane { wifi: Option<bool>, bluetooth: Option<bool> },
    Hotspot(bool),
    /// Cahaya malam, warna layar yang lebih hangat. Bukan radio, tetapi sama-sama sakelar sistem yang bisa menolak.
    Night(bool),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Network {
    pub wifi: bool,
    pub name: String,
}
