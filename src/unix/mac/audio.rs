//! Volume keluaran bawaan lewat Core Audio. Semua perubahannya berurutan di satu thread.
use super::outputs;
use crate::news::{Link, News};
pub use crate::shared::audio::*;
use objc2_core_audio::*;
use std::{
    ffi::c_void,
    ptr::{NonNull, null, null_mut},
    sync::mpsc::{Sender, channel},
};

/// Pusat Core Audio, yang memegang daftar perangkat dan pilihan bawaannya.
pub(super) const SYSTEM: AudioObjectID = kAudioObjectSystemObject as AudioObjectID;
pub(super) const ANY: u32 = kAudioObjectPropertyScopeGlobal;
pub(super) const OUT: u32 = kAudioObjectPropertyScopeOutput;
/// kAudioHardwareServiceDeviceProperty_VirtualMainVolume: volume yang sama dengan penggeser di bar menu, untuk semua salurannya sekaligus.
const WHOLE: u32 = u32::from_be_bytes(*b"vmvc");

pub(super) const fn at(selector: u32, scope: u32, element: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: selector, mScope: scope, mElement: element }
}
/// Sifat berukuran tetap; None bila perangkatnya tidak punya.
pub(super) fn get<T: Copy + Default>(object: AudioObjectID, what: AudioObjectPropertyAddress) -> Option<T> {
    let (what, mut value, mut size) = (NonNull::from(&what), T::default(), size_of::<T>() as u32);
    let ok = unsafe { AudioObjectHasProperty(object, what) && AudioObjectGetPropertyData(object, what, 0, null(), NonNull::from(&mut size), NonNull::from(&mut value).cast()) == 0 };
    (ok && size as usize == size_of::<T>()).then_some(value)
}
/// Salah bila perangkatnya tidak punya sifat ini, atau sifatnya tidak bisa diubah.
pub(super) fn set<T: Copy>(object: AudioObjectID, what: AudioObjectPropertyAddress, value: T) -> bool {
    let (what, mut can) = (NonNull::from(&what), 0u8);
    unsafe {
        AudioObjectHasProperty(object, what)
            && AudioObjectIsPropertySettable(object, what, NonNull::from(&mut can)) == 0
            && can != 0
            && AudioObjectSetPropertyData(object, what, 0, null(), size_of::<T>() as u32, NonNull::from(&value).cast()) == 0
    }
}

/// Saluran kiri dan kanannya, untuk perangkat yang tidak punya satu volume bersama.
fn sides(device: AudioObjectID) -> [u32; 2] {
    get(device, at(kAudioDevicePropertyPreferredChannelsForStereo, OUT, 0)).unwrap_or([1, 2])
}
fn volume(element: u32) -> AudioObjectPropertyAddress {
    at(kAudioDevicePropertyVolumeScalar, OUT, element)
}
fn level(device: AudioObjectID) -> Option<f32> {
    let each = || sides(device).into_iter().filter_map(|c| get::<f32>(device, volume(c))).reduce(f32::max);
    get(device, at(WHOLE, OUT, 0)).or_else(|| get(device, volume(0))).or_else(each)
}
fn set_level(device: AudioObjectID, to: f32) {
    if !set(device, at(WHOLE, OUT, 0), to) && !set(device, volume(0), to) {
        for c in sides(device) {
            set(device, volume(c), to);
        }
    }
}
/// Sebagian perangkat tidak punya sakelar senyap. Volumenya dinolkan, dan yang semula diingat di `before`.
fn quiet(device: AudioObjectID, on: bool, before: &mut Option<f32>) {
    if set(device, at(kAudioDevicePropertyMute, OUT, 0), u32::from(on)) {
        return;
    }
    if !on {
        before.take().into_iter().for_each(|v| set_level(device, v));
    } else if let Some(v) = level(device).filter(|v| *v > 0.0) {
        *before = Some(v);
        set_level(device, 0.0);
    }
}
fn muted(device: AudioObjectID, before: &Option<f32>) -> bool {
    get::<u32>(device, at(kAudioDevicePropertyMute, OUT, 0)).map_or_else(|| before.is_some() && level(device) == Some(0.0), |m| m != 0)
}

/// Dipanggil Core Audio dari threadnya sendiri.
unsafe extern "C-unwind" fn heard(_: AudioObjectID, count: u32, all: NonNull<AudioObjectPropertyAddress>, to: *mut c_void) -> i32 {
    let (all, to) = unsafe { (std::slice::from_raw_parts(all.as_ptr(), count as usize), &*to.cast::<Sender<Ask>>()) };
    // Di Mac Intel, memasang headphone hanya mengganti sumber perangkat yang sama.
    let other = [kAudioHardwarePropertyDefaultOutputDevice, kAudioHardwarePropertyServiceRestarted, kAudioDevicePropertyDataSource];
    let _ = to.send(if all.iter().any(|a| other.contains(&a.mSelector)) { Ask::Device } else { Ask::Changed });
    0
}

