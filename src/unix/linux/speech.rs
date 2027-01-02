//! Membacakan teks dengan eSpeak NG, atau Speech Dispatcher bila itu yang terpasang. Tidak memakai internet.
use super::{sound, tools};
pub use crate::shared::speech::*;
use std::{io::Write, process::Stdio, thread::sleep, time::Duration};

fn engine() -> Option<&'static str> {
    tools::first(&["espeak-ng", "espeak", "spd-say"])
}
/// Ada suara terpasang untuk bahasa ini, misalnya "id". Keduanya mengenal semua bahasa KCG Notch.
pub fn has(_language: &str) -> bool {
    engine().is_some()
}
/// Membacakan sampai selesai, selama `still` masih benar. Teksnya lewat masukan programnya, jadi tidak terlihat di daftar proses.
pub fn speak(text: &str, language: &str, volume: f64, still: &dyn Fn() -> bool) {
    let volume = volume.clamp(0.0, 1.0);
    match engine() {
        Some("spd-say") => dispatch(text, language, volume, still).unwrap_or_default(),
        Some(name) => {
            let wave = tools::bytes(name, &["--stdin", "--stdout", "-v", language, "-a", &(volume * 100.0).round().to_string()], text.as_bytes(), 20);
            if let Some(w) = wave.filter(|_| still()) {
                sound::ring_while(&whole(w), still);
            }
        }
        None => {}
    }
}
fn dispatch(text: &str, language: &str, volume: f64, still: &dyn Fn() -> bool) -> Option<()> {
    let mut c = tools::command("spd-say")?;
    tools::tie(c.args(["-e", "-w", "-l", language, "-i", &(volume * 200.0 - 100.0).round().to_string()]).stdin(Stdio::piped()));
    let mut child = c.spawn().ok()?;
    child.stdin.take()?.write_all(text.replace('\n', " ").as_bytes()).ok()?;
    while matches!(child.try_wait(), Ok(None)) && still() {
        sleep(Duration::from_millis(50));
    }
    tools::stop(&mut child);
    Some(())
}
/// eSpeak menulis rekamannya sebelum tahu panjangnya, jadi panjang di kepalanya diisi sendiri.
fn whole(mut wave: Vec<u8>) -> Vec<u8> {
    let long = wave.len() as u32;
    if wave.len() > 44 && wave.starts_with(b"RIFF") && &wave[36..40] == b"data" {
        wave[4..8].copy_from_slice(&(long - 8).to_le_bytes());
        wave[40..44].copy_from_slice(&(long - 44).to_le_bytes());
    }
    wave
}

#[cfg(test)]
mod tests {
    #[test]
    fn panjang_rekaman_diperbaiki() {
        let mut wave = crate::shared::tone::wave(crate::settings::AlertSound::Soft, 50);
        let good = wave.clone();
        wave[4..8].fill(0xFF);
        wave[40..44].copy_from_slice(&0x7FFF_F000u32.to_le_bytes());
        assert!(super::whole(wave) == good);
        assert_eq!(super::whole(vec![1, 2, 3]), [1, 2, 3]);
    }
}
