//! Jendela aplikasi yang sedang terbuka: daftarnya, identitasnya, dan perintah untuknya, lewat standar EWMH.
use super::{
    entries, sensors,
    window::{self, managed, monitor_at},
    x11::{EVERYWHERE, Server, side},
};
pub use crate::shared::appwindows::*;
use crate::win::window::{Handle, ICONS, Input, post, shell_event};
use std::{
    collections::{HashMap, HashSet},
    thread::{sleep, spawn},
    time::Duration,
};
use x11rb::{
    connection::Connection as _,
    cookie::Cookie,
    protocol::xproto::{AtomEnum, ConnectionExt as _, GetGeometryReply, GetPropertyReply, MapState, TranslateCoordinatesReply},
    rust_connection::RustConnection,
};

const STATE: &str = "_NET_WM_STATE";
const WIDE: &str = "_NET_WM_STATE_MAXIMIZED_HORZ";
const TALL: &str = "_NET_WM_STATE_MAXIMIZED_VERT";
const ABOVE: &str = "_NET_WM_STATE_ABOVE";

/// Keterangan tentang satu jendela.
struct Facts {
    state: Vec<u32>,
    kind: Vec<u32>,
    desktop: Option<u32>,
    process: u32,
    /// Jendela yang memiliki kotak dialog ini; 0 bila berdiri sendiri.
    owner: u32,
    title: String,
    middle: (i32, i32),
}
type Asked<'a, R> = Option<Cookie<'a, RustConnection, R>>;
/// Semuanya ditanyakan sekaligus, lalu jawabannya dibaca. Menunggu server satu per satu terasa sebagai animasi yang tersendat.
fn facts(x: &Server, windows: &[u32]) -> Vec<Facts> {
    let names = [STATE, "_NET_WM_WINDOW_TYPE", "_NET_WM_DESKTOP", "_NET_WM_PID", "WM_TRANSIENT_FOR", "_NET_WM_NAME", "WM_NAME"].map(|n| x.atom(n));
    let ask = |w: &u32| (names.map(|n| x.conn.get_property(false, *w, n, AtomEnum::ANY, 0, 256).ok()), x.conn.get_geometry(*w).ok(), x.conn.translate_coordinates(*w, x.root, 0, 0).ok());
    let sent: Vec<_> = windows.iter().map(ask).collect();
    let numbers = |r: Option<GetPropertyReply>| r.and_then(|r| r.value32().map(Iterator::collect::<Vec<u32>>)).unwrap_or_default();
    let read = |(rows, size, at): ([Asked<GetPropertyReply>; 7], Asked<GetGeometryReply>, Asked<TranslateCoordinatesReply>)| {
        let [state, kind, desktop, process, owner, name, old] = rows.map(|c| c.and_then(|c| c.reply().ok()));
        let (size, at) = (size.and_then(|c| c.reply().ok()).unwrap_or_default(), at.and_then(|c| c.reply().ok()).unwrap_or_default());
        Facts {
            state: numbers(state),
            kind: numbers(kind),
            desktop: numbers(desktop).first().copied(),
            process: numbers(process).first().copied().unwrap_or(0),
            owner: numbers(owner).first().copied().unwrap_or(0),
            title: name.map(text).filter(|t| !t.is_empty()).or(old.map(text)).unwrap_or_default(),
            middle: (at.dst_x as i32 + size.width as i32 / 2, at.dst_y as i32 + size.height as i32 / 2),
        }
    };
    sent.into_iter().map(read).collect()
}
/// Aplikasi lama menulis judulnya dengan satu byte untuk tiap huruf.
fn text(r: GetPropertyReply) -> String {
    if r.type_ == u32::from(AtomEnum::STRING) { r.value.iter().map(|b| *b as char).collect() } else { String::from_utf8_lossy(&r.value).into_owned() }
}
/// Aturan yang sama dengan daftar jendela desktopnya: tidak meminta disembunyikan, bukan milik jendela lain, dan ada di ruang kerja ini.
fn listed(x: &Server, f: &Facts, all: &[u32]) -> bool {
    let is = |list: &[u32], name: &str| list.contains(&x.atom(name));
    let here = || x.number(x.root, "_NET_CURRENT_DESKTOP").is_none_or(|now| f.desktop == Some(now));
    !is(&f.state, "_NET_WM_STATE_SKIP_TASKBAR") && (f.kind.is_empty() || is(&f.kind, "_NET_WM_WINDOW_TYPE_NORMAL") || is(&f.kind, "_NET_WM_WINDOW_TYPE_DIALOG")) && !all.contains(&f.owner) && (f.desktop.is_none_or(|d| d == EVERYWHERE) || here())
}
/// Keterangan jendela ini bila masih dikelola desktopnya.
fn known(window: isize) -> Option<(&'static Server, u32, Vec<u32>)> {
    let x = side().filter(|_| window > 0)?;
    let all = managed(x);
    all.contains(&(window as u32)).then_some((x, window as u32, all))
}

