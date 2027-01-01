//! Ikon HanzDeck di panel desktopnya, menurut standar StatusNotifierItem. Di GNOME perlu ekstensi AppIndicator.
use super::{
    bus::{self, Session},
    desktop, scheme,
};
use crate::{
    lang::t,
    win::window::{Input, TRAY_LEFT, TRAY_RIGHT, post},
};
use std::{
    collections::HashMap,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread::spawn,
};
use zbus::{
    blocking::Connection,
    names::BusName,
    zvariant::{ObjectPath, OwnedValue, Value},
};

const FACE: &str = "org.kde.StatusNotifierItem";
const PATH: &str = "/StatusNotifierItem";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const MENU: &str = "/Menu";

/// Dipasang dari thread sendiri, supaya bus yang lambat tidak menahan notch-nya muncul.
pub struct Icon {
    bus: Arc<OnceLock<Connection>>,
    light: Arc<AtomicBool>,
}
impl Icon {
    pub fn new() -> Icon {
        let icon = Icon { bus: Arc::default(), light: Arc::new(AtomicBool::new(pale())) };
        let (kept, light) = (icon.bus.clone(), icon.light.clone());
        spawn(move || {
            let name = format!("{FACE}-{}-1", std::process::id());
            let Some(c) = bus::open(Session, 10) else { return };
            let served = c.object_server().at(PATH, Item { light }).is_ok() && c.object_server().at(MENU, Menu).is_ok() && c.request_name(name.as_str()).is_ok();
            if !served {
                return;
            }
            let here = c.clone();
            let join = move || drop(bus::call(&here, WATCHER, "/StatusNotifierWatcher", WATCHER, "RegisterStatusNotifierItem", &name));
            join();
            let _ = kept.set(c);
            // Didaftarkan lagi setiap kali panelnya dimulai ulang.
            bus::listen(Session, &["type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.kde.StatusNotifierWatcher'"], move |m| {
                if bus::take::<(String, String, String)>(m).is_some_and(|(.., new)| !new.is_empty()) {
                    join();
                }
            });
        });
        icon
    }
    /// Panel terang butuh ikon gelap, dan sebaliknya.
    pub fn paint(&self) {
        let light = pale();
        if self.light.swap(light, Relaxed) != light
            && let Some(c) = self.bus.get()
        {
            let _ = c.emit_signal(None::<BusName>, PATH, FACE, "NewIcon", &());
        }
    }
}
/// Panelnya terang. Panel GNOME selalu gelap.
fn pale() -> bool {
    desktop::now() != desktop::Gnome && scheme::light()
}

/// Lebar, tinggi, dan piksel dengan urutan kepekatan, merah, hijau, biru.
type Pixmap = (i32, i32, Vec<u8>);

/// Logo HanzDeck dalam satu warna: tujuh ubin yang membentuk huruf H, tepat di kotak piksel untuk tiap ukuran panel.
fn marks(light: bool) -> Vec<Pixmap> {
    /// Sisi ikonnya, sisi ubin, sela antarubin, dan tepinya.
    const SIZES: [(usize, usize, usize, usize); 7] = [(16, 4, 1, 1), (22, 6, 1, 1), (24, 6, 2, 1), (32, 8, 2, 2), (44, 12, 2, 2), (48, 12, 4, 2), (64, 16, 4, 4)];
    let shade = if light { 0 } else { 255 };
    SIZES
        .iter()
        .map(|&(side, tile, gap, edge)| {
            let mut px = vec![0u8; side * side * 4];
            for (column, row) in [(0, 0), (0, 1), (0, 2), (1, 1), (2, 0), (2, 1), (2, 2)] {
                let (left, top) = (edge + column * (tile + gap), edge + row * (tile + gap));
                for y in top..top + tile {
                    px[(y * side + left) * 4..][..tile * 4].chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[255, shade, shade, shade]));
                }
            }
            (side as i32, side as i32, px)
        })
        .collect()
}

