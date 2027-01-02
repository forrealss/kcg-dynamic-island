//! Tombol volume di papan ketik, supaya indikatornya milik KCG Notch. Butuh izin Aksesibilitas; tanpa itu tombolnya tetap
//! bekerja seperti biasa dengan indikator bawaan macOS.
use super::{audio::Ask, sys};
use block2::RcBlock;
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSEvent;
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes, kCFRunLoopDefaultMode};
use objc2_core_graphics::*;
use std::{
    cell::OnceCell,
    ffi::c_void,
    ptr::{NonNull, null_mut},
    sync::mpsc::{Sender, channel},
};

/// Kejadian milik sistem, tempat tombol media dan volume datang.
const SYSTEM: u64 = 14;

/// Lingkaran milik thread pendengarnya. Menitipkan pekerjaan ke CFRunLoop boleh dari thread mana pun.
struct Loop(CFRetained<CFRunLoop>);
unsafe impl Send for Loop {}

pub struct VolumeKeys(Option<Loop>);
impl VolumeKeys {
    pub fn take(audio: Sender<Ask>) -> VolumeKeys {
        // Hanya dipanggil setelah pengguna sendiri memilih mengganti indikatornya, jadi izinnya boleh diminta di sini.
        if !sys::trusted() {
            return VolumeKeys(None);
        }
        let (ready, running) = channel();
        std::thread::spawn(move || autoreleasepool(|_| listen(audio, |l| ready.send(l).is_ok())));
        VolumeKeys(running.recv().ok())
    }
}
impl Drop for VolumeKeys {
    fn drop(&mut self) {
        if let Some(l) = &self.0 {
            // Dihentikan dari dalam, jadi juga berlaku bila lingkarannya belum sempat mulai.
            let end = RcBlock::new(|| CFRunLoop::current().iter().for_each(|l| l.stop()));
            unsafe { l.0.perform_block(kCFRunLoopDefaultMode.map(|m| m.as_ref()), Some(&end)) };
            l.0.wake_up();
        }
    }
}

struct Ear {
    audio: Sender<Ask>,
    tap: OnceCell<CFRetained<CFMachPort>>,
}
/// Berjalan sampai lingkarannya dihentikan.
fn listen(audio: Sender<Ask>, ready: impl FnOnce(Loop) -> bool) {
    let ear = Ear { audio, tap: OnceCell::new() };
    unsafe {
        let Some(tap) = CGEvent::tap_create(CGEventTapLocation::SessionEventTap, CGEventTapPlacement::HeadInsertEventTap, CGEventTapOptions::Default, 1 << SYSTEM, Some(pressed), (&raw const ear).cast_mut().cast()) else { return };
        let (Some(source), Some(here)) = (CFMachPort::new_run_loop_source(None, Some(&tap), 0), CFRunLoop::current()) else { return };
        here.add_source(Some(&source), kCFRunLoopCommonModes);
        let _ = ear.tap.set(tap.clone());
        if ready(Loop(here)) {
            CFRunLoop::run();
        }
        tap.invalidate();
    }
}

/// Tombol media dari data kejadiannya: nomor tombolnya, dan apakah sedang ditekan.
fn media(data: isize) -> (isize, bool) {
    (data >> 16 & 0xFFFF, data >> 8 & 0xFF == 0xA)
}
unsafe extern "C-unwind" fn pressed(_: CGEventTapProxy, kind: CGEventType, e: NonNull<CGEvent>, ear: *mut c_void) -> *mut CGEvent {
    let ear = unsafe { &*ear.cast::<Ear>() };
    if kind == CGEventType::TapDisabledByTimeout {
        // macOS mematikannya bila komputernya sempat terlalu sibuk untuk menjawab.
        if let Some(t) = ear.tap.get() {
            CGEvent::tap_enable(t, true);
        }
        return e.as_ptr();
    }
    let data = autoreleasepool(|_| NSEvent::eventWithCGEvent(unsafe { e.as_ref() }).filter(|n| n.subtype().0 == 8).map(|n| n.data1()));
    let Some((key, down)) = data.map(media) else { return e.as_ptr() };
    let ask = match key {
        0 => Ask::Step(true),
        1 => Ask::Step(false),
        7 => Ask::Toggle,
        _ => return e.as_ptr(),
    };
    if down {
        let _ = ear.audio.send(ask);
    }
    null_mut()
}

#[cfg(test)]
mod tests {
    #[test]
    fn tombol_dari_kejadiannya() {
        assert_eq!((super::media(0x0000_0A00), super::media(0x0001_0B00), super::media(0x0007_0A01)), ((0, true), (1, false), (7, true)));
    }
}
