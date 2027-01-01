//! Kecerahan layar bawaan lewat DisplayServices, pustaka yang juga dipakai tombol kecerahan. Tanpa pustaka itu fiturnya tidak tampil.
use super::cfkit::private;
use crate::news::{Link, News};
use objc2_core_graphics::{CGDisplayIsBuiltin, CGEventSource, CGEventSourceStateID, CGEventType, CGGetOnlineDisplayList};
use std::{
    ffi::{CStr, c_void},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Sender, channel},
    },
    time::Duration,
};

const LIBRARY: &CStr = c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";

/// Fungsinya menerima nomor layar, dan kecerahannya dari 0 sampai 1.
struct Services {
    get: unsafe extern "C" fn(u32, *mut f32) -> i32,
    set: unsafe extern "C" fn(u32, f32) -> i32,
    can: unsafe extern "C" fn(u32) -> u8,
    watch: Option<unsafe extern "C" fn(u32, *const c_void, *const c_void) -> i32>,
}
impl Services {
    fn open() -> Option<Services> {
        unsafe {
            Some(Services {
                get: private(LIBRARY, c"DisplayServicesGetBrightness")?,
                set: private(LIBRARY, c"DisplayServicesSetBrightness")?,
                can: private(LIBRARY, c"DisplayServicesCanChangeBrightness")?,
                watch: private(LIBRARY, c"DisplayServicesRegisterForBrightnessChangeNotifications"),
            })
        }
    }
    /// Layar bawaannya, atau layar Apple lain yang kecerahannya bisa diatur. Dicari lagi setiap kali, karena tutup laptopnya bisa ditutup.
    fn display(&self) -> Option<u32> {
        let (mut all, mut count) = ([0u32; 16], 0);
        let found = unsafe { CGGetOnlineDisplayList(16, all.as_mut_ptr(), &mut count) }.0 == 0;
        let able = all.iter().take(if found { count as usize } else { 0 }).filter(|d| unsafe { (self.can)(**d) } != 0);
        able.copied().min_by_key(|d| !CGDisplayIsBuiltin(*d))
    }
    fn read(&self, display: u32) -> Option<u8> {
        let mut now = 0.0;
        (unsafe { (self.get)(display, &mut now) } == 0).then(|| (now.clamp(0.0, 1.0) * 100.0).round() as u8)
    }
}

static MOVED: AtomicBool = AtomicBool::new(false);
static TO: OnceLock<Sender<Option<u8>>> = OnceLock::new();

/// Dipanggil sistemnya setiap kali kecerahannya berubah; keterangannya tidak dipakai, angkanya dibaca sendiri.
unsafe extern "C" fn moved() {
    MOVED.store(true, Relaxed);
    if let Some(to) = TO.get() {
        let _ = to.send(None);
    }
}
/// Tombol kecerahan baru saja ditekan. Sensor cahaya juga terus mengubah kecerahannya, dan itu tidak perlu indikator.
fn pressed() -> bool {
    // Kejadian nomor 14, NX_SYSDEFINED, adalah tombol media dan kecerahan; Core Graphics tidak memberinya nama.
    CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::CombinedSessionState, CGEventType(14)) < 1.0
}

/// Mengirim Some(persen) untuk mengatur, atau None untuk membaca ulang.
pub fn start(link: Link) -> Sender<Option<u8>> {
    let (to, from) = channel::<Option<u8>>();
    if cfg!(test) {
        return to;
    }
    let _ = TO.set(to.clone());
    std::thread::spawn(move || {
        let Some(services) = Services::open() else { return link.send(News::Brightness(None, false)) };
        let (mut watched, mut last, mut ask) = (None, None, None::<u8>);
        loop {
            let display = services.display();
            if let (Some(d), Some(watch), true) = (display, services.watch, display != watched) {
                // Letak penerima kabarnya tidak didokumentasikan, jadi ditaruh juga di tempat keterangan tambahannya.
                let f = moved as *const c_void;
                unsafe { watch(d, f, f) };
                watched = display;
            }
            let outside = MOVED.swap(false, Relaxed);
            match (ask, display) {
                (Some(percent), Some(d)) => {
                    unsafe { (services.set)(d, f32::from(percent.min(100)) / 100.0) };
                }
                _ => {
                    let now = display.and_then(|d| services.read(d));
                    if !outside || now != last {
                        link.send(News::Brightness(now, outside && pressed()));
                        last = now;
                    }
                }
            }
            // Perubahannya dianimasikan, jadi kabarnya beruntun.
            if outside {
                std::thread::sleep(Duration::from_millis(30));
            }
            let Ok(next) = from.recv() else { return };
            ask = next;
            while let Ok(next) = from.try_recv() {
                ask = next.or(ask);
            }
        }
    });
    to
}
