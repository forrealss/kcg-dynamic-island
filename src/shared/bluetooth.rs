//! Perangkat Bluetooth yang terlihat.

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub can_pair: bool,
    pub audio: bool,
}

impl Device {
    /// Alamatnya tanpa titik dua, dari bagian terakhir nomornya.
    pub fn address(&self) -> String {
        self.id.rsplit('-').next().unwrap_or_default().replace(':', "")
    }
}
