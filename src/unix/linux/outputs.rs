//! Perangkat keluaran suara, lewat pactl yang melayani PulseAudio dan PipeWire.
use super::tools;
pub use crate::shared::outputs::*;

/// Satu keluaran suara beserta volumenya.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Sink {
    pub output: Output,
    pub level: Option<f32>,
    pub muted: bool,
}

/// Semua keluaran, dan nama yang menjadi bawaan; None bila servernya tidak menjawab.
pub(super) fn sinks() -> Option<(Vec<Sink>, String)> {
    let all = tools::read("pactl", &["list", "sinks"])?;
    let now = tools::read("pactl", &["info"])?.lines().find_map(|l| l.strip_prefix("Default Sink:").map(|n| n.trim().to_owned())).unwrap_or_default();
    Some((parse(&all), now))
}
fn parse(text: &str) -> Vec<Sink> {
    let mut found = vec![];
    for block in format!("\n{text}").split("\nSink #").skip(1) {
        let value = |name: &str| {
            let of = |l: &str| Some(l.trim_start().strip_prefix(name)?.trim_start().strip_prefix([':', '='])?.trim().to_owned());
            block.lines().find_map(of).unwrap_or_default()
        };
        let (id, port, shape) = (value("Name"), value("Active Port").to_lowercase(), value("device.form_factor"));
        // Keluaran tiruan saat tidak ada perangkat sama sekali.
        if id.is_empty() || id == "auto_null" {
            continue;
        }
        let shape = shape.trim_matches('"');
        let headset = port.contains("headphone") || port.contains("headset") || matches!(shape, "headset" | "headphone" | "hands-free") || id.starts_with("bluez_output") && shape.is_empty();
        let name = Some(value("Description")).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
        found.push(Sink { output: Output { id, name, headset }, level: percent(&value("Volume")), muted: value("Mute") == "yes" });
    }
    found
}
/// Persen pertama dalam "front-left: 42598 /  65% / -11,23 dB".
fn percent(text: &str) -> Option<f32> {
    let before = text.split('%').next().filter(|b| b.len() < text.len())?;
    before.split_whitespace().next_back()?.parse::<f32>().ok().map(|p| (p / 100.0).clamp(0.0, 1.0))
}

/// Perangkat keluaran yang sedang bisa dipakai, dan yang menjadi bawaan.
pub fn outputs() -> (Vec<Output>, String) {
    sinks().map(|(all, now)| (all.into_iter().map(|s| s.output).collect(), now)).unwrap_or_default()
}
/// Menjadikan perangkat ini keluaran bawaan. Yang sedang berbunyi ikut dipindahkan, sama seperti di Windows.
pub fn choose(id: &str) -> bool {
    if !tools::run("pactl", &["set-default-sink", id]) {
        return false;
    }
    for line in tools::read("pactl", &["list", "short", "sink-inputs"]).unwrap_or_default().lines() {
        tools::run("pactl", &["move-sink-input", line.split('\t').next().unwrap_or_default(), id]);
    }
    true
}
/// BlueZ bisa diminta menyambungkan perangkat apa pun, jadi jalurnya selalu dianggap ada.
pub fn count(_address: &str) -> usize {
    1
}
/// Di Linux sambungannya selalu lewat BlueZ, di `bluetooth`.
pub fn connect(_address: &str, _on: bool) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keluaran_dan_volumenya() {
        let text = "Sink #52\n\tState: RUNNING\n\tName: alsa_output.pci.analog-stereo\n\tDescription: Built-in Audio\n\tMute: no\n\tVolume: front-left: 42598 /  65% / -11.23 dB,   front-right: 42598 /  65% / -11.23 dB\n\t        balance 0.00\n\tBase Volume: 65536 / 100% / 0.00 dB\n\tProperties:\n\t\tdevice.form_factor = \"internal\"\n\tPorts:\n\t\tanalog-output-headphones: Headphones (type: Headphones, available)\n\tActive Port: analog-output-headphones\n\nSink #60\n\tName: bluez_output.AA_BB.1\n\tDescription: Speaker dapur\n\tMute: yes\n\tVolume: mono: 90000 / 137% / 8.00 dB\n\tProperties:\n\t\tdevice.form_factor = \"speaker\"\n\nSink #61\n\tName: auto_null\n";
        let all = parse(text);
        assert_eq!(all.len(), 2, "keluaran tiruan tidak ikut");
        assert_eq!((all[0].output.name.as_str(), all[0].output.headset, all[0].level, all[0].muted), ("Built-in Audio", true, Some(0.65), false));
        assert_eq!((all[1].output.id.as_str(), all[1].output.headset, all[1].level, all[1].muted), ("bluez_output.AA_BB.1", false, Some(1.0), true));
        assert_eq!(percent("tidak ada"), None);
    }
}
