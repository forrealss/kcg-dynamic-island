//! Membacakan teks dengan suara bawaan Windows; tidak memakai internet.
pub use crate::shared::speech::*;
use windows::{
    Media::SpeechSynthesis::{SpeechSynthesizer, VoiceInformation},
    Storage::Streams::{DataReader, IRandomAccessStream},
    Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT},
    core::{HSTRING, Interface, PCWSTR, Result},
};

fn voice(language: &str) -> Option<VoiceInformation> {
    SpeechSynthesizer::AllVoices().ok()?.into_iter().find(|v| v.Language().is_ok_and(|l| l.to_string_lossy().to_lowercase().starts_with(language)))
}

/// Ada suara terpasang untuk bahasa ini, misalnya "id".
pub fn has(language: &str) -> bool {
    voice(language).is_some()
}

/// Membacakan sampai selesai, selama `still` masih benar saat rekamannya siap.
pub fn speak(text: &str, language: &str, volume: f64, still: &dyn Fn() -> bool) {
    if let Some(w) = wave(text, language, volume).ok().filter(|_| still()) {
        let _ = unsafe { PlaySoundW(PCWSTR(w.as_ptr().cast()), None, SND_MEMORY | SND_NODEFAULT) };
    }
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