/// Jendela yang juga tampil di daftar jendela desktopnya.
#[derive(Default)]
pub struct AppWindows {
    /// Proses, nomor aplikasi, dan berkas programnya. Diingat karena mencarinya jauh lebih lama daripada mendaftar jendelanya.
    known: HashMap<isize, (u32, String, String)>,
    /// Yang sedang meminta perhatian pengguna.
    calling: HashSet<isize>,
    /// Letak ikon di Dock yang sudah diberitahukan ke desktopnya.
    aimed: HashMap<isize, [i32; 4]>,
}
impl AppWindows {
    /// Yang terdepan lebih dulu.
    pub fn read(&mut self) -> Vec<AppWindow> {
        let Some(x) = side() else { return vec![] };
        let all = managed(x);
        let mut found = vec![];
        for (w, f) in all.iter().zip(facts(x, &all)) {
            let hwnd = *w as isize;
            if f.title.is_empty() || !listed(x, &f, &all) {
                continue;
            }
            let own = self.known.get(&hwnd).filter(|k| k.0 == f.process).cloned().unwrap_or_else(|| identify(x, *w, f.process));
            if !f.state.contains(&x.atom("_NET_WM_STATE_DEMANDS_ATTENTION")) {
                self.calling.remove(&hwnd);
            } else if self.calling.insert(hwnd) {
                post(Input::Shell(shell_event::FLASH, hwnd));
            }
            self.known.insert(hwnd, own.clone());
            found.push(AppWindow { hwnd, id: own.1, path: own.2, title: f.title, minimized: f.state.contains(&x.atom("_NET_WM_STATE_HIDDEN")), monitor: monitor_at(f.middle).device });
        }
        let gone = |k: &isize| !found.iter().any(|w: &AppWindow| w.hwnd == *k);
        self.known.retain(|k, _| !gone(k));
        self.calling.retain(|k| !gone(k));
        self.aimed.retain(|k, _| !gone(k));
        self.aim(x, &found);
        found
    }
    /// Jendela yang diperkecil bergerak menuju ikonnya di Dock.
    fn aim(&mut self, x: &Server, found: &[AppWindow]) {
        const NAME: &str = "_NET_WM_ICON_GEOMETRY";
        let Ok(icons) = ICONS.lock() else { return };
        for w in found {
            let place = icons.iter().find(|i| i.0 == w.hwnd).map(|i| i.1);
            if place == self.aimed.get(&w.hwnd).copied() {
                continue;
            }
            match place {
                Some([l, t, r, b]) => {
                    x.set_numbers(w.hwnd as u32, NAME, AtomEnum::CARDINAL, &[l, t, r - l, b - t].map(|n| n as u32));
                    self.aimed.insert(w.hwnd, [l, t, r, b]);
                }
                None => {
                    let _ = x.conn.delete_property(w.hwnd as u32, x.atom(NAME));
                    self.aimed.remove(&w.hwnd);
                }
            }
        }
        let _ = x.conn.flush();
    }
}
fn identify(x: &Server, w: u32, process: u32) -> (u32, String, String) {
    let path = if process > 0 { sensors::program(process) } else { String::new() };
    // Aplikasi GTK, KDE, Flatpak, dan Snap menyebut nomornya sendiri.
    let about = |file: &str| std::fs::read_to_string(format!("/proc/{process}/{file}")).unwrap_or_default();
    let boxed = about("root/.flatpak-info").lines().find_map(|l| l.strip_prefix("name=").map(str::to_owned));
    let said: Vec<String> = [x.text(w, "_GTK_APPLICATION_ID"), x.text(w, "_KDE_NET_WM_DESKTOP_FILE")].into_iter().chain(boxed).chain(packaged(&about("attr/current"))).filter(|t| !t.is_empty()).collect();
    (process, entries::public(&entries::of_window(&said, &classes(x, w), &path)), path)
}
/// "snap.firefox.firefox (enforce)" menjadi "firefox_firefox", nama berkas .desktop-nya.
fn packaged(label: &str) -> Option<String> {
    Some(label.split_whitespace().next()?.strip_prefix("snap.")?.replacen('.', "_", 1))
}
/// Nama program dan nama kelas jendelanya.
fn classes(x: &Server, w: u32) -> Vec<String> {
    x.text(w, "WM_CLASS").split('\0').filter(|t| !t.is_empty()).map(str::to_owned).collect()
}

