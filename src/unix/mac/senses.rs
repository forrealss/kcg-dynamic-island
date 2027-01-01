//! Hal yang ditanyakan sesekali: lama diam, layar yang harus tetap menyala, kolom kata sandi, dan lokasi perangkat.
use super::cfkit::{declared, dict, number, turn};
use crate::gfx::Result;
use objc2::{
    AnyThread, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_core_foundation::{CFDictionary, CFRetained};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};
use objc2_core_location::*;
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
use objc2_io_kit::{IOPMCopyAssertionsStatus, kIOReturnSuccess};
use std::{
    ptr::{NonNull, null},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::{Duration, Instant},
};

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

/// Lama sejak mouse atau keyboard terakhir disentuh, dalam milidetik.
pub fn idle() -> u32 {
    if cfg!(test) {
        return 0;
    }
    // Nomor ini berarti masukan apa pun (kCGAnyInputEventType).
    (CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::CombinedSessionState, CGEventType(u32::MAX)) * 1000.0) as u32
}
/// Ada aplikasi yang meminta layar tetap menyala, misalnya pemutar video atau presentasi.
pub fn screen_in_use() -> bool {
    if cfg!(test) {
        return false;
    }
    let mut found = null::<CFDictionary>();
    let ok = unsafe { IOPMCopyAssertionsStatus(&mut found) } == kIOReturnSuccess;
    let Some(all) = NonNull::new(found.cast_mut()).filter(|_| ok).map(|d| unsafe { CFRetained::from_raw(d) }) else { return false };
    ["PreventUserIdleDisplaySleep", "NoDisplaySleepAssertion"].iter().any(|k| number(dict(&all), k).is_some_and(|n| n > 0.0))
}

/// Jenis kolomnya tidak ditanyakan. macOS sendiri menandai bahwa ada kolom kata sandi yang sedang dipakai, karena selama itu
/// ketikannya tidak boleh didengar aplikasi lain.
pub struct Passwords;
impl Passwords {
    pub fn new() -> Result<Passwords> {
        Ok(Passwords)
    }
    pub fn typing(&self) -> bool {
        !cfg!(test) && unsafe { IsSecureEventInputEnabled() } != 0
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "HanzDeckLokasi"]
    struct Ear;

    unsafe impl NSObjectProtocol for Ear {}

    /// Sistemnya hanya bekerja bila ada yang mendengarkan; hasilnya sendiri dibaca dari `location`.
    unsafe impl CLLocationManagerDelegate for Ear {
        #[unsafe(method(locationManager:didUpdateLocations:))]
        fn moved(&self, _: &CLLocationManager, _: &NSArray<CLLocation>) {}
        #[unsafe(method(locationManager:didFailWithError:))]
        fn failed(&self, _: &CLLocationManager, _: &NSError) {}
    }
);

fn allowed(m: &CLLocationManager) -> bool {
    matches!(unsafe { m.authorizationStatus() }, CLAuthorizationStatus::AuthorizedAlways | CLAuthorizationStatus::AuthorizedWhenInUse)
}
/// Meminta izin lokasi bila belum pernah ditanyakan, lalu menunggu jawabannya. Pertanyaannya hilang bila `m` dibuang.
fn ask(m: &CLLocationManager, patience: Duration) -> bool {
    let open = || unsafe { m.authorizationStatus() } == CLAuthorizationStatus::NotDetermined;
    // Tanpa alasan di Info.plist, macOS tidak pernah menanyakannya.
    if open() && ["NSLocationUsageDescription", "NSLocationWhenInUseUsageDescription"].iter().any(|k| declared(k)) {
        unsafe { m.requestWhenInUseAuthorization() };
        let end = Instant::now() + patience;
        while open() && Instant::now() < end {
            turn(Duration::from_millis(250));
        }
    }
    allowed(m)
}
/// Lokasi sudah diizinkan; nama jaringan Wi-Fi juga bergantung padanya. Bila belum pernah ditanyakan, ditanyakan di latar, sekali saja.
pub(super) fn may_locate() -> bool {
    static ASKED: AtomicBool = AtomicBool::new(false);
    let new = || unsafe { CLLocationManager::new() };
    let ok = allowed(&new());
    if !ok && !ASKED.swap(true, Relaxed) {
        std::thread::spawn(move || autoreleasepool(|_| ask(&new(), Duration::from_secs(180))));
    }
    ok
}

/// Lokasi perangkat bila diizinkan: lintang, bujur, dan ketinggian.
pub fn location() -> Option<(f64, f64, f64)> {
    if cfg!(test) {
        return None;
    }
    autoreleasepool(|_| unsafe {
        let m = CLLocationManager::new();
        if !CLLocationManager::locationServicesEnabled_class() || !ask(&m, Duration::from_secs(60)) {
            return None;
        }
        let ear: Retained<Ear> = msg_send![Ear::alloc(), init];
        m.setDelegate(Some(ProtocolObject::from_ref(&*ear)));
        m.setDesiredAccuracy(3000.0);
        m.startUpdatingLocation();
        let end = Instant::now() + Duration::from_secs(12);
        // Lokasi yang sudah diketahui dalam enam jam terakhir langsung dipakai.
        let found = loop {
            let here = m.location().filter(|l| l.horizontalAccuracy() >= 0.0 && l.timestamp().timeIntervalSinceNow() > -6.0 * 3600.0);
            if here.is_some() || Instant::now() > end {
                break here;
            }
            turn(Duration::from_millis(250));
        };
        m.stopUpdatingLocation();
        found.map(|l| (l.coordinate().latitude, l.coordinate().longitude, l.altitude().max(0.0)))
    })
}