struct Item {
    light: Arc<AtomicBool>,
}
#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }
    #[zbus(property)]
    fn id(&self) -> &str {
        "hanzdeck"
    }
    #[zbus(property)]
    fn title(&self) -> &str {
        "HanzDeck"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }
    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        ""
    }
    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<Pixmap> {
        marks(self.light.load(Relaxed))
    }
    #[zbus(property)]
    fn tool_tip(&self) -> (String, Vec<Pixmap>, String, String) {
        (String::new(), vec![], "HanzDeck".into(), String::new())
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
    /// GNOME hanya bisa membuka menu miliknya sendiri; di desktop lain klik kanan membuka menu HanzDeck.
    #[zbus(property)]
    fn menu(&self) -> ObjectPath<'static> {
        ObjectPath::from_static_str_unchecked(if desktop::now() == desktop::Gnome { MENU } else { "/NO_DBUSMENU" })
    }
    fn activate(&self, _x: i32, _y: i32) {
        post(Input::Tray(TRAY_LEFT));
    }
    fn context_menu(&self, _x: i32, _y: i32) {
        post(Input::Tray(TRAY_RIGHT));
    }
    fn secondary_activate(&self, _x: i32, _y: i32) {}
    fn scroll(&self, _by: i32, _way: String) {}
}

/// Menu yang digambar panelnya sendiri.
struct Menu;
type Props = HashMap<&'static str, Value<'static>>;
type Layout = (i32, Props, Vec<Value<'static>>);

fn entry(id: i32) -> Props {
    let label = match id {
        0 => return [("children-display", Value::from("submenu"))].into(),
        1 => t("Sematkan / lepas notch"),
        2 => "HanzDeck…".to_owned(),
        3 => return [("type", Value::from("separator"))].into(),
        _ => t("Tutup HanzDeck"),
    };
    [("label", Value::from(label.replace('_', "__")))].into()
}
fn clicked(id: i32, event: &str) {
    if event == "clicked" {
        match id {
            1 => post(Input::Tray(TRAY_LEFT)),
            2 => post(Input::Tray(TRAY_RIGHT)),
            4 => post(Input::Quit),
            _ => {}
        }
    }
}
#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }
    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        vec![]
    }
    fn get_layout(&self, parent: i32, _depth: i32, _names: Vec<String>) -> (u32, Layout) {
        let children = if parent == 0 { (1..=4).map(|id| Value::from((id, entry(id), Vec::<Value>::new()))).collect() } else { vec![] };
        (1, (parent, entry(parent), children))
    }
    fn get_group_properties(&self, ids: Vec<i32>, _names: Vec<String>) -> Vec<(i32, Props)> {
        (0..=4).filter(|id| ids.is_empty() || ids.contains(id)).map(|id| (id, entry(id))).collect()
    }
    fn get_property(&self, id: i32, name: &str) -> zbus::fdo::Result<Value<'static>> {
        entry(id).remove(name).ok_or_else(|| zbus::fdo::Error::InvalidArgs(name.into()))
    }
    fn event(&self, id: i32, event: &str, _data: OwnedValue, _time: u32) {
        clicked(id, event);
    }
    fn event_group(&self, all: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        all.iter().for_each(|e| clicked(e.0, &e.1));
        vec![]
    }
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }
    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (vec![], vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ikon_satu_warna_di_semua_ukuran() {
        for light in [false, true] {
            for (w, h, px) in marks(light) {
                let side = w as usize;
                let at = |x: usize, y: usize| &px[(y * side + x) * 4..][..4];
                // Titik tengah kesembilan kotaknya: kiri dan kanan penuh, tengahnya hanya baris kedua.
                let tiles: Vec<bool> = (0..9).map(|i| at(side * (i % 3 * 2 + 1) / 6, side * (i / 3 * 2 + 1) / 6)[0] == 255).collect();
                assert_eq!((h, px.len(), tiles), (w, side * side * 4, vec![true, false, true, true, true, true, true, false, true]));
                assert!(at(side / 6, side / 6)[1] == if light { 0 } else { 255 } && at(0, 0)[3] == 0 && at(side - 1, side - 1)[0] == 0);
            }
        }
    }

    #[test]
    fn isi_menu_gnome() {
        let (version, (id, root, children)) = Menu.get_layout(0, -1, vec![]);
        assert_eq!((version, id, root.len(), children.len()), (1, 0, 1, 4));
        assert_eq!(Menu.get_group_properties(vec![2, 9], vec![]).iter().map(|p| p.0).collect::<Vec<_>>(), [2]);
        assert!(Menu.get_property(3, "type").is_ok() && Menu.get_property(3, "label").is_err());
    }
}
