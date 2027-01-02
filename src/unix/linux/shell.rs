//! Ikon di panel, mulai otomatis, dialog berkas, daya, tema, dan papan klip.
use super::{
    ask,
    bus::{self, Session, System},
    chooser::{self, Way},
    clip,
    desktop::{self, Cinnamon, Gnome, Kde, Mate, Xfce},
    entries,
    panel::Icon,
    places, tools,
};
pub use super::scheme::{accent, light, set_light};
use crate::win::{
    keys::{VIRTUAL_KEY, VK_LWIN},
    window::Handle,
};
use serde::Serialize;
use std::{fs, io, path::PathBuf, thread::spawn};
use zbus::zvariant::DynamicType;

/// Argumen saat dijalankan otomatis sesudah masuk.
pub const BY_WINDOWS: &str = "--mulai";

pub struct Tray(Icon);
impl Tray {
    pub fn new(_window: Handle) -> Tray {
        Tray(Icon::new())
    }
    /// Warnanya mengikuti terang gelapnya panel.
    pub fn paint(&mut self) {
        self.0.paint();
    }
    /// Ikonnya mendaftar sendiri lagi setiap kali panelnya dimulai ulang.
    pub fn again(&self) {}
    pub fn tell(&self, title: &str, text: &str) {
        let (title, text) = (title.to_owned(), text.to_owned());
        spawn(move || ask::notify(&title, &text));
    }
}

// ---------------------------------------------------------------- mulai otomatis

fn start_file() -> PathBuf {
    entries::base("XDG_CONFIG_HOME", ".config").join("autostart/kcgnotch-rust.desktop")
}
/// Berkas programnya. AppImage berjalan dari tempat sementara, jadi yang dipakai berkas aslinya.
fn program() -> String {
    std::env::var("APPIMAGE").ok().filter(|p| p.starts_with('/')).unwrap_or_else(|| std::env::current_exe().unwrap_or_default().display().to_string())
}
pub fn starts() -> bool {
    !cfg!(test) && fs::read_to_string(start_file()).is_ok_and(|t| runs(&t, &program()))
}
pub fn set_starts(on: bool) -> bool {
    if cfg!(test) {
        return true;
    }
    let file = start_file();
    let done = if on { fs::create_dir_all(file.parent().unwrap_or(&file)).and_then(|()| fs::write(&file, entry(&program()))) } else { fs::remove_file(&file) };
    done.is_ok() || !on && done.is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}
fn entry(program: &str) -> String {
    // Tanda yang berarti khusus di berkas .desktop: dikutip dulu untuk perintahnya, lalu garis miringnya digandakan lagi untuk isi berkasnya.
    let quoted = program.chars().flat_map(|c| if "\"`$\\".contains(c) { vec!['\\', c] } else if c == '%' { vec!['%', '%'] } else { vec![c] }).collect::<String>().replace('\\', "\\\\");
    format!("[Desktop Entry]\nType=Application\nName=KCG Notch\nExec=\"{quoted}\" {BY_WINDOWS}\nIcon=kcgnotch-rust\nX-GNOME-Autostart-enabled=true\n")
}
/// Berkasnya masih berlaku dan menjalankan program ini.
fn runs(text: &str, program: &str) -> bool {
    let has = |line: &str| text.lines().any(|l| l.trim() == line);
    let exec = text.lines().find_map(|l| l.strip_prefix("Exec=")).unwrap_or_default().replace("\\\\", "\\");
    !has("Hidden=true") && !has("X-GNOME-Autostart-enabled=false") && entries::split(&exec).first().is_some_and(|p| p.replace("%%", "%") == program)
}
/// Satu dari tujuh warna aksen Windows, dari terang ke gelap; di sini hanya satu.
pub fn accent_shade(_: usize) -> crate::theme::Color {
    accent(false)
}

// ---------------------------------------------------------------- dialog berkas

