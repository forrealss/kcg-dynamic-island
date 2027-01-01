//! Nada peringatan.
use crate::settings::AlertSound;
pub use crate::shared::tone::*;

pub fn play(sound: AlertSound, volume: i32) {
    if sound == AlertSound::None || volume == 0 || cfg!(test) {
        return;
    }
    std::thread::spawn(move || super::sound::ring(&wave(sound, volume)));
}
