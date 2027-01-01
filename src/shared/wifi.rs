//! Jaringan Wi-Fi yang terlihat.

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Lock {
    #[default]
    Open,
    Enhanced,
    Wpa,
    Wpa2,
    Wpa3,
    /// Masuknya memakai akun, bukan satu kata sandi.
    Other,
}

impl Lock {
    pub fn needs_password(self) -> bool {
        matches!(self, Lock::Wpa | Lock::Wpa2 | Lock::Wpa3)
    }
    pub fn free(self) -> bool {
        matches!(self, Lock::Open | Lock::Enhanced)
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Network {
    pub name: String,
    /// 0 sampai 100.
    pub signal: u32,
    pub lock: Lock,
    pub connected: bool,
    /// Nama profil yang tersimpan di Windows; kosong bila belum pernah dipakai.
    pub profile: String,
    pub ssid: Vec<u8>,
    /// Router lama yang masih memakai TKIP.
    pub old: bool,
}

impl Network {
    pub fn known(&self) -> bool {
        !self.profile.is_empty()
    }
    pub fn bars(&self) -> u32 {
        (self.signal / 25).min(3)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Access {
    Ready,
    NoPermission,
    NoDevice,
}

pub fn is_password(text: &str) -> bool {
    (8..=63).contains(&text.len()) || text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}
