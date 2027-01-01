//! Volume perangkat keluaran bawaan. Semua panggilan COM berurutan di satu thread.
use crate::news::{Link, News};
use std::sync::mpsc::{Sender, channel};
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{Endpoints::*, *},
        System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, STGM_READ},
    },
    core::*,
};

pub enum Ask {
    Level(f32),
    Mute(bool),
    /// Satu langkah naik atau turun, seperti tombol di keyboard.
    Step(bool),
    Toggle,
    Device,
    Changed,
}

#[implement(IAudioEndpointVolumeCallback)]
struct Changes(Sender<Ask>);
impl IAudioEndpointVolumeCallback_Impl for Changes_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Ask::Changed);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct Devices(Sender<Ask>);
impl IMMNotificationClient_Impl for Devices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            let _ = self.0.send(Ask::Device);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

pub fn start(link: Link) -> Sender<Ask> {
    let (to, from) = channel();
    let me = to.clone();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(all) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return };
        let devices: IMMNotificationClient = Devices(me.clone()).into();
        let _ = all.RegisterEndpointNotificationCallback(&devices);
        let changes: IAudioEndpointVolumeCallback = Changes(me.clone()).into();
        let connect = || -> Result<IAudioEndpointVolume> {
            let v: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
            v.RegisterControlChangeNotify(&changes)?;
            Ok(v)
        };
        // Bentuk perangkatnya: 3 headphone, 5 headset.
        let headset = || -> Option<bool> {
            let store = all.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.OpenPropertyStore(STGM_READ).ok()?;
            let form = u32::try_from(&store.GetValue(&PKEY_AudioEndpoint_FormFactor).ok()?).ok()?;
            Some(form == 3 || form == 5)
        };
        let mut worn = headset();
        let mut now = connect().ok();
        let mut last = None;
        let tell = |now: &Option<IAudioEndpointVolume>, last: &mut Option<(f32, bool)>| {
            let state = now.as_ref().and_then(|v| Some((v.GetMasterVolumeLevelScalar().ok()?, v.GetMute().ok()?.as_bool())));
            if state != *last {
                link.send(News::Volume { level: state.map(|s| s.0), muted: state.is_some_and(|s| s.1), by_user: last.is_some() && state.is_some() });
                *last = state;
            }
        };
        tell(&now, &mut last);
        while let Ok(mut ask) = from.recv() {
            // Selagi penggeser digerakkan, hanya nilai terakhir yang perlu dikirim.
            while matches!(ask, Ask::Level(_) | Ask::Changed) {
                match from.try_recv() {
                    Ok(next) => ask = if matches!(next, Ask::Changed) { ask } else { next },
                    Err(_) => break,
                }
            }
            match (&ask, &now) {
                (Ask::Level(x), Some(v)) => {
                    let _ = v.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), &GUID::zeroed());
                }
                (Ask::Mute(on), Some(v)) => {
                    let _ = v.SetMute(*on, &GUID::zeroed());
                }
                (Ask::Step(up), Some(v)) => {
                    let _ = if *up { v.VolumeStepUp(&GUID::zeroed()).and_then(|_| v.SetMute(false, &GUID::zeroed())) } else { v.VolumeStepDown(&GUID::zeroed()) };
                }
                (Ask::Toggle, Some(v)) => {
                    let _ = v.GetMute().and_then(|m| v.SetMute(!m.as_bool(), &GUID::zeroed()));
                }
                (Ask::Device, _) => {
                    if let Some(v) = now.take() {
                        let _ = v.UnregisterControlChangeNotify(&changes);
                    }
                    now = connect().ok();
                    let new = headset();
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
            tell(&now, &mut last);
        }
    });
    to
}
