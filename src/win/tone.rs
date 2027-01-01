//! Nada peringatan yang dibuat sendiri, sehingga tidak bergantung pada berkas suara pihak lain.
use crate::settings::AlertSound;
use windows::{
    Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT},
    core::PCWSTR,
};

const RATE: usize = 44_100;

/// WAV mono 16-bit. Volume 0 sampai 100.
fn wave(sound: AlertSound, volume: i32) -> Vec<u8> {
    // (frekuensi, mulai detik, lama luruh, kekuatan)
    let notes: &[(f64, f64, f64, f64)] = match sound {
        AlertSound::Bell => &[(880.0, 0.0, 0.55, 0.6), (1320.0, 0.16, 0.7, 0.5), (1760.0, 0.16, 0.35, 0.18)],
        AlertSound::Soft => &[(523.25, 0.0, 0.35, 0.6), (659.25, 0.12, 0.45, 0.5)],
        AlertSound::Rise => &[(523.25, 0.0, 0.3, 0.5), (659.25, 0.14, 0.3, 0.5), (783.99, 0.28, 0.6, 0.55)],
        AlertSound::None => &[],
    };
    let seconds = notes.iter().map(|n| n.1 + n.2 * 3.2).fold(0.05, f64::max);
    let mut samples = vec![0.0f64; (seconds * RATE as f64) as usize];
    for &(hz, start, decay, gain) in notes {
        for (i, s) in samples.iter_mut().enumerate().skip((start * RATE as f64) as usize) {
            let t = i as f64 / RATE as f64 - start;
            let round = std::f64::consts::TAU * hz * t;
            *s += (round.sin() + 0.25 * (2.0 * round).sin() * (-t * 6.0).exp()) * gain * (t / 0.008).clamp(0.0, 1.0) * (-t / decay * 2.2).exp();
        }
    }
    let level = (volume.clamp(0, 100) as f64 / 100.0).powf(1.6) * 0.62;
    let bytes = samples.len() as u32 * 2;
    let mut w = Vec::with_capacity(44 + bytes as usize);
    w.extend(b"RIFF");
    w.extend((36 + bytes).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1, 0, 1, 0]);
    w.extend((RATE as u32).to_le_bytes());
    w.extend((RATE as u32 * 2).to_le_bytes());
    w.extend([2, 0, 16, 0]);
    w.extend(b"data");
    w.extend(bytes.to_le_bytes());
    w.extend(samples.iter().flat_map(|s| (((s * level).clamp(-1.0, 1.0) * i16::MAX as f64) as i16).to_le_bytes()));
    w
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nada_berformat_wav_dan_mengikuti_volume() {
        let peak = |v: &[u8]| v[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max().unwrap();
        for s in [AlertSound::Bell, AlertSound::Soft, AlertSound::Rise] {
            let (loud, quiet) = (wave(s, 100), wave(s, 30));
            assert_eq!(&loud[..4], b"RIFF");
            assert_eq!(u32::from_le_bytes(loud[40..44].try_into().unwrap()) as usize, loud.len() - 44);
            assert!(peak(&loud) > 8000 && peak(&quiet) < peak(&loud) / 3);
        }
    }
}
