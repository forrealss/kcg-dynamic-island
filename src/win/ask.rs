//! Kotak pesan bawaan Windows. Menunggu sampai dijawab, jadi dipanggil dari thread sendiri.
use super::window::{Handle, handle};
use windows::{
    Win32::UI::WindowsAndMessaging::*,
    core::{HSTRING, w},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Info,
    Warning,
}

fn show(owner: isize, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(Some(handle(owner)).filter(|h: &Handle| !h.is_invalid()), &HSTRING::from(text), w!("KCG Notch"), style | MB_SETFOREGROUND) }
}
/// Memberi tahu sesuatu.
pub fn tell(owner: isize, text: &str, mark: Mark) {
    show(owner, text, MB_OK | if mark == Mark::Info { MB_ICONINFORMATION } else { MB_ICONWARNING });
}
/// Pertanyaan ya atau tidak; benar bila disetujui.
pub fn agree(owner: isize, text: &str) -> bool {
    show(owner, text, MB_YESNO | MB_ICONQUESTION) == IDYES
}
