//! Membacakan teks dengan suara bawaan Windows; tidak memakai internet.
use std::sync::mpsc::{Sender, channel};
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
    static TO: std::sync::OnceLock<Sender<(String, String, f64)>> = std::sync::OnceLock::new();
    if cfg!(test) || text.is_empty() || volume <= 0.0 {
        return;
    }
    let to = TO.get_or_init(|| {
        let (to, from) = channel::<(String, String, f64)>();
        std::thread::spawn(move || {
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            while let Ok((text, language, volume)) = from.recv() {
                if let Ok(w) = wave(&text, &language, volume) {
                    let _ = unsafe { PlaySoundW(PCWSTR(w.as_ptr().cast()), None, SND_MEMORY | SND_NODEFAULT) };
                }
            }
        });
        to
    });
    let _ = to.send((text.into(), language.into(), volume.min(1.0)));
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
