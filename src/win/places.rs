//! Folder khusus, Tempat Sampah, dan desktop.
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND},
        Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
        Storage::FileSystem::GetDriveTypeW,
        System::{
            Com::CoTaskMemFree,
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
        UI::{
            Input::KeyboardAndMouse::{VK_D, VK_LWIN},
            Shell::*,
        },
    },
    core::{GUID, HSTRING, PCWSTR, PWSTR, Result},
};

pub const RECYCLE_BIN: &str = "shell:RecycleBinFolder";

fn known(id: &GUID) -> String {
    unsafe {
        let Ok(p) = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None) else { return String::new() };
        let text = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        text
    }
}
pub fn downloads() -> String {
    known(&FOLDERID_Downloads)
}
/// Folder untuk tangkapan layar.
pub fn screenshots() -> String {
    let pictures = known(&FOLDERID_Pictures);
    format!("{}\\Screenshots", if pictures.is_empty() { "C:" } else { &pictures })
}
pub fn documents() -> String {
    known(&FOLDERID_Documents)
}

/// SID pengguna ini; nama folder miliknya di dalam Tempat Sampah.
fn sid() -> Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let (mut data, mut n) = ([0u64; 32], 0);
        let read = GetTokenInformation(token, TokenUser, Some(data.as_mut_ptr().cast()), size_of_val(&data) as u32, &mut n);
        let _ = CloseHandle(token);
        read?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW((*data.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text)?;
        let out = text.to_string().unwrap_or_default();
        windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(text.0.cast())));
        Ok(out)
    }
}
/// Cukup mencari satu berkas: menghitung ukuran semuanya terasa lama bila isinya banyak. Dipanggil dari thread latar.
pub fn recycle_bin_empty() -> bool {
    let Ok(sid) = sid() else { return true };
    !(b'A'..=b'Z').map(|l| format!("{}:\\", l as char)).any(|root| {
        // 2 lepasan, 3 tetap.
        matches!(unsafe { GetDriveTypeW(&HSTRING::from(&root)) }, 2 | 3)
            && std::fs::read_dir(format!("{root}$Recycle.Bin\\{sid}")).is_ok_and(|d| d.flatten().any(|f| f.file_name().to_string_lossy().starts_with("$I")))
    })
}
/// Windows menanyakan dulu sebelum benar-benar menghapus.
pub fn empty_recycle_bin(owner: HWND) {
    let _ = unsafe { SHEmptyRecycleBinW(Some(owner), PCWSTR::null(), 0) };
}
/// Memindahkan ke Tempat Sampah, jadi masih bisa dipulihkan.
pub fn recycle(paths: &[String]) {
    let from: Vec<u16> = paths.join("\0").encode_utf16().chain([0, 0]).collect();
    let mut work = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: FOF_ALLOWUNDO.0 as u16, ..Default::default() };
    unsafe { SHFileOperationW(&mut work) };
}
/// Menekan Win+D: menurunkan semua jendela, atau mengembalikannya.
pub fn toggle_desktop() {
    super::shell::press(&[VK_LWIN, VK_D]);
}