pub fn pick_file(owner: Handle, title: &str, kind: (&str, &str)) -> Option<String> {
    pick_kinds(owner, title, &[kind])
}
/// Beberapa jenis berkas sekaligus; yang pertama terpilih lebih dulu.
pub fn pick_kinds(_owner: Handle, title: &str, kinds: &[(&str, &str)]) -> Option<String> {
    chooser::pick(Way::File, title, kinds, "").pop()
}
pub fn pick_file_from(_owner: Handle, title: &str, kind: (&str, &str), folder: &str) -> Option<String> {
    chooser::pick(Way::File, title, &[kind], folder).pop()
}
pub fn pick_any(owner: Handle, title: &str) -> Option<String> {
    pick_kinds(owner, title, &[])
}
pub fn pick_folder(owner: Handle, title: &str) -> Option<String> {
    pick_folder_from(owner, title, "")
}
pub fn pick_folder_from(_owner: Handle, title: &str, folder: &str) -> Option<String> {
    chooser::pick(Way::Folder, title, &[], folder).pop()
}
pub fn pick_many(_owner: Handle, title: &str, folders: bool) -> Vec<String> {
    chooser::pick(if folders { Way::Folders } else { Way::Files }, title, &[], "")
}
pub fn save_file(_owner: Handle, title: &str, name: &str, kind: (&str, &str)) -> Option<String> {
    chooser::pick(Way::Save, title, &[kind], &format!("{}/{name}", places::documents())).pop()
}
pub fn open(target: &str) {
    super::apps::open(target, "");
}

// ---------------------------------------------------------------- daya

const SESSION: &str = "org.gnome.SessionManager";

/// Panggilan ke layanan desktop yang memang sedang berjalan.
fn order<B: Serialize + DynamicType>(service: &str, path: &str, face: &str, member: &str, body: &B) -> bool {
    bus::has(Session, service) && bus::send(Session, service, path, face, member, body)
}
fn machine(member: &str) -> bool {
    bus::send(System, "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", member, &true)
}
/// Menutup sesinya lewat pengelola sesi KDE atau Xfce, yang memberi aplikasi kesempatan menyimpan pekerjaannya.
fn politely(kde: &str, xfce: &str) -> bool {
    const XFCE: &str = "org.xfce.SessionManager";
    match desktop::now() {
        Kde => order("org.kde.Shutdown", "/Shutdown", "org.kde.Shutdown", kde, &()),
        Xfce if xfce == "Logout" => order(XFCE, "/org/xfce/SessionManager", "org.xfce.Session.Manager", xfce, &(false, true)),
        Xfce => order(XFCE, "/org/xfce/SessionManager", "org.xfce.Session.Manager", xfce, &true),
        _ => false,
    }
}
pub fn lock() {
    spawn(|| {
        let own = match desktop::now() {
            Gnome => order("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver", "org.gnome.ScreenSaver", "Lock", &()),
            Cinnamon => order("org.cinnamon.ScreenSaver", "/org/cinnamon/ScreenSaver", "org.cinnamon.ScreenSaver", "Lock", &""),
            Mate => order("org.mate.ScreenSaver", "/org/mate/ScreenSaver", "org.mate.ScreenSaver", "Lock", &()),
            Xfce => order("org.xfce.ScreenSaver", "/org/xfce/ScreenSaver", "org.xfce.ScreenSaver", "Lock", &()) || tools::run("xflock4", &[]),
            _ => order("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver", "Lock", &()),
        };
        if !own && !bus::send(System, "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "Lock", &()) {
            tools::run("xdg-screensaver", &["lock"]);
        }
    });
}
pub fn sleep() {
    spawn(|| machine("Suspend"));
}
pub fn sign_out() {
    spawn(|| {
        // 1 berarti tanpa bertanya lagi; aplikasi yang belum menyimpan tetap boleh menahannya.
        let done = politely("logout", "Logout") || order(SESSION, "/org/gnome/SessionManager", SESSION, "Logout", &1u32);
        if !done {
            bus::send(System, "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "Terminate", &());
        }
    });
}
pub fn restart() {
    spawn(|| politely("logoutAndReboot", "Restart") || machine("Reboot"));
}
pub fn shut_down() {
    spawn(|| politely("logoutAndShutdown", "Shutdown") || machine("PowerOff"));
}

// ---------------------------------------------------------------- tombol dan papan klip

/// Menekan Super + satu tombol.
pub fn win_key(key: u16) {
    press(&[VK_LWIN, VIRTUAL_KEY(key)]);
}
pub fn press(keys: &[VIRTUAL_KEY]) {
    clip::press(keys);
}
pub fn copy(window: Handle, text: &str) {
    clip::write_text(window, text);
}
pub fn paste(_window: Handle) -> String {
    clip::text()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn berkas_mulai_otomatis_dibaca_kembali() {
        for path in ["/usr/bin/kcgnotch-rust", "/home/a/App Saya/Hanz \"Deck\" 100%.AppImage", r"/opt/a\b$c`d/kcgnotch-rust"] {
            let text = entry(path);
            assert!(runs(&text, path), "{text}");
            assert!(!runs(&text, "/lain") && !runs(&format!("{text}Hidden=true\n"), path) && !runs(&text.replace("enabled=true", "enabled=false"), path));
        }
        assert!(!runs("", "/usr/bin/kcgnotch-rust"));
    }
}