/// Perangkat keluaran bawaan yang sedang didengarkan; berhenti didengarkan saat dibuang.
struct Followed {
    id: AudioObjectID,
    ear: &'static Sender<Ask>,
}
impl Followed {
    fn new(ear: &'static Sender<Ask>) -> Option<Followed> {
        let f = Followed { id: outputs::default()?, ear };
        f.each(|object, what, to| unsafe { AudioObjectAddPropertyListener(object, what, Some(heard), to) });
        Some(f)
    }
    fn each(&self, act: impl Fn(AudioObjectID, NonNull<AudioObjectPropertyAddress>, *mut c_void) -> i32) {
        let [left, right] = sides(self.id);
        for what in [at(WHOLE, OUT, 0), volume(0), volume(left), volume(right), at(kAudioDevicePropertyMute, OUT, 0), at(kAudioDevicePropertyDataSource, OUT, 0)] {
            act(self.id, NonNull::from(&what), pointer(self.ear));
        }
    }
}
impl Drop for Followed {
    fn drop(&mut self) {
        self.each(|object, what, to| unsafe { AudioObjectRemovePropertyListener(object, what, Some(heard), to) });
    }
}
fn pointer(ear: &'static Sender<Ask>) -> *mut c_void {
    (ear as *const Sender<Ask>).cast_mut().cast()
}

pub fn start(link: Link) -> Sender<Ask> {
    let (to, from) = channel();
    if cfg!(test) {
        return to;
    }
    // Kabar dari sistemnya bisa datang kapan saja, jadi tempat mengirimnya tidak pernah dibuang.
    let ear: &'static Sender<Ask> = Box::leak(Box::new(to.clone()));
    std::thread::spawn(move || {
        // kAudioHardwarePropertyRunLoop kosong berarti kabarnya dikirim dari thread Core Audio sendiri, bukan menumpang thread utama.
        let (own, none) = (at(u32::from_be_bytes(*b"rnlp"), ANY, 0), null_mut::<c_void>());
        unsafe { AudioObjectSetPropertyData(SYSTEM, NonNull::from(&own), 0, null(), size_of_val(&none) as u32, NonNull::from(&none).cast()) };
        for what in [kAudioHardwarePropertyDefaultOutputDevice, kAudioHardwarePropertyServiceRestarted] {
            unsafe { AudioObjectAddPropertyListener(SYSTEM, NonNull::from(&at(what, ANY, 0)), Some(heard), pointer(ear)) };
        }
        let mut now = Followed::new(ear);
        let mut worn = now.as_ref().map(|f| outputs::headset(f.id));
        let (mut last, mut before) = (None::<(f32, bool)>, None);
        let tell = |now: &Option<Followed>, last: &mut Option<(f32, bool)>, before: &Option<f32>| {
            let state = now.as_ref().and_then(|f| Some((level(f.id)?, muted(f.id, before))));
            if state != *last {
                link.send(News::Volume { level: state.map(|s| s.0), muted: state.is_some_and(|s| s.1), by_user: last.is_some() && state.is_some() });
                *last = state;
            }
        };
        tell(&now, &mut last, &before);
        while let Ok(mut ask) = from.recv() {
            // Selagi penggeser digerakkan, hanya nilai terakhir yang perlu dikirim.
            while matches!(ask, Ask::Level(_) | Ask::Changed) {
                match from.try_recv() {
                    Ok(next) => ask = if matches!(next, Ask::Changed) { ask } else { next },
                    Err(_) => break,
                }
            }
            match (&ask, now.as_ref().map(|f| f.id)) {
                (Ask::Level(x), Some(d)) => {
                    before = None;
                    set_level(d, x.clamp(0.0, 1.0));
                }
                (Ask::Mute(on), Some(d)) => quiet(d, *on, &mut before),
                (Ask::Step(up), Some(d)) => {
                    if *up {
                        quiet(d, false, &mut before);
                    }
                    // Seperenam belas, seperti tombol volume di keyboard Mac.
                    let step = (level(d).unwrap_or(0.0) * 16.0).round() + if *up { 1.0 } else { -1.0 };
                    set_level(d, (step / 16.0).clamp(0.0, 1.0));
                }
                (Ask::Toggle, Some(d)) => quiet(d, !muted(d, &before), &mut before),
                (Ask::Device, _) => {
                    drop(now.take());
                    (now, before) = (Followed::new(ear), None);
                    let new = now.as_ref().map(|f| outputs::headset(f.id));
                    if let (Some(a), Some(b)) = (worn, new)
                        && a != b
                    {
                        link.send(News::Headset(b));
                    }
                    worn = new.or(worn);
                }
                _ => {}
            }
            // Tombol volume tetap menampilkan indikatornya walau nilainya sudah mentok.
            if matches!(ask, Ask::Step(_) | Ask::Toggle) {
                last = last.map(|l| (-1.0, l.1));
            }
            tell(&now, &mut last, &before);
        }
    });
    to
}
