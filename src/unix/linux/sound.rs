//! Memutar suara lewat pemutar yang sudah ada di desktopnya.
use super::tools;
use std::{
    cell::RefCell,
    fs,
    path::Path,
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};

/// Dua detik terakhir dikecilkan supaya tidak terpotong tiba-tiba.
const FADE: f64 = 2.0;

pub struct Sound {
    child: RefCell<Child>,
    start: Instant,
    most: Option<f64>,
}
impl Sound {
    /// `most` batas lamanya dalam detik.
    pub fn play(path: &str, volume: f64, most: Option<f64>) -> Option<Sound> {
        let mut c = player(path, volume.clamp(0.0, 1.0), most)?;
        tools::tie(&mut c);
        Some(Sound { child: RefCell::new(c.spawn().ok()?), start: Instant::now(), most })
    }
    /// Sudah selesai.
    pub fn over(&self) -> bool {
        self.most.is_some_and(|m| self.start.elapsed().as_secs_f64() >= m) || !matches!(self.child.borrow_mut().try_wait(), Ok(None))
    }
}
impl Drop for Sound {
    fn drop(&mut self) {
        tools::stop(self.child.get_mut());
    }
}

/// Pemutar yang bisa membuka berkas ini.
fn player(path: &str, volume: f64, most: Option<f64>) -> Option<Command> {
    let kind = Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // Pemutar bawaan servernya paling ringan, tetapi hanya mengenal format sederhana dan tidak bisa mengecilkan akhirannya.
    let (rich, simple) = (["mpv", "ffplay"], ["paplay", "pw-play"]);
    let names: Vec<&str> = match kind.as_str() {
        "wav" => if most.is_none() { [&simple[..], &["aplay"], &rich].concat() } else { [&rich[..], &simple, &["aplay"]].concat() },
        "flac" | "ogg" | "oga" | "opus" | "mp3" => [&rich[..], &["gst-play-1.0"], &simple].concat(),
        _ => [&rich[..], &["gst-play-1.0"]].concat(),
    };
    let name = tools::first(&names)?;
    let mut c = tools::command(name)?;
    c.args(arguments(name, path, volume, most));
    Some(c)
}
fn arguments(name: &str, path: &str, volume: f64, most: Option<f64>) -> Vec<String> {
    let percent = (volume * 100.0).round();
    let fade = most.map(|m| format!("afade=t=out:st={}:d={FADE}", (m - FADE).max(0.0)));
    let mut all: Vec<String> = match name {
        // Tanpa setelan pengguna, supaya tidak ikut tampil sebagai lagu di kontrol media.
        "mpv" => vec!["--no-config".into(), "--no-video".into(), "--really-quiet".into(), "--no-terminal".into(), format!("--volume={percent}")],
        "ffplay" => ["-nodisp", "-autoexit", "-loglevel", "quiet", "-volume", &percent.to_string()].map(str::to_owned).into(),
        "paplay" => vec![format!("--volume={}", (volume * 65536.0).round()), "--client-name=KCG Notch".into()],
        "pw-play" => vec![format!("--volume={volume:.2}")],
        "gst-play-1.0" => vec!["-q".into(), format!("--volume={volume:.2}")],
        _ => vec!["-q".into()],
    };
    if let Some(f) = fade {
        match name {
            "mpv" => all.push(format!("--af=lavfi=[{f}]")),
            "ffplay" => all.extend(["-af".into(), f]),
            _ => {}
        }
    }
    all.extend((name == "mpv").then(|| "--".to_owned()));
    all.push(path.into());
    all
}

/// Membunyikan WAV sampai selesai.
pub fn ring(wave: &[u8]) {
    ring_while(wave, &|| true);
}
/// Membunyikan WAV selama `still` masih benar.
pub(super) fn ring_while(wave: &[u8], still: &dyn Fn() -> bool) {
    if cfg!(test) || wave.is_empty() {
        return;
    }
    let Some(file) = tools::draft("nada.wav", wave) else { return };
    if let Some(s) = Sound::play(&file.to_string_lossy(), 1.0, None) {
        while !s.over() && still() {
            sleep(Duration::from_millis(50));
        }
    }
    let _ = fs::remove_file(file);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argumen_tiap_pemutar() {
        assert_eq!(arguments("paplay", "/a.wav", 0.5, None), ["--volume=32768", "--client-name=KCG Notch", "/a.wav"]);
        let mpv = arguments("mpv", "/a.mp3", 0.8, Some(30.0));
        assert!(mpv.contains(&"--volume=80".into()) && mpv.contains(&"--af=lavfi=[afade=t=out:st=28:d=2]".into()) && mpv[mpv.len() - 2..] == ["--", "/a.mp3"]);
        assert_eq!(arguments("aplay", "/a.wav", 1.0, None), ["-q", "/a.wav"]);
    }
}
