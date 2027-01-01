//! Rahasia seperti kunci API disimpan di Windows Credential Manager, bukan di berkas pengaturan.
use std::path::Path;
use windows::{
    Win32::{Foundation::ERROR_NOT_FOUND, Security::Credentials::*},
    core::{HSTRING, PCWSTR, PWSTR},
};

/// `scope` membedakan data pengujian dari data asli.
#[derive(Clone)]
pub struct Secrets {
    scope: String,
    /// Di tes, rahasianya hanya di memori; Credential Manager milik pengguna tidak pernah disentuh.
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
            return Secrets::new("HanzDeck Rust");
        }
        let hash = folder.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3));
        Secrets::new(format!("HanzDeck Rust-{hash:016x}"))
    }
    fn target(&self, name: &str) -> HSTRING {
        HSTRING::from(format!("{}/{name}", self.scope))
    }

    pub fn read(&self, name: &str) -> Option<String> {
        #[cfg(test)]
        if let Some(m) = &self.memory {
            return m.lock().unwrap().get(name).cloned();
        }
        unsafe {
            let mut found = std::ptr::null_mut();
            CredReadW(&self.target(name), CRED_TYPE_GENERIC, None, &mut found).ok()?;
            let c = &*found;
            let wide = (!c.CredentialBlob.is_null() && c.CredentialBlobSize >= 2).then(|| std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize & !1));
            let text = wide.map(|b| String::from_utf16_lossy(&b.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect::<Vec<_>>()));
            CredFree(found.cast());
            text
        }
    }
    pub fn write(&self, name: &str, value: &str) -> bool {
        let mut blob: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
        if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return false;
        }
        #[cfg(test)]
        if let Some(m) = &self.memory {
            return m.lock().unwrap().insert(name.into(), value.into()).is_none_or(|_| true);
        }
        let (target, user) = (self.target(name), HSTRING::from("HanzDeck"));
        let c = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_ptr().cast_mut()),
            UserName: PWSTR(user.as_ptr().cast_mut()),
            CredentialBlob: blob.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        let ok = unsafe { CredWriteW(&c, 0) }.is_ok();
        blob.fill(0);
        std::hint::black_box(&blob);
        ok
    }
    pub fn delete(&self, name: &str) -> bool {
        #[cfg(test)]
        if let Some(m) = &self.memory {
            return m.lock().unwrap().remove(name).is_none_or(|_| true);
        }
        unsafe { CredDeleteW(&self.target(name), CRED_TYPE_GENERIC, None) }.map_or_else(|e| e.code() == ERROR_NOT_FOUND.to_hresult(), |()| true)
    }
    /// Menghapus semua rahasia di cakupan ini, saat aplikasinya dihapus beserta datanya.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn delete_all(&self) {
        #[cfg(test)]
        if let Some(m) = &self.memory {
            return m.lock().unwrap().clear();
        }
        unsafe {
            let (mut count, mut list) = (0, std::ptr::null_mut());
            if CredEnumerateW(&self.target("*"), None, &mut count, &mut list).is_ok() {
                for c in std::slice::from_raw_parts(list, count as usize) {
                    let _ = CredDeleteW(PCWSTR((**c).TargetName.0), CRED_TYPE_GENERIC, None);
                }
                CredFree(list.cast());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "menulis ke Credential Manager dengan nama uji, lalu menghapusnya"]
    fn simpan_baca_hapus() {
        let s = Secrets { memory: None, ..Secrets::new(format!("HanzDeck Rust-uji-{}", std::process::id())) };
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
        assert_eq!(Secrets::of(&crate::default_folder()).scope, "HanzDeck Rust");
        let (a, b) = (Secrets::of(Path::new(r"C:\uji\a")), Secrets::of(Path::new(r"C:\uji\b")));
        assert!(a.scope.starts_with("HanzDeck Rust-") && a.scope != b.scope);
        assert_eq!(a.scope, Secrets::of(Path::new(r"c:\UJI\a")).scope);
    }
}
