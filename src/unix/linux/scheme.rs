//! Tema terang atau gelap dan warna aksen desktopnya, beserta kabar saat salah satunya atau wallpapernya berganti.
use super::{
    bus::{self, Session},
    desktop::{self, Cinnamon, Gnome, Kde, Mate, Xfce},
    entries, tools, wallpaper,
};
use crate::{
    theme::{Color, rgb},
    win::window::{Input, post},
};
use std::{
    fs,
    path::Path,
    sync::{Mutex, mpsc::channel},
    thread::{sleep, spawn},
    time::Duration,
};
use zbus::{
    message::Message,
    zvariant::{OwnedValue, Value},
};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const LOOK: &str = "org.freedesktop.appearance";

#[derive(Clone, Copy, PartialEq, Debug)]
struct Scheme {
    light: bool,
    accent: Option<u32>,
}
static NOW: Mutex<Option<Scheme>> = Mutex::new(None);

fn now() -> Scheme {
    if cfg!(test) {
        return Scheme { light: false, accent: None };
    }
    let mut kept = NOW.lock().unwrap_or_else(|e| e.into_inner());
    *kept.get_or_insert_with(|| {
        watch();
        read()
    })
}
/// Desktopnya memakai tema terang.
pub fn light() -> bool {
    now().light
}
/// Warna aksen desktopnya, dengan kontras yang cukup untuk tombol.
pub fn accent(light: bool) -> Color {
    rgb(now().accent.map_or(if light { 0x1C_71D8 } else { 0x78_AEED }, |c| contrast(c, light)))
}
/// Digelapkan di latar terang, dan dimudakan di latar gelap.
fn contrast(c: u32, light: bool) -> u32 {
    [16, 8, 0].iter().fold(0, |all, at| {
        let v = c >> at & 0xFF;
        all | (if light { v * 85 / 100 } else { v + (255 - v) * 35 / 100 }) << at
    })
}

fn read() -> Scheme {
    // Portal yang belum berjalan bisa butuh beberapa detik untuk dimulai; jawabannya menyusul lewat pemantaunya.
    let portal = bus::has(Session, PORTAL);
    let ask = |key: &str| if portal { setting(key) } else { None };
    let light = match ask("color-scheme").and_then(|v| bus::number(&v)) {
        Some(1.0) => false,
        Some(2.0) => true,
        _ => by_desktop(),
    };
    let accent = ask("accent-color").and_then(|v| chosen(&v)).or_else(|| (desktop::now() == Kde).then(|| of_kde(&globals()).1).flatten());
    Scheme { light, accent }
}
fn setting(key: &str) -> Option<OwnedValue> {
    bus::ask(Session, PORTAL, "/org/freedesktop/portal/desktop", SETTINGS, "Read", &(LOOK, key))
}
/// Tiga pecahan merah, hijau, dan biru; di luar 0 sampai 1 berarti tidak dipilih.
fn chosen(v: &Value) -> Option<u32> {
    let mut v = v;
    while let Value::Value(inner) = v {
        v = inner;
    }
    let Value::Structure(s) = v else { return None };
    let all: Vec<f64> = s.fields().iter().filter_map(bus::number).filter(|n| (0.0..=1.0).contains(n)).collect();
    (all.len() == 3).then(|| all.iter().fold(0, |c, n| c << 8 | (n * 255.0).round() as u32))
}
/// Menurut setelan desktopnya sendiri, untuk yang portalnya tidak menjawab.
fn by_desktop() -> bool {
    let named = |theme: Option<String>| !theme.unwrap_or_default().to_lowercase().contains("dark");
    match desktop::now() {
        Kde => of_kde(&globals()).0.unwrap_or(true),
        Xfce => named(tools::read("xfconf-query", &["-c", "xsettings", "-p", "/Net/ThemeName"])),
        Cinnamon => named(desktop::setting("org.cinnamon.desktop.interface", "gtk-theme")),
        Mate => named(desktop::setting("org.mate.interface", "gtk-theme")),
        _ => desktop::setting("org.gnome.desktop.interface", "color-scheme").as_deref() != Some("prefer-dark") && named(desktop::setting("org.gnome.desktop.interface", "gtk-theme")),
    }
}
fn globals() -> String {
    fs::read_to_string(entries::base("XDG_CONFIG_HOME", ".config").join("kdeglobals")).unwrap_or_default()
}
/// Terang tidaknya jendela KDE, dan warna aksennya.
fn of_kde(text: &str) -> (Option<bool>, Option<u32>) {
    let value = |section: &str, key: &str| text.lines().skip_while(|l| l.trim() != section).skip(1).take_while(|l| !l.starts_with('[')).find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map(str::to_owned);
    let color = |t: String| {
        let all: Vec<u32> = t.split(',').filter_map(|n| n.trim().parse().ok()).filter(|n| *n < 256).collect();
        (all.len() >= 3).then(|| all[0] << 16 | all[1] << 8 | all[2])
    };
    let back = value("[Colors:Window]", "BackgroundNormal").and_then(color);
    let accent = value("[General]", "AccentColor").and_then(color).or_else(|| value("[Colors:Selection]", "BackgroundNormal").and_then(color));
    let light = back.map(|c| (c >> 16 & 0xFF) * 299 + (c >> 8 & 0xFF) * 587 + (c & 0xFF) * 114 > 127_000);
    (light.or_else(|| value("[General]", "ColorScheme").map(|n| !n.to_lowercase().contains("dark"))), accent)
}

