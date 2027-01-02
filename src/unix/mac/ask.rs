//! Kotak pesan bawaan macOS. Menunggu sampai dijawab, jadi dipanggil dari thread sendiri.
use super::{
    sys::{self, ns},
    view::desk,
};
use crate::lang::{self, t};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse};
use objc2_core_foundation::{CFString, CFUserNotification};
use std::sync::mpsc::channel;

#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Info,
    Warning,
}
/// Memberi tahu sesuatu.
pub fn tell(owner: isize, text: &str, mark: Mark) {
    show(owner, text, mark, &[t("OK")]);
}
/// Pertanyaan ya atau tidak; benar bila disetujui.
pub fn agree(owner: isize, text: &str) -> bool {
    // Di tabel terjemahannya "Tidak" berarti "tidak pernah".
    let (yes, no) = match lang::code() {
        "en" => ("Yes", "No"),
        "es" => ("Sí", "No"),
        "ru" => ("Да", "Нет"),
        _ => ("Ya", "Tidak"),
    };
    show(owner, text, Mark::Info, &[yes.into(), no.into()])
}

/// Benar bila tombol pertamanya yang dipilih.
fn show(owner: isize, text: &str, mark: Mark, buttons: &[String]) -> bool {
    if cfg!(test) {
        return false;
    }
    sheet(owner, text, mark, buttons).unwrap_or_else(|| alone(text, mark, buttons))
}

/// Ditempelkan pada jendela berbingkai yang bertanya. Jendelanya tetap bisa menggambar selama menunggu; None bila tidak bisa.
fn sheet(owner: isize, text: &str, mark: Mark, buttons: &[String]) -> Option<bool> {
    if sys::main().is_some() || owner <= 0 {
        return None;
    }
    let (to, answer) = channel();
    let (text, buttons) = (text.to_owned(), buttons.to_vec());
    DispatchQueue::main().exec_async(move || {
        autoreleasepool(|_| {
            let window = desk().and_then(|d| Some((d.mtm, d.framed(owner)?))).filter(|w| w.1.isVisible());
            let Some((mtm, window)) = window else { return };
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&ns("KCG Notch"));
            alert.setInformativeText(&ns(&text));
            alert.setAlertStyle(if mark == Mark::Info { NSAlertStyle::Informational } else { NSAlertStyle::Warning });
            for b in &buttons {
                alert.addButtonWithTitle(&ns(b));
            }
            let done = RcBlock::new(move |r: NSModalResponse| {
                let _ = to.send(r == NSAlertFirstButtonReturn);
            });
            alert.beginSheetModalForWindow_completionHandler(&window, Some(&done));
        });
    });
    answer.recv().ok()
}

/// Ditampilkan sistemnya sendiri di luar proses ini, jadi notch tetap hidup selama menunggu dan boleh dipanggil dari thread mana pun.
fn alone(text: &str, mark: Mark, buttons: &[String]) -> bool {
    let (title, text) = (CFString::from_str("KCG Notch"), CFString::from_str(text));
    let names: Vec<_> = buttons.iter().map(|b| CFString::from_str(b)).collect();
    // 1: biasa, 2: peringatan. Jawaban 0 berarti tombol pertama.
    let (flags, mut answer) = (if mark == Mark::Info { 1 } else { 2 }, usize::MAX);
    let failed = unsafe { CFUserNotification::display_alert(0.0, flags, None, None, None, Some(&title), Some(&text), names.first().map(|n| &**n), names.get(1).map(|n| &**n), None, &mut answer) };
    failed == 0 && answer & 3 == 0
}
