//! Pembantu kecil untuk memanggil pustaka macOS.
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_core_foundation::CFString;
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use std::ffi::{CStr, c_void};

/// Tanda sedang di thread utama; hanya di sana AppKit boleh dipanggil. Saat diuji selalu None, jadi desktopnya tidak tersentuh.
pub fn main() -> Option<MainThreadMarker> {
    if cfg!(test) { None } else { MainThreadMarker::new() }
}
/// Menjalankan pekerjaan pendek di thread utama dan menunggu hasilnya. None saat diuji, karena di sana tidak ada yang mengolah antreannya.
pub fn on_main<T: Send>(f: impl FnOnce(MainThreadMarker) -> T + Send) -> Option<T> {
    (!cfg!(test)).then(|| dispatch2::run_on_main(f))
}

pub fn ns(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}
/// Alamat berkas atau folder di disk.
pub fn file(path: &str) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&ns(path))
}
pub fn path(url: &NSURL) -> Option<String> {
    url.path().map(|p| p.to_string())
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: &'static CFString;
    fn AXIsProcessTrustedWithOptions(options: *const NSDictionary<NSString, AnyObject>) -> u8;
}
/// Sudah diberi izin Aksesibilitas, yang dibutuhkan untuk menekan atau menahan tombol di aplikasi lain. Bila belum, macOS
/// menampilkan permintaannya.
pub fn trusted() -> bool {
    if cfg!(test) {
        return false;
    }
    autoreleasepool(|_| unsafe {
        let yes: &AnyObject = &NSNumber::new_bool(true);
        let key: &NSString = kAXTrustedCheckOptionPrompt.as_ref();
        AXIsProcessTrustedWithOptions(&*NSDictionary::from_slices(&[key], &[yes])) != 0
    })
}

/// Fungsi sistem yang tidak ada di daftar resminya; null bila sudah tidak ada, jadi pemanggilnya harus bisa tanpanya.
pub fn hidden(name: &CStr) -> *mut c_void {
    unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) }
}
