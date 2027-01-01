//! Memutar suara.
use objc2::{AnyThread, rc::{Retained, autoreleasepool}};
use objc2_app_kit::NSSound;
use objc2_foundation::{NSData, NSString};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

pub struct Sound {
    sound: Retained<NSSound>,
    start: Instant,
    /// Batas lama dalam detik; dua detik terakhirnya dikecilkan supaya tidak terpotong tiba-tiba.
    most: Option<f64>,
    volume: f64,
}
impl Sound {
    pub fn play(path: &str, volume: f64, most: Option<f64>) -> Option<Sound> {
        if cfg!(test) {
            return None;
        }
        let sound = NSSound::initWithContentsOfFile_byReference(NSSound::alloc(), &NSString::from_str(path), true)?;
        sound.setVolume(volume as f32);
        sound.play().then(|| Sound { sound, start: Instant::now(), most, volume })
    }
    /// Sudah selesai; juga mengecilkan suaranya menjelang batasnya.
    pub fn over(&self) -> bool {
        let played = self.start.elapsed().as_secs_f64();
        if let Some(left) = self.most.map(|m| m - played) {
            if left <= 0.0 {
                return true;
            }
            if left < 2.0 {
                self.sound.setVolume((self.volume * left / 2.0) as f32);
            }
        }
        played > 1.0 && !self.sound.isPlaying()
    }
}
impl Drop for Sound {
    fn drop(&mut self) {
        self.sound.stop();
    }
}

/// Membunyikan WAV sampai selesai.
pub fn ring(wave: &[u8]) {
    if cfg!(test) {
        return;
    }
    autoreleasepool(|_| {
        let Some(sound) = NSSound::initWithData(NSSound::alloc(), &NSData::with_bytes(wave)) else { return };
        // Tidak menunggu selamanya bila perangkat suaranya dicabut di tengah jalan. Lama yang bukan angka dianggap nol.
        let end = Instant::now() + Duration::from_secs_f64(sound.duration().max(0.0).min(30.0) + 1.0);
        if sound.play() {
            while sound.isPlaying() && Instant::now() < end {
                sleep(Duration::from_millis(20));
            }
            // Ujungnya masih di perjalanan, terutama ke headset Bluetooth.
            sleep(Duration::from_millis(250));
        }
    });
}
