//! Pembantu kecil untuk layanan macOS: kamus Core Foundation, pustaka privat, dan alasan pemakaian di Info.plist.
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFRunLoop, CFRunLoopRunResult, CFString, CFType, ConcreteType, kCFRunLoopDefaultMode};
use objc2_foundation::{NSBundle, NSString};
use std::{
    ffi::{CStr, c_void},
    time::Duration,
};

/// Kamus dari sistemnya; kuncinya selalu teks.
pub type Dict = CFDictionary<CFString, CFType>;

pub fn dict(d: &CFDictionary) -> &Dict {
    unsafe { d.cast_unchecked() }
}
/// Nilai yang jenisnya sudah diperiksa.
pub fn get<T: ConcreteType>(d: &Dict, key: &str) -> Option<CFRetained<T>> {
    d.get(&CFString::from_str(key))?.downcast().ok()
}
pub fn text(d: &Dict, key: &str) -> Option<String> {
    get::<CFString>(d, key).map(|t| t.to_string())
}
pub fn number(d: &Dict, key: &str) -> Option<f64> {
    get::<CFNumber>(d, key)?.as_f64()
}

/// Fungsi dari pustaka yang tidak didokumentasikan; None bila di macOS ini tidak ada.
///
/// # Safety
/// `F` harus penunjuk fungsi dengan tanda tangan yang benar.
pub unsafe fn private<F: Copy>(library: &CStr, name: &CStr) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
    unsafe {
        let open = libc::dlopen(library.as_ptr(), libc::RTLD_LAZY);
        let at = if open.is_null() { open } else { libc::dlsym(open, name.as_ptr()) };
        (!at.is_null()).then(|| std::mem::transmute_copy(&at))
    }
}

/// Alasan pemakaiannya tertulis di Info.plist. Tanpa itu macOS bukan menolak izinnya, tetapi langsung menghentikan programnya.
pub fn declared(key: &str) -> bool {
    NSBundle::mainBundle().objectForInfoDictionaryKey(&NSString::from_str(key)).is_some()
}

/// Menunggu sambil menerima kabar yang dikirim sistemnya ke thread ini.
pub fn turn(time: Duration) {
    if CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, time.as_secs_f64(), false) == CFRunLoopRunResult::Finished {
        // Belum ada yang didengarkan, jadi putarannya langsung selesai.
        std::thread::sleep(time);
    }
}
