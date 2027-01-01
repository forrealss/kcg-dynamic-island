//! Membacakan teks dengan suara bawaan Windows; tidak memakai internet.
use std::{
    sync::mpsc::{Sender, channel},
    time::Duration,
};
use windows::{
    Media::SpeechSynthesis::{SpeechSynthesizer, VoiceInformation},
    Storage::Streams::{DataReader, IRandomAccessStream},
    Win32::{
        Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT},
        System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
    },
    core::{HSTRING, Interface, PCWSTR, Result},
};

fn voice(language: &str) -> Option<VoiceInformation> {
    SpeechSynthesizer::AllVoices().ok()?.into_iter().find(|v| v.Language().is_ok_and(|l| l.to_string_lossy().to_lowercase().starts_with(language)))
}

/// Ada suara terpasang untuk bahasa ini, misalnya "id".
pub fn has(language: &str) -> bool {
    voice(language).is_some()
}

/// Membacakan teks tanpa menahan pemanggilnya. Yang menumpuk dibacakan satu per satu.
pub fn say(text: &str, language: &str) {
    say_at(text, language, 1.0);
}

/// `volume` dari 0 sampai 1.
pub fn say_at(text: &str, language: &str, volume: f64) {
    say_then(text, language, volume, Duration::ZERO, || true, || {});
}

/// Membacakan setelah menunggu `wait`, misalnya sampai nada yang sedang berbunyi selesai, selama `still` masih benar.
/// `done` dijalankan sesudahnya, juga bila tidak ada suara yang bisa dipakai.
pub fn say_then(text: &str, language: &str, volume: f64, wait: Duration, still: impl Fn() -> bool + Send + 'static, done: impl FnOnce() + Send + 'static) {
    static TO: std::sync::OnceLock<Sender<Box<dyn FnOnce() + Send>>> = std::sync::OnceLock::new();
    if cfg!(test) || text.is_empty() || volume <= 0.0 {
        return done();
    }
    let to = TO.get_or_init(|| {
        let (to, from) = channel::<Box<dyn FnOnce() + Send>>();
        std::thread::spawn(move || {
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            while let Ok(job) = from.recv() {
                job();
            }
        });
        to
    });
    let (text, language) = (text.to_owned(), language.to_owned());
    let _ = to.send(Box::new(move || {
        std::thread::sleep(wait);
        if let Some(w) = still().then(|| wave(&text, &language, volume.min(1.0)).ok()).flatten().filter(|_| still()) {
            let _ = unsafe { PlaySoundW(PCWSTR(w.as_ptr().cast()), None, SND_MEMORY | SND_NODEFAULT) };
        }
        done();
    }));
}

/// Rekaman WAV.
fn wave(text: &str, language: &str, volume: f64) -> Result<Vec<u8>> {
    let s = SpeechSynthesizer::new()?;
    s.Options()?.SetAudioVolume(volume)?;
    if let Some(v) = voice(language) {
        s.SetVoice(&v)?;
    }
    let stream = s.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.join()?;
    let bytes = bytes_of(&stream.cast()?)?;
    let _ = (stream.Close(), s.Close());
    Ok(bytes)
}

/// Seluruh isi aliran WinRT.
pub fn bytes_of(stream: &IRandomAccessStream) -> Result<Vec<u8>> {
    let size = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "memakai suara Windows, tanpa dibunyikan"]
    fn rekaman_suara() {
        let w = super::wave("merah", "id", 0.5).unwrap();
        assert!(&w[..4] == b"RIFF" && w.len() > 8000);
    }
}
