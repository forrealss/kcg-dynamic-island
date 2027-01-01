//! Layar kedua: 1 layar ini saja, 2 gandakan, 4 perluas, 8 layar kedua saja.
use objc2_core_graphics::*;
use std::ptr::null_mut;

/// Semua layar yang terpasang, termasuk yang sedang menjadi cermin.
fn displays() -> Vec<u32> {
    let (mut ids, mut n) = ([0u32; 16], 0);
    let ok = !cfg!(test) && unsafe { CGGetOnlineDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) } == CGError::Success;
    if ok { ids[..n as usize].to_vec() } else { vec![] }
}
/// Salah bila tidak ada layar kedua untuk pilihan itu. Mematikan salah satu layar tidak bisa di macOS.
pub fn set(mode: u32) -> bool {
    let (all, main) = (displays(), CGMainDisplayID());
    if all.len() < 2 || !matches!(mode, 2 | 4) {
        return false;
    }
    let mut change = null_mut();
    unsafe {
        if CGBeginDisplayConfiguration(&mut change) != CGError::Success {
            return false;
        }
        for other in all.into_iter().filter(|d| *d != main) {
            // Nol berarti berhenti menjadi cermin.
            CGConfigureDisplayMirrorOfDisplay(change, other, if mode == 2 { main } else { 0 });
        }
        CGCompleteDisplayConfiguration(change, CGConfigureOption::Permanently) == CGError::Success
    }
}
/// Pilihan yang sedang berlaku.
pub fn read() -> Option<u32> {
    match displays() {
        all if all.is_empty() => None,
        all if all.len() == 1 => Some(1),
        all if all.iter().any(|d| CGDisplayMirrorsDisplay(*d) != 0) => Some(2),
        _ => Some(4),
    }
}
