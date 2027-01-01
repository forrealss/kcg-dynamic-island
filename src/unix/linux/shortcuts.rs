//! Berkas .desktop, dan aplikasi yang disematkan di desktopnya.
use super::{
    desktop::{self, Cinnamon, Gnome, Kde, Xfce},
    entries::{self, Entry},
    tools,
};
pub use crate::shared::shortcuts::*;
use std::{fs, path::Path};

pub fn read(path: &str) -> Shortcut {
    match entries::read(Path::new(path)) {
        Some(e) => of(e),
        None => Shortcut { path: path.into(), ..Default::default() },
    }
}
fn of(e: Entry) -> Shortcut {
    Shortcut { path: e.file.to_string_lossy().into_owned(), id: entries::public(&e.id), target: e.program(), name: e.name, arguments: String::new() }
}

/// Aplikasi favorit di desktopnya, dengan urutan yang sama.
pub fn pinned() -> Vec<Shortcut> {
    if cfg!(test) {
        return vec![];
    }
    let config = entries::base("XDG_CONFIG_HOME", ".config");
    let ids = match desktop::now() {
        Gnome => desktop::setting("org.gnome.shell", "favorite-apps").map(|t| desktop::items(&t)).unwrap_or_default(),
        Cinnamon => desktop::setting("org.cinnamon", "favorite-apps").map(|t| desktop::items(&t)).unwrap_or_default(),
        Kde => launchers(&fs::read_to_string(config.join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap_or_default()),
        Xfce => panel(&config.join("xfce4/panel")),
        _ => vec![],
    };
    let mut all: Vec<Entry> = vec![];
    for e in ids.iter().filter_map(|i| chosen(i)) {
        if all.iter().all(|a| a.id != e.id) {
            all.push(e);
        }
    }
    all.into_iter().map(of).collect()
}
fn chosen(id: &str) -> Option<Entry> {
    match id.strip_prefix("preferred://") {
        Some("filemanager") => entries::file_manager(),
        Some("browser") => entries::get(tools::read("xdg-settings", &["get", "default-web-browser"])?.trim()),
        Some(_) => None,
        None => entries::get(id).or_else(|| entries::read(Path::new(id))),
    }
}
/// Peluncur di pengelola tugas Plasma: "launchers=applications:firefox.desktop,preferred://filemanager".
fn launchers(text: &str) -> Vec<String> {
    let all = text.lines().filter_map(|l| l.strip_prefix("launchers=")).flat_map(|l| l.split(','));
    all.filter_map(|l| l.strip_prefix("applications:").or_else(|| l.strip_prefix("file://")).or(l.starts_with("preferred://").then_some(l))).map(str::to_owned).collect()
}
/// Peluncur di panel Xfce, satu folder untuk tiap tombolnya.
fn panel(folder: &Path) -> Vec<String> {
    let inside = |p: &Path| fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut all = inside(folder);
    all.sort_by_key(|p| p.to_string_lossy().rsplit('-').next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(u32::MAX));
    all.iter().filter(|p| p.is_dir()).flat_map(|p| inside(p)).filter(|p| p.extension().is_some_and(|e| e == "desktop")).map(|p| p.to_string_lossy().into_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peluncur_plasma() {
        let text = "[Containments][2]\nplugin=x\nlaunchers=applications:org.kde.dolphin.desktop,preferred://browser,https://contoh.id,file:///home/a/b.desktop\n";
        assert_eq!(launchers(text), ["org.kde.dolphin.desktop", "preferred://browser", "/home/a/b.desktop"]);
    }
}
