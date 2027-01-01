//! Pilihan layar kedua lewat xrandr: 1 layar ini saja, 2 gandakan, 4 perluas, 8 layar kedua saja. Di Wayland susunannya hanya bisa
//! diubah desktopnya sendiri.
use super::{tools, x11::on_wayland};

struct Output {
    name: String,
    /// Lebar x tinggi yang dipakai sekarang, atau ukuran aslinya bila sedang mati.
    size: String,
    /// Letaknya, misalnya "+1920+0"; kosong bila sedang mati.
    place: String,
    primary: bool,
}
/// Layar yang tersambung, yang bawaan komputernya lebih dulu.
fn read_all() -> Vec<Output> {
    if on_wayland() { vec![] } else { tools::read("xrandr", &["--query"]).map(|t| parse(&t)).unwrap_or_default() }
}
fn parse(text: &str) -> Vec<Output> {
    let (mut all, mut here): (Vec<Output>, bool) = (vec![], false);
    for line in text.lines() {
        if line.starts_with(char::is_whitespace) {
            // Ukuran aslinya ditandai plus di sebelah frekuensinya.
            if let Some(o) = all.last_mut().filter(|o| here && o.size.is_empty() && line.contains('+')) {
                o.size = line.split_whitespace().next().unwrap_or_default().to_owned();
            }
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        here = words.get(1) == Some(&"connected");
        if here {
            let at = words.iter().skip(2).find_map(|w| w.find('+').filter(|_| w.starts_with(|c: char| c.is_ascii_digit())).map(|i| w.split_at(i))).unwrap_or_default();
            all.push(Output { name: words[0].into(), size: at.0.into(), place: at.1.into(), primary: words.get(2) == Some(&"primary") });
        }
    }
    all.sort_by_key(|o| (!["eDP", "LVDS", "DSI"].iter().any(|n| o.name.starts_with(n)), !o.primary));
    all
}
fn arguments(all: &[Output], mode: u32) -> Vec<String> {
    let (first, rest) = (&all[0], &all[1..]);
    let mut made: Vec<&str> = vec!["--output", &first.name];
    made.extend(if mode == 8 { &["--off"][..] } else { &["--auto", "--primary", "--scale", "1x1"] });
    for (i, o) in rest.iter().enumerate() {
        made.extend(["--output", &o.name]);
        match mode {
            1 => made.push("--off"),
            // Layar yang ukurannya berbeda tetap memperlihatkan seluruh gambarnya.
            2 => made.extend(["--auto", "--same-as", &first.name, "--scale-from", &first.size]),
            4 => made.extend(["--auto", "--scale", "1x1", "--right-of", if i == 0 { &first.name } else { &rest[i - 1].name }]),
            _ => made.extend(["--auto", "--scale", "1x1"]),
        }
    }
    made.into_iter().map(str::to_owned).collect()
}

/// Salah bila tidak ada layar kedua untuk pilihan itu.
pub fn set(mode: u32) -> bool {
    let all = read_all();
    if all.is_empty() || all.len() < 2 && mode != 1 {
        return false;
    }
    let made = arguments(&all, mode);
    tools::run("xrandr", &made.iter().map(String::as_str).collect::<Vec<_>>())
}
/// Pilihan yang sedang berlaku.
pub fn read() -> Option<u32> {
    now(&read_all())
}
fn now(all: &[Output]) -> Option<u32> {
    let on: Vec<&Output> = all.iter().filter(|o| !o.place.is_empty()).collect();
    match on[..] {
        [] => None,
        [one] => Some(if one.name == all[0].name { 1 } else { 8 }),
        [first, ..] => Some(if on.iter().all(|o| o.place == first.place) { 2 } else { 4 }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn susunan_layar_dari_xrandr() {
        let text = "Screen 0: minimum 320 x 200, current 3840 x 1080, maximum 16384 x 16384\nHDMI-1 connected primary 1920x1080+1920+0 (normal left inverted right x axis y axis) 530mm x 300mm\n   1920x1080     60.00*+  50.00\n   1280x720      60.00\nDP-1 disconnected (normal left inverted right x axis y axis)\neDP-1 connected 1920x1080+0+0 (normal left inverted right x axis y axis) 340mm x 190mm\n   1920x1080     60.02*+\n";
        let all = parse(text);
        assert_eq!(all.iter().map(|o| (o.name.as_str(), o.size.as_str(), o.place.as_str(), o.primary)).collect::<Vec<_>>(), [("eDP-1", "1920x1080", "+0+0", false), ("HDMI-1", "1920x1080", "+1920+0", true)]);
        assert_eq!(now(&all), Some(4));
        assert_eq!(arguments(&all, 2).join(" "), "--output eDP-1 --auto --primary --scale 1x1 --output HDMI-1 --auto --same-as eDP-1 --scale-from 1920x1080");
        assert_eq!(arguments(&all, 8).join(" "), "--output eDP-1 --off --output HDMI-1 --auto --scale 1x1");
        let off = text.replace("primary 1920x1080+1920+0 ", "");
        assert_eq!((now(&parse(&off)), parse(&off)[1].size.as_str()), (Some(1), "1920x1080"), "yang mati memakai ukuran aslinya");
        assert_eq!((now(&parse(&text.replace("+1920+0", "+0+0"))), now(&[])), (Some(2), None));
    }
}