pub fn on_taskbar(window: isize) -> bool {
    known(window).is_some_and(|(x, w, all)| facts(x, &[w]).first().is_some_and(|f| listed(x, f, &all)))
}
/// Jendela teratas yang memiliki kotak dialog ini, atau jendela itu sendiri.
pub fn owner_of(window: isize) -> isize {
    let Some(x) = side().filter(|_| window > 0) else { return window };
    let owner = |w: &u32| x.number(*w, "WM_TRANSIENT_FOR").filter(|o| *o != 0 && *o != x.root);
    std::iter::successors(Some(window as u32), owner).take(8).last().map_or(window, |w| w as isize)
}
pub fn process_of(window: isize) -> u32 {
    side().filter(|_| window > 0).map_or(0, |x| window::process_of(x, window as u32))
}
pub fn activate(window: isize) {
    window::activate(Handle(window));
}
pub fn minimize(window: isize) {
    if let Some(x) = side().filter(|_| window > 0) {
        x.ask(window as u32, "WM_CHANGE_STATE", [3, 0, 0, 0, 0]);
    }
}
pub fn maximize(window: isize) {
    if let Some(x) = side().filter(|_| window > 0) {
        x.ask(window as u32, STATE, [u32::from(!maximized(window)), x.atom(TALL), x.atom(WIDE), 2, 0]);
    }
}
fn has(window: isize, names: &[&str]) -> bool {
    side().filter(|_| window > 0).is_some_and(|x| {
        let all = x.numbers(window as u32, STATE);
        names.iter().all(|n| all.contains(&x.atom(n)))
    })
}
pub fn maximized(window: isize) -> bool {
    has(window, &[TALL, WIDE])
}
pub fn minimized(window: isize) -> bool {
    has(window, &["_NET_WM_STATE_HIDDEN"])
}
fn map_state(window: isize) -> Option<MapState> {
    side().filter(|_| window > 0).and_then(|x| x.conn.get_window_attributes(window as u32).ok()?.reply().ok()).map(|a| a.map_state)
}
pub fn exists(window: isize) -> bool {
    map_state(window).is_some()
}
pub fn shown(window: isize) -> bool {
    map_state(window) == Some(MapState::VIEWABLE) && !minimized(window)
}
pub fn topmost(window: isize) -> bool {
    has(window, &[ABOVE])
}
pub fn set_topmost(window: isize, on: bool) {
    let Some(x) = side().filter(|_| window > 0) else { return };
    let w = window as u32;
    // Jendela berjenis dock milik KCG Notch selalu di atas, kecuali diminta di bawah.
    let dock = x.has(w, "_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DOCK");
    for (name, on) in [("_NET_WM_STATE_BELOW", dock && !on), (ABOVE, on)] {
        let (what, mut all) = (x.atom(name), x.numbers(w, STATE));
        // Yang belum tampil belum dikenal pengelola jendelanya, jadi penandanya ditulis langsung.
        if x.number(w, "WM_STATE").unwrap_or(0) == 0 && all.contains(&what) != on {
            all.retain(|s| *s != what);
            all.extend(on.then_some(what));
            x.set_numbers(w, STATE, AtomEnum::ATOM, &all);
        }
        x.ask(w, STATE, [u32::from(on), what, 0, 2, 0]);
    }
}
/// Menaruh jendela tepat di belakang jendela lain.
pub fn place_below(window: isize, above: isize) {
    window::place_below(Handle(window), Handle(above));
}
/// Sama seperti menekan tombol silang: aplikasinya masih bisa bertanya soal pekerjaan yang belum disimpan.
pub fn close(window: isize) -> bool {
    if let Some(x) = side().filter(|_| window > 0) {
        x.ask(window as u32, "_NET_CLOSE_WINDOW", [0, 2, 0, 0, 0]);
    }
    true
}
/// Mengembalikan fokus ke jendela yang tadi dipakai. Yang sudah ditutup atau diperkecil diganti jendela terdepan.
pub fn hand_back(before: isize) {
    activate(if shown(before) { before } else { front() });
}
/// Jendela aplikasi lain yang paling depan; 0 bila semuanya diperkecil.
fn front() -> isize {
    let Some(x) = side() else { return 0 };
    let (all, hidden) = (managed(x), x.atom("_NET_WM_STATE_HIDDEN"));
    let mine = |f: &Facts| f.process == std::process::id();
    all.iter().zip(facts(x, &all)).find(|(_, f)| !mine(f) && !f.state.contains(&hidden) && listed(x, f, &all)).map_or(0, |(w, _)| *w as isize)
}
/// Batas jendela yang terlihat mata, tanpa bayangannya.
pub fn bounds(window: isize) -> Place {
    let found = side().filter(|_| window > 0).and_then(|x| window::bounds(x, window as u32));
    found.map_or(Place::default(), |[l, t, r, b]| (l, t, r - l, b - t))
}
/// Menaruh jendela di separuh area kerja monitornya.
pub fn snap(window: isize, left: bool) {
    let Some(x) = side().filter(|_| window > 0) else { return };
    let w = window as u32;
    spawn(move || {
        if maximized(window) {
            x.ask(w, STATE, [0, x.atom(TALL), x.atom(WIDE), 2, 0]);
            // Aplikasinya menggambar bayangannya lagi setelah tidak maksimal, dan tebalnya ikut dihitung.
            sleep(Duration::from_millis(160));
        }
        let (b, four) = (bounds(window), |name: &str| <[u32; 4]>::try_from(x.numbers(w, name)).unwrap_or_default().map(|n| n as i32));
        let work = monitor_at((b.0 + b.2 / 2, b.1 + b.3 / 2)).work;
        let [x0, y0, wide, tall] = half(work, left, four("_NET_FRAME_EXTENTS"), four("_GTK_FRAME_EXTENTS"));
        // Dari panel, dengan letak dan ukurannya sekaligus, dihitung dari sudut kiri atas.
        x.ask(w, "_NET_MOVERESIZE_WINDOW", [0x2F01, x0 as u32, y0 as u32, wide as u32, tall as u32]);
    });
}
/// Letak dan ukuran yang diminta supaya jendelanya tampak rapat di separuh area ini. Ukurannya tanpa bingkai dari pengelola jendela,
/// tetapi dengan bayangan yang digambar aplikasinya sendiri; keduanya kiri, kanan, atas, bawah.
fn half((l, t, r, b): Place, left: bool, frame: [i32; 4], shadow: [i32; 4]) -> [i32; 4] {
    let wide = (r - l) / 2;
    [if left { l } else { l + wide } - shadow[0], t - shadow[2], wide - frame[0] - frame[1] + shadow[0] + shadow[1], b - t - frame[2] - frame[3] + shadow[2] + shadow[3]]
}

