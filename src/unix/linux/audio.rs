//! Volume keluaran bawaan: pactl untuk PulseAudio dan PipeWire, atau wpctl bila pactl tidak terpasang.
use super::{outputs, tools};
use crate::news::{Link, News};
pub use crate::shared::audio::*;
use std::{
    io::BufRead,
    sync::mpsc::{Sender, channel},
    thread::sleep,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pactl,
    Wpctl,
}
/// Volume, sedang senyap, dan keluarannya headset bila diketahui.
type State = (f32, bool, Option<bool>);

const MIXER: &str = "@DEFAULT_SINK@";
const OTHER: &str = "@DEFAULT_AUDIO_SINK@";

pub fn start(link: Link) -> Sender<Ask> {
    let (to, from) = channel();
    let me = to.clone();
    std::thread::spawn(move || {
        let Some(tool) = tools::first(&["pactl", "wpctl"]).map(|t| if t == "pactl" { Tool::Pactl } else { Tool::Wpctl }) else {
            return link.send(News::Volume { level: None, muted: false, by_user: false });
        };
        std::thread::spawn(move || watch(tool, me));
        let (mut last, mut worn) = (None::<(f32, bool)>, None);
        let mut tell = |force: bool| {
            let state = tool.read();
            // Mencolokkan headphone hanya mengganti colokan di kartu suara yang sama, jadi bentuknya diperiksa di setiap bacaan.
            if let (Some(a), Some(b)) = (worn, state.and_then(|s| s.2))
                && a != b
            {
                link.send(News::Headset(b));
            }
            worn = state.and_then(|s| s.2).or(worn);
            let now = state.map(|s| (s.0, s.1));
            // Tombol volume tetap menampilkan indikatornya walau nilainya sudah mentok.
            if now != last || force {
                link.send(News::Volume { level: now.map(|s| s.0), muted: now.is_some_and(|s| s.1), by_user: last.is_some() && now.is_some() });
                last = now;
            }
        };
        tell(false);
        while let Ok(mut ask) = from.recv() {
            // Menggeser volume memicu puluhan kabar; cukup dibaca sekali setelah reda.
            if matches!(ask, Ask::Changed) {
                sleep(Duration::from_millis(40));
            }
            // Selagi penggeser digerakkan, hanya nilai terakhir yang perlu dikirim.
            while matches!(ask, Ask::Level(_) | Ask::Changed) {
                match from.try_recv() {
                    Ok(next) => ask = if matches!(next, Ask::Changed) { ask } else { next },
                    Err(_) => break,
                }
            }
            match ask {
                // Hasilnya dikabarkan sendiri oleh servernya.
                Ask::Level(x) => tool.level(x),
                Ask::Mute(on) => tool.mute(if on { "1" } else { "0" }),
                Ask::Step(up) => {
                    let Some((level, muted, _)) = tool.read() else { continue };
                    if up && muted {
                        tool.mute("0");
                    }
                    tool.level(level + if up { 0.02 } else { -0.02 });
                    tell(true);
                }
                Ask::Toggle => {
                    tool.mute("toggle");
                    tell(true);
                }
                Ask::Device | Ask::Changed => tell(false),
            }
        }
    });
    to
}

impl Tool {
    fn level(self, x: f32) {
        let x = x.clamp(0.0, 1.0);
        match self {
            Tool::Pactl => tools::run("pactl", &["set-sink-volume", MIXER, &format!("{}%", (x * 100.0).round())]),
            Tool::Wpctl => tools::run("wpctl", &["set-volume", OTHER, &format!("{x:.2}")]),
        };
    }
    fn mute(self, how: &str) {
        match self {
            Tool::Pactl => tools::run("pactl", &["set-sink-mute", MIXER, how]),
            Tool::Wpctl => tools::run("wpctl", &["set-mute", OTHER, how]),
        };
    }
    fn read(self) -> Option<State> {
        match self {
            Tool::Pactl => {
                let (all, now) = outputs::sinks()?;
                let s = all.into_iter().find(|s| s.output.id == now)?;
                Some((s.level?, s.muted, Some(s.output.headset)))
            }
            Tool::Wpctl => level(&tools::read("wpctl", &["get-volume", OTHER])?),
        }
    }
}
/// "Volume: 0.40 [MUTED]"
fn level(text: &str) -> Option<State> {
    let n: f32 = text.trim().strip_prefix("Volume:")?.split_whitespace().next()?.parse().ok()?;
    Some((n.clamp(0.0, 1.0), text.contains("[MUTED]"), None))
}

/// Meneruskan kabar dari server suaranya. Servernya bisa dimulai ulang kapan saja, jadi disambungkan lagi.
fn watch(tool: Tool, to: Sender<Ask>) {
    let mut pause = 2;
    loop {
        let start = Instant::now();
        let (name, args): (&str, &[&str]) = if tool == Tool::Pactl { ("pactl", &["subscribe"]) } else { ("pw-mon", &[]) };
        if let Some((mut child, out)) = tools::follow(name, args) {
            let mut ear = Ear::default();
            let mut alive = to.send(Ask::Changed).is_ok();
            for line in out.lines().map_while(Result::ok) {
                alive = !ear.hears(tool, &line) || to.send(Ask::Changed).is_ok();
                if !alive {
                    break;
                }
            }
            tools::stop(&mut child);
            if !alive {
                return;
            }
        }
        pause = if start.elapsed() > Duration::from_secs(60) { 2 } else { (pause * 2).min(120) };
        sleep(Duration::from_secs(pause));
    }
}
/// Menyaring kabar yang menyangkut keluaran suara. Setiap pertanyaan KCG Notch sendiri juga memicu kabar, jadi yang itu dilewati.
#[derive(Default)]
struct Ear {
    changed: bool,
}
impl Ear {
    fn hears(&mut self, tool: Tool, line: &str) -> bool {
        if tool == Tool::Pactl {
            return [" on sink #", " on server", " on card #"].iter().any(|s| line.contains(s));
        }
        let line = line.trim();
        if let Some(kind) = line.strip_prefix("type:") {
            return std::mem::take(&mut self.changed) && (kind.contains(":Node") || kind.contains(":Device"));
        }
        if line.ends_with(':') && !line.contains(' ') {
            self.changed = line == "changed:";
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kabar_yang_menyangkut_volume() {
        let mut ear = Ear::default();
        let mut pactl = |l: &str| ear.hears(Tool::Pactl, l);
        assert!(pactl("Event 'change' on sink #52") && pactl("Event 'change' on server #4294967295"));
        assert!(!pactl("Event 'new' on client #99") && !pactl("Event 'new' on sink-input #12"));
        let mut ear = Ear::default();
        let text = "added:\n\tid: 9\n\ttype: PipeWire:Interface:Client (version 3)\nchanged:\n\tid: 52\n\ttype: PipeWire:Interface:Node (version 3)\nchanged:\n\ttype: PipeWire:Interface:Client (version 3)";
        assert_eq!(text.lines().filter(|l| ear.hears(Tool::Wpctl, l)).count(), 1);
    }

    #[test]
    fn volume_dari_wpctl() {
        assert_eq!(level("Volume: 0.40\n"), Some((0.4, false, None)));
        assert_eq!(level("Volume: 1.20 [MUTED]"), Some((1.0, true, None)));
        assert_eq!(level("galat"), None);
    }
}
