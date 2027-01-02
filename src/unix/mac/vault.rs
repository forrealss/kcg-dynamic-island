//! Rahasia di Keychain milik pengguna: satu kata sandi umum untuk tiap nama.
use super::cfkit::{dict, text};
use objc2_core_foundation::{CFArray, CFBoolean, CFData, CFDictionary, CFRetained, CFString, CFType};
use objc2_security::*;
use std::ptr::{NonNull, null, null_mut};

type Query = CFRetained<CFDictionary<CFString, CFType>>;

/// Semua yang disimpan KCG Notch, atau hanya yang bernama `target`, dengan keterangan tambahannya.
fn query(target: Option<&str>, more: &[(&CFString, &CFType)]) -> Query {
    let (account, name) = (CFString::from_str("KCG Notch Rust"), target.map(CFString::from_str));
    unsafe {
        let mut all: Vec<(&CFString, &CFType)> = vec![(kSecClass, kSecClassGenericPassword.as_ref()), (kSecAttrAccount, account.as_ref())];
        all.extend(name.as_deref().map(|n| (kSecAttrService, n.as_ref())));
        all.extend(more);
        let (keys, values): (Vec<_>, Vec<_>) = all.into_iter().unzip();
        CFDictionary::from_slices(&keys, &values)
    }
}
fn find(query: &Query) -> Option<CFRetained<CFType>> {
    let mut found = null::<CFType>();
    let status = unsafe { SecItemCopyMatching(query.as_opaque(), &mut found) };
    // Hasilnya milik yang meminta, jadi dilepas di sini.
    NonNull::new(found.cast_mut()).filter(|_| status == errSecSuccess).map(|f| unsafe { CFRetained::from_raw(f) })
}

pub fn read(target: &str) -> Option<String> {
    let q = unsafe { query(Some(target), &[(kSecReturnData, CFBoolean::new(true).as_ref()), (kSecMatchLimit, kSecMatchLimitOne.as_ref())]) };
    String::from_utf8(find(&q)?.downcast::<CFData>().ok()?.to_vec()).ok()
}
pub fn write(target: &str, value: &str) -> bool {
    let data = CFData::from_bytes(value.as_bytes());
    unsafe {
        let new: (&CFString, &CFType) = (kSecValueData, data.as_ref());
        // Yang sudah ada hanya diganti isinya, supaya izin yang pernah diberikan pengguna tidak hilang.
        let mut status = SecItemUpdate(query(Some(target), &[]).as_opaque(), CFDictionary::<CFString, CFType>::from_slices(&[new.0], &[new.1]).as_opaque());
        if status == errSecItemNotFound {
            status = SecItemAdd(query(Some(target), &[new]).as_opaque(), null_mut());
        }
        status == errSecSuccess
    }
}
pub fn delete(target: &str) -> bool {
    [errSecSuccess, errSecItemNotFound].contains(&unsafe { SecItemDelete(query(Some(target), &[]).as_opaque()) })
}
/// Menghapus semua yang namanya berawalan ini.
pub fn clear(start: &str) {
    let q = unsafe { query(None, &[(kSecReturnAttributes, CFBoolean::new(true).as_ref()), (kSecMatchLimit, kSecMatchLimitAll.as_ref())]) };
    let Some(all) = find(&q).and_then(|a| a.downcast::<CFArray>().ok()) else { return };
    for one in unsafe { all.cast_unchecked::<CFType>() }.iter() {
        let name = one.downcast_ref::<CFDictionary>().and_then(|d| text(dict(d), &unsafe { kSecAttrService }.to_string()));
        if let Some(name) = name.filter(|n| n.starts_with(start)) {
            delete(&name);
        }
    }
}