pub fn title(window: isize) -> String {
    side().filter(|_| window > 0).and_then(|x| facts(x, &[window as u32]).pop()).map(|f| f.title).unwrap_or_default()
}
pub fn class_of(window: isize) -> String {
    side().filter(|_| window > 0).and_then(|x| classes(x, window as u32).pop()).unwrap_or_default()
}
/// Jendela ini desktopnya sendiri.
pub fn is_desktop(window: isize) -> bool {
    window == 0 || side().is_some_and(|x| window as u32 == x.root || x.has(window as u32, "_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DESKTOP"))
}
/// Pengguna masih di desktop: yang aktif desktopnya sendiri, atau panel KCG Notch yang selalu di atas.
pub fn on_desktop(front: isize) -> bool {
    is_desktop(front) || topmost(front) && process_of(front) == std::process::id()
}
/// Desktop sedang berada di depan jendela ini.
pub fn behind_desktop(_window: isize) -> bool {
    side().is_some_and(|x| x.number(x.root, "_NET_SHOWING_DESKTOP") == Some(1))
}
pub fn monitor_of(window: isize) -> String {
    let (l, t, w, h) = bounds(window);
    if w == 0 { String::new() } else { monitor_at((l + w / 2, t + h / 2)).device }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separuh_layar_dengan_bingkai_dan_bayangan() {
        let work = (0, 30, 1920, 1080);
        assert_eq!(half(work, true, [0; 4], [0; 4]), [0, 30, 960, 1050]);
        // Bingkai dari pengelola jendela: kiri 2, kanan 2, atas 28, bawah 4.
        assert_eq!(half(work, false, [2, 2, 28, 4], [0; 4]), [960, 30, 956, 1018]);
        // Bayangan GTK digambar di dalam jendelanya, jadi jendelanya harus melebihi areanya.
        assert_eq!(half(work, false, [0; 4], [26, 26, 23, 29]), [934, 7, 1012, 1102]);
    }

    #[test]
    fn nomor_aplikasi_snap() {
        assert_eq!([packaged("snap.firefox.firefox (enforce)\n"), packaged("unconfined\n"), packaged("")], [Some("firefox_firefox".into()), None, None]);
    }

    #[test]
    fn tanpa_layar_semuanya_kosong() {
        assert!(AppWindows::default().read().is_empty() && !on_taskbar(5) && !exists(5) && title(5).is_empty() && monitor_of(5).is_empty());
        assert!(is_desktop(0) && on_desktop(0) && !on_desktop(5) && owner_of(5) == 5);
    }
}