/// Mendengar semua desktop sekaligus; yang tidak dipakai tidak pernah mengirim apa-apa.
fn watch() {
    let (to, from) = channel();
    let rules = [
        "type='signal',interface='org.freedesktop.portal.Settings',member='SettingChanged',arg0='org.freedesktop.appearance'",
        "type='signal',interface='ca.desrt.dconf.Writer',member='Notify'",
        "type='signal',interface='org.kde.PlasmaShell',member='wallpaperChanged'",
        "type='signal',interface='org.kde.KGlobalSettings',member='notifyChange'",
        "type='signal',interface='org.xfce.Xfconf',member='PropertyChanged'",
    ];
    spawn(move || {
        bus::listen(Session, &rules, move |m| {
            if matters(m) {
                let _ = to.send(());
            }
        });
        // Portalnya mungkin baru berjalan karena pertanyaan ini.
        setting("color-scheme");
        let mut told = false;
        loop {
            let new = read();
            let old = NOW.lock().ok().and_then(|mut n| n.replace(new));
            if told || old.is_some_and(|o| o != new) {
                post(Input::Look);
            }
            told = from.recv().is_ok();
            if !told {
                return;
            }
            // Berganti tema mengubah beberapa setelan sekaligus.
            sleep(Duration::from_millis(250));
            from.try_iter().for_each(drop);
            wallpaper::refresh();
        }
    });
}
/// Setelan yang berubah ada hubungannya dengan tampilan atau wallpaper.
fn matters(m: &Message) -> bool {
    match m.header().member().map(|n| n.as_str().to_owned()).as_deref() {
        Some("Notify") => bus::take::<(String, Vec<String>, String)>(m).is_some_and(|(path, ..)| ["/desktop/background", "/desktop/interface", "/org/mate/background", "/org/mate/desktop/background", "/org/mate/interface", "/org/mate/desktop/interface", "/org/x/apps/portal"].iter().any(|p| path.contains(p))),
        Some("PropertyChanged") => bus::take::<(String, String, OwnedValue)>(m).is_some_and(|(channel, name, _)| name == "/Net/ThemeName" || channel == "xfce4-desktop"),
        _ => true,
    }
}

