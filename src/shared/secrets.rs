//! Rahasia seperti kunci API disimpan di tempat rahasia milik sistemnya, bukan di berkas pengaturan.
use crate::win::vault;
use std::path::Path;

/// Panjang paling banyak sebuah rahasia, dalam byte UTF-16; batas Windows Credential Manager.
const MOST: usize = 2560;

/// `scope` membedakan data pengujian dari data asli.
#[derive(Clone)]
pub struct Secrets {
    scope: String,
    /// Di tes, rahasianya hanya di memori; penyimpanan rahasia milik pengguna tidak pernah disentuh.
    #[cfg(test)]
    memory: Option<std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>>,
}

impl Secrets {
    pub fn new(scope: impl Into<String>) -> Secrets {
        Secrets {
            scope: scope.into(),
            #[cfg(test)]
            memory: Some(Default::default()),
        }
    }
    /// Salinan dengan folder data sendiri tidak boleh menyentuh rahasia milik pengguna.
    pub fn of(folder: &Path) -> Secrets {
        if folder == crate::default_folder() {
            return Secrets::new("KCG Notch Rust");
        }
        let hash = folder.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
        Secrets::new(format!("KCG Notch Rust-{hash:016x}"))
    }
    fn target(&self, name: &str) -> String {
        format!("{}/{name}", self.scope)
    }

    pub fn read(&self, name: &str) -> Option<String> {
        #[cfg(test)]
        if let Some(m) = &self.memory {
            return m.lock().unwrap().get(name).cloned();
        }
        vault::read(&self.target(name))
    }
    pub fn write(&self, name: &str, value: &str) -> bool {
        if value.encode_utf16().count() * 2 > MOST {
            return false;
        }
        #[cfg(test)]
        if let Some(m) = &self.memory {
            return m.lock().unwrap().insert(name.into(), value.into()).is_none_or(|_| true);
        }
        vault::write(&self.target(name), value)
    }
    pub fn delete(&self, name: &str) -> bool {
        #[cfg(test)]
        if let Some(m) = &self.memory {
            return m.lock().unwrap().remove(name).is_none_or(|_| true);
        }
        vault::delete(&self.target(name))
    }
    /// Menghapus semua rahasia di cakupan ini, saat aplikasinya dihapus beserta datanya.
    pub fn delete_all(&self) {
        #[cfg(test)]
        if let Some(m) = &self.memory {
            return m.lock().unwrap().clear();
        }
        vault::clear(&format!("{}/", self.scope));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "menulis ke Credential Manager dengan nama uji, lalu menghapusnya"]
    fn simpan_baca_hapus() {
        let s = Secrets { memory: None, ..Secrets::new(format!("KCG Notch Rust-uji-{}", std::process::id())) };
        assert_eq!(s.read("ai/Uji"), None);
        assert!(s.write("ai/Uji", "rahasia-é-123"));
        let got = s.read("ai/Uji");
        let gone = s.delete("ai/Uji");
        assert_eq!(got.as_deref(), Some("rahasia-é-123"));
        assert!(gone && s.read("ai/Uji").is_none() && s.delete("ai/Uji"), "menghapus yang sudah tidak ada bukan galat");
        assert!(!s.write("ai/Uji", &"x".repeat(1281)), "terlalu panjang");
        assert!(s.write("ai/Satu", "1") && s.write("ai/Dua", "2"));
        s.delete_all();
        let left = (s.read("ai/Satu"), s.read("ai/Dua"));
        let _ = (s.delete("ai/Satu"), s.delete("ai/Dua"));
        assert_eq!(left, (None, None));
    }

    #[test]
    fn folder_data_lain_punya_rahasia_sendiri() {
        assert_eq!(Secrets::of(&crate::default_folder()).scope, "KCG Notch Rust");
        let (a, b) = (Secrets::of(Path::new(r"C:\uji\a")), Secrets::of(Path::new(r"C:\uji\b")));
        assert!(a.scope.starts_with("KCG Notch Rust-") && a.scope != b.scope);
        assert_eq!(a.scope, Secrets::of(Path::new(r"c:\UJI\a")).scope);
    }
}
