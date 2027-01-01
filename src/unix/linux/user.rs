//! Nama dan foto pengguna.
use super::{entries, shortcuts};
use std::{ffi::CStr, fs, path::Path};

/// Nama tampilan dan fotonya bila ada. Dipanggil dari thread latar.
pub fn read() -> (String, Option<Vec<u8>>) {
    let login = std::env::var("USER").unwrap_or_default();
    if cfg!(test) {
        return (login, None);
    }
    let home = entries::home();
    let files = [home.join(".face"), home.join(".face.icon"), Path::new("/var/lib/AccountsService/icons").join(&login)];
    let small = |p: &&std::path::PathBuf| fs::metadata(p).is_ok_and(|m| m.is_file() && (1..8 << 20).contains(&m.len()));
    (full_name().unwrap_or(login), files.iter().filter(small).find_map(|p| fs::read(p).ok()))
}
/// Dari daftar penggunanya, termasuk yang masuk lewat server kantor.
fn full_name() -> Option<String> {
    let (mut p, mut room, mut found) = (unsafe { std::mem::zeroed::<libc::passwd>() }, vec![0 as libc::c_char; 16 << 10], std::ptr::null_mut());
    let text = unsafe {
        libc::getpwuid_r(libc::getuid(), &mut p, room.as_mut_ptr(), room.len(), &mut found);
        if found.is_null() || p.pw_gecos.is_null() {
            return None;
        }
        CStr::from_ptr(p.pw_gecos).to_string_lossy().into_owned()
    };
    Some(text.split(',').next()?.trim().to_owned()).filter(|n| !n.is_empty())
}
/// Isi awal Menu Mulai: aplikasi favorit di desktopnya, dalam bentuk yang sama dengan Export-StartLayout milik Windows.
pub fn start_layout(_folder: &Path) -> String {
    let pins: Vec<_> = shortcuts::pinned().into_iter().map(|s| serde_json::json!({ "desktopAppId": s.id })).collect();
    serde_json::json!({ "pinnedList": pins }).to_string()
}
