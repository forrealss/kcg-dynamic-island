//! Membacakan teks dengan suara di komputer ini; tidak memakai internet.
#![allow(deprecated)] // NSSpeechSynthesizer masih bekerja, dan tidak perlu memuat AVFAudio seperti penggantinya.
use super::cfkit::turn;
pub use crate::shared::speech::*;
use objc2::{
    AnyThread, ClassType, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_app_kit::{NSSpeechSynthesizer, NSVoiceLocaleIdentifier};
use objc2_foundation::{NSDictionary, NSString};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// Bahasa dan nomor setiap suara yang terpasang. Membacanya agak lama, sedangkan `has` ditanyakan setiap Pengaturan digambar.
type Voices = Vec<(String, String)>;
static VOICES: Mutex<Option<(Instant, Voices)>> = Mutex::new(None);

fn voices<T>(pick: impl FnOnce(&Voices) -> T) -> T {
    let mut all = VOICES.lock().unwrap_or_else(|e| e.into_inner());
    // Pengguna bisa memasang suara baru dari Pengaturan Sistem.
    if all.as_ref().is_none_or(|a| a.0.elapsed() > Duration::from_secs(600)) {
        *all = Some((Instant::now(), autoreleasepool(|_| read())));
    }
    pick(&all.get_or_insert_with(|| (Instant::now(), vec![])).1)
}
fn read() -> Voices {
    let language = |v: &NSString| {
        // Suara yang baru saja dihapus tidak punya keterangan.
        let about: Option<Retained<NSDictionary<NSString, AnyObject>>> = unsafe { msg_send![NSSpeechSynthesizer::class(), attributesForVoice: v] };
        about?.objectForKey(unsafe { NSVoiceLocaleIdentifier })?.downcast::<NSString>().ok().map(|l| l.to_string())
    };
    NSSpeechSynthesizer::availableVoices().iter().filter_map(|v| Some((language(&v)?, v.to_string()))).collect()
}
/// Makin kecil makin enak didengar. Di bahasa Inggris ada belasan suara lelucon dan suara robot.
fn rank(id: &str) -> usize {
    let id = id.to_lowercase();
    ["premium", "enhanced", "siri", "compact", "samantha", "alex"].iter().position(|k| id.contains(k)).unwrap_or(if id.contains("eloquence") { 9 } else { 8 })
}
fn best(all: &Voices, language: &str) -> Option<String> {
    all.iter().filter(|v| v.0.to_lowercase().starts_with(language)).min_by_key(|v| rank(&v.1)).map(|v| v.1.clone())
}

/// Ada suara terpasang untuk bahasa ini, misalnya "id".
pub fn has(language: &str) -> bool {
    !cfg!(test) && voices(|all| best(all, language).is_some())
}

/// Membacakan sampai selesai, selama `still` masih benar.
pub fn speak(text: &str, language: &str, volume: f64, still: &dyn Fn() -> bool) {
    if cfg!(test) {
        return;
    }
    let voice = voices(|all| best(all, language));
    autoreleasepool(|_| {
        let Some(s) = NSSpeechSynthesizer::initWithVoice(NSSpeechSynthesizer::alloc(), voice.map(|v| NSString::from_str(&v)).as_deref()) else { return };
        s.setVolume(volume as f32);
        // Mesin suaranya butuh sesaat sebelum mengaku berbicara. Lebih dari seperempat detik tiap huruf berarti macet.
        let (start, least, most) = (Instant::now(), Duration::from_millis(700), Duration::from_secs(10) + Duration::from_millis(250) * text.chars().count() as u32);
        if !s.startSpeakingString(&NSString::from_str(text)) {
            return;
        }
        while start.elapsed() < least || s.isSpeaking() && start.elapsed() < most {
            if !still() {
                return s.stopSpeaking();
            }
            turn(Duration::from_millis(50));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suara_terbaik_untuk_bahasanya() {
        let all: Voices = [
            ("en_US", "com.apple.speech.synthesis.voice.Albert"),
            ("en_US", "com.apple.eloquence.en-US.Rocko"),
            ("id_ID", "com.apple.voice.compact.id-ID.Damayanti"),
            ("en_US", "com.apple.voice.compact.en-US.Samantha"),
            ("en_GB", "com.apple.voice.enhanced.en-GB.Kate"),
        ]
        .map(|(l, v)| (l.to_owned(), v.to_owned()))
        .into();
        assert!(best(&all, "en").unwrap().ends_with("Kate") && best(&all, "id").unwrap().ends_with("Damayanti") && best(&all, "ru").is_none());
        assert!(best(&all[..2].to_vec(), "en").unwrap().ends_with("Albert"), "suara robot paling akhir");
    }
}
