//! Cahaya malam (Night Light) milik GNOME, Cinnamon, dan KDE Plasma. Desktop lain tidak punya sakelarnya.
use super::{
    bus::{self, Session},
    desktop::{self, Cinnamon, Gnome, Kde},
    tools,
};
use std::collections::HashMap;

const KEY: &str = "night-light-enabled";

fn schema() -> Option<&'static str> {
    match desktop::now() {
        Gnome => Some("org.gnome.settings-daemon.plugins.color"),
        Cinnamon => Some("org.cinnamon.settings-daemon.plugins.color"),
        _ => None,
    }
}
/// None bila desktopnya tidak punya.
pub fn on() -> Option<bool> {
    if desktop::now() == Kde {
        let now = tools::read(tools::first(&["kreadconfig6", "kreadconfig5"])?, &["--file", "kwinrc", "--group", "NightColor", "--key", "Active", "--default", "false"]);
        return now.map(|t| t.trim() == "true");
    }
    desktop::setting(schema()?, KEY).map(|t| t == "true")
}
/// Salah bila keadaannya tidak berganti.
pub fn set(to: bool) -> bool {
    let value = if to { "true" } else { "false" };
    if desktop::now() == Kde {
        let Some(tool) = tools::first(&["kwriteconfig6", "kwriteconfig5"]) else { return false };
        let done = tools::run(tool, &["--file", "kwinrc", "--group", "NightColor", "--key", "Active", "--type", "bool", value]);
        // KWin baru membaca ulang setelannya setelah dikabari bagian mana yang berganti.
        let changed = HashMap::from([("NightColor", vec![b"Active".to_vec()])]);
        return done && bus::shared(Session).is_some_and(|c| c.emit_signal(None::<&str>, "/kwinrc", "org.kde.kconfig.notify", "ConfigChanged", &(changed,)).is_ok());
    }
    schema().is_some_and(|s| desktop::set(s, KEY, value)) && on() == Some(to)
}
