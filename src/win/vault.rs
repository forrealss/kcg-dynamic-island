//! Windows Credential Manager.
use windows::{
    Win32::{Foundation::ERROR_NOT_FOUND, Security::Credentials::*},
    core::{HSTRING, PCWSTR, PWSTR},
};

pub fn read(target: &str) -> Option<String> {
    unsafe {
        let mut found = std::ptr::null_mut();
        CredReadW(&HSTRING::from(target), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let c = &*found;
        let wide = (!c.CredentialBlob.is_null() && c.CredentialBlobSize >= 2).then(|| std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize & !1));
        let text = wide.map(|b| String::from_utf16_lossy(&b.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect::<Vec<_>>()));
        CredFree(found.cast());
        text
    }
}
pub fn write(target: &str, value: &str) -> bool {
    let mut blob: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
    if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return false;
    }
    let (target, user) = (HSTRING::from(target), HSTRING::from("KCG Notch Rust"));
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
pub fn delete(target: &str) -> bool {
    unsafe { CredDeleteW(&HSTRING::from(target), CRED_TYPE_GENERIC, None) }.map_or_else(|e| e.code() == ERROR_NOT_FOUND.to_hresult(), |()| true)
}
/// Menghapus semua yang namanya berawalan ini.
pub fn clear(start: &str) {
    unsafe {
        let (mut count, mut list) = (0, std::ptr::null_mut());
        if CredEnumerateW(&HSTRING::from(format!("{start}*")), None, &mut count, &mut list).is_ok() {
            for c in std::slice::from_raw_parts(list, count as usize) {
                let _ = CredDeleteW(PCWSTR((**c).TargetName.0), CRED_TYPE_GENERIC, None);
            }
            CredFree(list.cast());
        }
    }
}
