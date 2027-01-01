//! Sambungan ke server X11, juga lewat XWayland. Satu untuk thread utama yang menerima kejadian, dan satu untuk bertanya dari
//! thread mana pun; kalau digabung, jawaban untuk thread lain bisa menelan kejadian milik thread utama.
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
use x11rb::{
    connection::Connection,
    protocol::xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, PropMode, Window},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

pub struct Server {
    pub conn: RustConnection,
    pub root: Window,
    pub screen: usize,
    atoms: Mutex<HashMap<String, Atom>>,
}

/// Semua desktop.
pub const EVERYWHERE: u32 = 0xFFFF_FFFF;

impl Server {
    pub fn open() -> Option<Server> {
        let (conn, screen) = RustConnection::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        Some(Server { conn, root, screen, atoms: Mutex::default() })
    }
    pub fn atom(&self, name: &str) -> Atom {
        if let Some(a) = self.atoms.lock().ok().and_then(|a| a.get(name).copied()) {
            return a;
        }
        let made = self.conn.intern_atom(false, name.as_bytes()).ok().and_then(|c| c.reply().ok()).map_or(0, |r| r.atom);
        if let Ok(mut a) = self.atoms.lock() {
            a.insert(name.to_owned(), made);
        }
        made
    }
    /// Isi properti berformat 32 bit; kosong bila tidak ada.
    pub fn numbers(&self, window: Window, name: &str) -> Vec<u32> {
        let ask = self.conn.get_property(false, window, self.atom(name), AtomEnum::ANY, 0, 4096);
        ask.ok().and_then(|c| c.reply().ok()).and_then(|r| r.value32().map(Iterator::collect)).unwrap_or_default()
    }
    pub fn number(&self, window: Window, name: &str) -> Option<u32> {
        self.numbers(window, name).first().copied()
    }
    pub fn bytes(&self, window: Window, name: &str) -> Vec<u8> {
        let ask = self.conn.get_property(false, window, self.atom(name), AtomEnum::ANY, 0, 1 << 16);
        ask.ok().and_then(|c| c.reply().ok()).filter(|r| r.format == 8).map(|r| r.value).unwrap_or_default()
    }
    pub fn text(&self, window: Window, name: &str) -> String {
        String::from_utf8_lossy(&self.bytes(window, name)).into_owned()
    }
    /// Properti ini memuat nilai tersebut, misalnya `_NET_WM_STATE` memuat `_NET_WM_STATE_HIDDEN`.
    pub fn has(&self, window: Window, name: &str, value: &str) -> bool {
        let value = self.atom(value);
        value != 0 && self.numbers(window, name).contains(&value)
    }
    pub fn set_numbers(&self, window: Window, name: &str, kind: AtomEnum, values: &[u32]) {
        let _ = self.conn.change_property32(PropMode::REPLACE, window, self.atom(name), kind, values);
    }
    pub fn set_atoms(&self, window: Window, name: &str, values: &[&str]) {
        let all: Vec<u32> = values.iter().map(|v| self.atom(v)).collect();
        self.set_numbers(window, name, AtomEnum::ATOM, &all);
    }
    pub fn set_text(&self, window: Window, name: &str, text: &str) {
        let kind = self.atom("UTF8_STRING");
        let _ = self.conn.change_property8(PropMode::REPLACE, window, self.atom(name), kind, text.as_bytes());
    }
    /// Permintaan ke pengelola jendela tentang jendela ini.
    pub fn ask(&self, window: Window, what: &str, data: [u32; 5]) {
        let message = ClientMessageEvent::new(32, window, self.atom(what), data);
        let _ = self.conn.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, message);
        let _ = self.conn.flush();
    }
    /// Letak sudut kiri atas jendela di layar, lalu lebar dan tingginya. None bila jendelanya sudah tidak ada.
    pub fn place(&self, window: Window) -> Option<(i32, i32, i32, i32)> {
        let (size, at) = (self.conn.get_geometry(window).ok()?, self.conn.translate_coordinates(window, self.root, 0, 0).ok()?);
        let (size, at) = (size.reply().ok()?, at.reply().ok()?);
        Some((at.dst_x as i32, at.dst_y as i32, size.width as i32, size.height as i32))
    }
    /// Letak mouse, tombol yang sedang ditekan, dan jendela teratas di bawahnya.
    pub fn pointer(&self) -> Option<((i32, i32), u16, Window)> {
        let p = self.conn.query_pointer(self.root).ok()?.reply().ok()?;
        Some(((p.root_x as i32, p.root_y as i32), p.mask.into(), p.child))
    }
}

/// Sambungan untuk bertanya; None bila tidak ada X11.
pub fn side() -> Option<&'static Server> {
    static SIDE: OnceLock<Option<Server>> = OnceLock::new();
    SIDE.get_or_init(|| if cfg!(test) { None } else { Server::open() }).as_ref()
}
/// Sesinya Wayland, jadi yang terlihat lewat X11 hanya aplikasi yang memakai XWayland.
pub fn on_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}
