//! Nada peringatan yang dibuat sendiri, sehingga tidak bergantung pada berkas suara pihak lain.
pub use crate::shared::tone::*;
use crate::settings::AlertSound;
use windows::{
    Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT},
    core::PCWSTR,
};

pub fn play(sound: AlertSound, volume: i32) {
    if sound == AlertSound::None || volume == 0 || cfg!(test) {
        return;
    }
    // Diputar sampai habis di thread sendiri, karena datanya harus tetap ada selama berbunyi.
    std::thread::spawn(move || {
        let w = wave(sound, volume);
        let _ = unsafe { PlaySoundW(PCWSTR(w.as_ptr().cast()), None, SND_MEMORY | SND_NODEFAULT) };
    });
}