/// Mengganti tema desktopnya.
pub fn set_light(on: bool) {
    if cfg!(test) {
        return;
    }
    // Tampilannya langsung mengikuti, sedangkan programnya butuh sebentar.
    now();
    if let Ok(mut n) = NOW.lock()
        && let Some(s) = n.as_mut()
    {
        s.light = on;
    }
    spawn(move || {
        let scheme = if on { "prefer-light" } else { "prefer-dark" };
        let swap = |schema: &str| {
            if let Some(new) = desktop::setting(schema, "gtk-theme").and_then(|t| paired(&t, on, &installed)) {
                desktop::set(schema, "gtk-theme", &new);
            }
        };
        match desktop::now() {
            Kde => {
                tools::run("plasma-apply-colorscheme", &[if on { "BreezeLight" } else { "BreezeDark" }]);
            }
            Xfce => {
                if let Some(new) = tools::read("xfconf-query", &["-c", "xsettings", "-p", "/Net/ThemeName"]).and_then(|t| paired(t.trim(), on, &installed)) {
                    tools::run("xfconf-query", &["-c", "xsettings", "-p", "/Net/ThemeName", "-s", &new]);
                }
            }
            Cinnamon => {
                desktop::set("org.x.apps.portal", "color-scheme", scheme);
                swap("org.cinnamon.desktop.interface");
            }
            Mate => swap("org.mate.interface"),
            Gnome | desktop::Other => {
                desktop::set("org.gnome.desktop.interface", "color-scheme", if on { "default" } else { scheme });
                swap("org.gnome.desktop.interface");
            }
        }
    });
}
fn installed(theme: &str) -> bool {
    let home = entries::home();
    [home.join(".themes"), home.join(".local/share/themes"), "/usr/share/themes".into()].iter().any(|d| Path::new(d).join(theme).is_dir())
}
/// Pasangan terang atau gelap dari tema ini, misalnya "Yaru-blue" dan "Yaru-blue-dark"; None bila tidak perlu atau tidak ada.
fn paired(theme: &str, light: bool, exists: &dyn Fn(&str) -> bool) -> Option<String> {
    let dark = theme.to_lowercase().contains("dark");
    let names: Vec<String> = if light == dark {
        if light { ["-dark", "-Dark"].iter().filter(|d| theme.contains(**d)).map(|d| theme.replacen(*d, "", 1)).collect() } else { vec![format!("{theme}-dark"), format!("{theme}-Dark")] }
    } else {
        vec![]
    };
    names.into_iter().find(|n| exists(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warna_dari_kdeglobals_dan_portal() {
        let text = "[Colors:Selection]\nBackgroundNormal=61,174,233\n[Colors:Window]\nBackgroundAlternate=1,1,1\nBackgroundNormal=239,240,241\n[General]\nColorScheme=BreezeLight\n";
        assert_eq!(of_kde(text), (Some(true), Some(0x3D_AEE9)));
        assert_eq!(of_kde("[General]\nAccentColor=1,2,3\nColorScheme=BreezeDark\n"), (Some(false), Some(0x01_0203)));
        assert_eq!(of_kde(""), (None, None));
        assert_eq!([chosen(&Value::from((1.0, 0.0, 0.5))), chosen(&Value::from((-1.0, -1.0, -1.0))), chosen(&Value::from(3))], [Some(0xFF_0080), None, None]);
        assert_eq!([contrast(0xFF_0064, true), contrast(0x00_FF00, false)], [0xD8_0055, 0x59_FF59]);
    }

    #[test]
    fn pasangan_tema() {
        let all = |n: &str| ["Yaru-blue", "Yaru-blue-dark", "Mint-Y-Dark-Aqua", "Mint-Y-Aqua"].contains(&n);
        assert_eq!([paired("Yaru-blue", false, &all), paired("Yaru-blue-dark", true, &all), paired("Mint-Y-Dark-Aqua", true, &all)], [Some("Yaru-blue-dark".into()), Some("Yaru-blue".into()), Some("Mint-Y-Aqua".into())]);
        assert_eq!([paired("Yaru-blue", true, &all), paired("Lain", false, &all)], [None, None]);
    }
}
