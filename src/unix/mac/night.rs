//! Cahaya malam macOS, Night Shift, lewat CoreBrightness, pustaka yang juga dipakai Pusat Kontrol. Tanpa pustaka itu fiturnya tidak tampil.
use objc2::{
    ffi::objc_msgSend,
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, Sel},
    sel,
};
use std::ffi::CStr;

const LIBRARY: &CStr = c"/System/Library/PrivateFrameworks/CoreBrightness.framework/CoreBrightness";

/// Jawaban `getBlueLightStatus:`. Sisanya untuk kolom yang mungkin ditambahkan macOS yang lebih baru.
#[repr(C)]
struct Status {
    active: Bool,
    enabled: Bool,
    sun: Bool,
    mode: i32,
    times: [i32; 4],
    flags: u64,
    spare: [u64; 8],
}

/// None bila macOS atau layarnya tidak mendukung.
fn client() -> Option<Retained<AnyObject>> {
    unsafe {
        if libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_LAZY).is_null() {
            return None;
        }
        let class = AnyClass::get(c"CBBlueLightClient")?;
        let able: bool = msg_send![class, supportsBlueLightReduction];
        if able { msg_send![class, new] } else { None }
    }
}
fn read(c: &AnyObject) -> Option<bool> {
    // Bentuk jawabannya tidak didokumentasikan, jadi dipanggil langsung tanpa pemeriksaan jenis milik objc2.
    type Ask = unsafe extern "C" fn(*const AnyObject, Sel, *mut Status) -> Bool;
    unsafe {
        let ask: Ask = std::mem::transmute(objc_msgSend as *const ());
        let mut now: Status = std::mem::zeroed();
        ask(c, sel!(getBlueLightStatus:), &mut now).as_bool().then(|| now.enabled.as_bool())
    }
}
pub fn on() -> Option<bool> {
    read(&*client()?)
}
/// Salah bila keadaannya tidak berganti.
pub fn set(to: bool) -> bool {
    let Some(c) = client() else { return false };
    let done: bool = unsafe { msg_send![&*c, setEnabled: to] };
    done && read(&c) == Some(to)
}
