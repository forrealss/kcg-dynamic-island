//! Layar, jendela aplikasi lain, mouse, dan tombol, dibaca lewat X11 dan standar EWMH.
use super::{
    keymap,
    view::{STATE, desk, mask_of},
    x11::{Server, side},
};
pub use super::view::Pace;
use crate::win::{
    keys::*,
    window::{Handle, Monitor, Shape, side_by_side},
};
use std::{
    sync::{Mutex, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};
use x11rb::protocol::{randr::ConnectionExt as _, xproto::ConnectionExt as _};

pub fn wake(_window: isize) {
    super::view::wake();
}

// ---------------------------------------------------------------- layar

static SCREENS: Mutex<Option<(Instant, Vec<Monitor>)>> = Mutex::new(None);

/// Susunan layarnya berubah, jadi dibaca ulang.
pub fn forget() {
    if let Ok(mut s) = SCREENS.lock() {
        *s = None;
    }
}
/// Skala tampilan: 96 titik per inci berarti 1.
fn scale(x: &Server) -> f32 {
    let text = x.text(x.root, "RESOURCE_MANAGER");
    let dpi = text.lines().find_map(|l| l.strip_prefix("Xft.dpi:")).and_then(|v| v.trim().parse::<f32>().ok());
    let times = std::env::var("GDK_SCALE").ok().and_then(|v| v.parse::<f32>().ok());
    dpi.map(|d| d / 96.0).or(times).unwrap_or(1.0).clamp(1.0, 4.0)
}
pub fn scaled((w, h): (i32, i32)) -> (i32, i32) {
    let k = monitor("").dpi;
    ((w as f32 * k) as i32, (h as f32 * k) as i32)
}
/// Semua layar, yang utama lebih dulu.
pub fn monitors() -> Vec<Monitor> {
    if let Some((_, all)) = SCREENS.lock().ok().and_then(|s| s.clone()).filter(|s| s.0.elapsed() < Duration::from_secs(2)) {
        return all;
    }
    let all = side().map(read).filter(|m| !m.is_empty()).unwrap_or_else(|| vec![Monitor { device: "layar".into(), primary: true, left: 0, top: 0, w: 1920, h: 1080, work: (0, 0, 1920, 1080), dpi: 1.0, hz: 60, roof: 0 }]);
    if let Ok(mut s) = SCREENS.lock() {
        *s = Some((Instant::now(), all.clone()));
    }
    all
}
fn read(x: &Server) -> Vec<Monitor> {
    let Some(found) = x.conn.randr_get_monitors(x.root, true).ok().and_then(|c| c.reply().ok()) else { return vec![] };
    let (k, hz) = (scale(x), x.conn.randr_get_screen_info(x.root).ok().and_then(|c| c.reply().ok()).map_or(60, |r| u32::from(r.rate)));
    let whole = x.numbers(x.root, "_NET_WORKAREA");
    // GNOME juga menyebutkannya per layar.
    let each = x.numbers(x.root, &format!("_GTK_WORKAREAS_D{}", x.number(x.root, "_NET_CURRENT_DESKTOP").unwrap_or(0)));
    let mut all: Vec<Monitor> = found
        .monitors
        .iter()
        .map(|m| {
            let (left, top, w, h) = (m.x as i32, m.y as i32, m.width as i32, m.height as i32);
            let name = x.conn.get_atom_name(m.name).ok().and_then(|c| c.reply().ok()).map(|r| String::from_utf8_lossy(&r.name).into_owned());
            let work = work((left, top, left + w, top + h), &whole, &each);
            let roof = roof(x, (left, top, w, h));
            Monitor { device: name.unwrap_or_else(|| "layar".into()), primary: m.primary, left, top, w, h, work, dpi: k, hz: if (24..=500).contains(&hz) { hz } else { 60 }, roof }
        })
        .collect();
    all.sort_by_key(|m| !m.primary);
    if let Some(first) = all.first_mut() {
        first.primary = true;
    }
    all
}
/// Area tanpa panel desktop: kiri, atas, kanan, bawah.
fn work(m: (i32, i32, i32, i32), whole: &[u32], each: &[u32]) -> (i32, i32, i32, i32) {
    let area = |c: &[u32]| (c[0] as i32, c[1] as i32, (c[0] + c[2]) as i32, (c[1] + c[3]) as i32);
    if let Some(own) = each.chunks_exact(4).map(area).find(|a| a.0 >= m.0 && a.1 >= m.1 && a.2 <= m.2 && a.3 <= m.3) {
        return own;
    }
    // Satu area untuk semua layar; hanya tepi yang bersinggungan yang berlaku untuk layar ini.
    let Some(a) = whole.get(..4).map(area) else { return m };
    let cut = (m.0.max(a.0), m.1.max(a.1), m.2.min(a.2), m.3.min(a.3));
    if cut.2 - cut.0 < (m.2 - m.0) / 2 || cut.3 - cut.1 < (m.3 - m.1) / 2 { m } else { cut }
}
/// Tepi teratas yang boleh dipakai notch dan bar: tepat di bawah panel desktop bila ada di atas, seperti di GNOME.
/// Panelnya selalu digambar di atas jendela biasa, jadi notch di tepi layar akan tertutup. Bar milik KCG Notch sendiri tidak dihitung.
fn roof(x: &Server, (left, top, w, h): (i32, i32, i32, i32)) -> i32 {
    let struts = managed(x).into_iter().filter(|win| process_of(x, *win) != std::process::id()).filter_map(|win| x.numbers(win, "_NET_WM_STRUT_PARTIAL").try_into().ok().map(|s: [u32; 12]| (s[2] as i32, s[8] as i32, s[9] as i32)));
    let own = managed(x).into_iter().any(|win| process_of(x, win) == std::process::id() && x.numbers(win, "_NET_WM_STRUT_PARTIAL").get(2).is_some_and(|t| *t > 0));
    let others = struts.filter(|(t, from, to)| *t > 0 && *from < left + w && *to >= left).map(|s| s.0 - top).max().unwrap_or(0);
    // Panel GNOME bukan jendela X11; yang terlihat hanya area kerjanya.
    let shell = if own { 0 } else { work((left, top, left + w, top + h), &x.numbers(x.root, "_NET_WORKAREA"), &x.numbers(x.root, &format!("_GTK_WORKAREAS_D{}", x.number(x.root, "_NET_CURRENT_DESKTOP").unwrap_or(0)))).1 - top };
    static KNOWN: Mutex<Vec<((i32, i32), i32)>> = Mutex::new(vec![]);
    let mut panel = others.max(shell);
    if let Ok(mut k) = KNOWN.lock() {
        // Selama bar KCG Notch ikut mengurangi areanya, dipakai yang terakhir diketahui.
        if own && others == 0 {
            panel = k.iter().find(|k| k.0 == (left, top)).map_or(0, |k| k.1);
        } else {
            k.retain(|k| k.0 != (left, top));
            k.push(((left, top), panel));
        }
    }
    top + if (1..=h / 8).contains(&panel) { panel } else { 0 }
}
/// Layar pilihan pengguna, atau layar utama bila yang dipilih sedang dilepas.
pub fn monitor(device: &str) -> Monitor {
    let mut all = monitors();
    let at = all.iter().position(|m| m.device == device).unwrap_or(0);
    all.swap_remove(at)
}
/// Layar tempat titik ini berada, atau layar utama.
pub fn monitor_at((x, y): (i32, i32)) -> Monitor {
    let all = monitors();
    all.iter().find(|m| x >= m.left && x < m.left + m.w && y >= m.top && y < m.top + m.h).or(all.first()).cloned().unwrap_or_default()
}

// ---------------------------------------------------------------- jendela aplikasi lain

/// Semua jendela yang dikelola, yang terdepan lebih dulu.
pub fn managed(x: &Server) -> Vec<u32> {
    let mut all = x.numbers(x.root, "_NET_CLIENT_LIST_STACKING");
    if all.is_empty() {
        all = x.numbers(x.root, "_NET_CLIENT_LIST");
    }
    all.reverse();
    all
}
pub fn process_of(x: &Server, window: u32) -> u32 {
    x.number(window, "_NET_WM_PID").unwrap_or(0)
}
pub fn minimized(x: &Server, window: u32) -> bool {
    x.has(window, "_NET_WM_STATE", "_NET_WM_STATE_HIDDEN")
}
/// Jendela biasa yang juga tampil di daftar jendela desktopnya, di ruang kerja yang sedang terlihat.
pub fn ordinary(x: &Server, window: u32) -> bool {
    if x.has(window, "_NET_WM_STATE", "_NET_WM_STATE_SKIP_TASKBAR") {
        return false;
    }
    let types = x.numbers(window, "_NET_WM_WINDOW_TYPE");
    if !types.is_empty() && !["_NET_WM_WINDOW_TYPE_NORMAL", "_NET_WM_WINDOW_TYPE_DIALOG"].iter().any(|t| types.contains(&x.atom(t))) {
        return false;
    }
    let (desktop, current) = (x.number(window, "_NET_WM_DESKTOP"), x.number(x.root, "_NET_CURRENT_DESKTOP"));
    desktop.is_none() || current.is_none() || desktop == current || desktop == Some(super::x11::EVERYWHERE)
}
/// Batas jendela yang terlihat mata: dengan bingkainya, tanpa bayangan yang digambar aplikasinya sendiri.
pub fn bounds(x: &Server, window: u32) -> Option<[i32; 4]> {
    let (l, t, w, h) = x.place(window)?;
    let four = |name: &str| x.numbers(window, name).try_into().map_or([0; 4], |a: [u32; 4]| a.map(|v| v as i32));
    let (frame, shadow) = (four("_NET_FRAME_EXTENTS"), four("_GTK_FRAME_EXTENTS"));
    let side = |i: usize| shadow[i] - frame[i];
    Some([l + side(0), t + side(2), l + w - side(1), t + h - side(3)])
}
/// Nama berkas program pemilik jendela ini.
pub fn program_of(x: &Server, window: u32) -> String {
    std::fs::read_link(format!("/proc/{}/exe", process_of(x, window))).map(|p| p.to_string_lossy().trim_end_matches(" (deleted)").to_owned()).unwrap_or_default()
}
fn visible(x: &Server, m: &Monitor, most: usize) -> Vec<u32> {
    let on = |w: &u32| bounds(x, *w).is_some_and(|b| b[0] < m.left + m.w && b[2] > m.left && b[1] < m.top + m.h && b[3] > m.top);
    managed(x).into_iter().filter(|w| process_of(x, *w) != std::process::id() && !minimized(x, *w) && ordinary(x, *w) && on(w)).take(most).collect()
}
fn covers(x: &Server, window: u32, m: &Monitor) -> bool {
    let whole = || bounds(x, window).is_some_and(|b| b[0] <= m.left && b[1] <= m.top && b[2] >= m.left + m.w && b[3] >= m.top + m.h);
    x.has(window, "_NET_WM_STATE", "_NET_WM_STATE_FULLSCREEN") || whole() && !x.has(window, "_NET_WM_STATE", "_NET_WM_STATE_MAXIMIZED_VERT")
}
/// Nama program aplikasi yang memenuhi layar ini, juga saat pengguna sedang memakai layar lain.
pub fn fullscreen(m: &Monitor) -> Option<String> {
    let x = side()?;
    let found = visible(x, m, 1).into_iter().next().filter(|w| covers(x, *w, m))?;
    Some(program_of(x, found).rsplit('/').next().unwrap_or_default().to_lowercase())
}
/// Dua jendela terdepan berdampingan memenuhi lebar layar.
pub fn split(m: &Monitor) -> bool {
    let Some(x) = side() else { return false };
    let all: Vec<[i32; 4]> = visible(x, m, 2).into_iter().filter_map(|w| bounds(x, w)).collect();
    let [mut a, mut b] = all[..] else { return false };
    if a[0] > b[0] {
        std::mem::swap(&mut a, &mut b);
    }
    side_by_side(a, b, m.work)
}

pub fn foreground() -> Handle {
    let Some(x) = side() else { return Handle(0) };
    // Jendela sendiri yang berjenis dock tidak selalu dilaporkan pengelola jendela sebagai yang aktif, walau menerima ketikan.
    let typed = x.conn.get_input_focus().ok().and_then(|c| c.reply().ok()).map_or(0, |r| r.focus);
    let own = typed > 1 && x.number(typed, "_NET_WM_PID") == Some(std::process::id());
    Handle(if own { typed } else { x.number(x.root, "_NET_ACTIVE_WINDOW").unwrap_or(0) } as isize)
}
pub fn activate(window: Handle) {
    if let Some(x) = side().filter(|_| !window.is_invalid()) {
        x.ask(window.0 as u32, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
    }
}
/// Menaruh jendela tepat di bawah jendela lain.
pub fn place_below(window: Handle, above: Handle) {
    if let Some(x) = side().filter(|_| !window.is_invalid() && !above.is_invalid()) {
        x.ask(window.0 as u32, "_NET_RESTACK_WINDOW", [2, above.0 as u32, 1, 0, 0]);
    }
}
/// Kelas jendelanya; desktop dilaporkan dengan nama yang sama seperti di Windows.
pub fn class_of(window: Handle) -> String {
    let Some(x) = side() else { return String::new() };
    if window.is_invalid() || x.has(window.0 as u32, "_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DESKTOP") {
        return "Progman".into();
    }
    x.text(window.0 as u32, "WM_CLASS").split('\0').filter(|t| !t.is_empty()).next_back().unwrap_or_default().to_owned()
}
/// Kabar jendela aktif selalu diterima lewat jendela dasarnya, jadi tidak ada yang perlu dipasang.
pub fn watch_shell(_window: Handle, _on: bool) {}
pub struct ForegroundWatch;
impl ForegroundWatch {
    pub fn start() -> ForegroundWatch {
        ForegroundWatch
    }
}

// ---------------------------------------------------------------- mouse dan tombol

pub fn cursor() -> (i32, i32) {
    side().and_then(Server::pointer).map_or((0, 0), |p| p.0)
}
/// Jendela paling atas di bawah mouse; bingkai buatan pengelola jendela diwakili isinya.
pub fn at_mouse() -> isize {
    let Some(x) = side() else { return 0 };
    let Some((.., top)) = x.pointer() else { return 0 };
    if top == 0 || x.number(top, "_NET_WM_PID").is_some() {
        return top as isize;
    }
    let mut at = top;
    for _ in 0..4 {
        let Some(child) = x.conn.query_pointer(at).ok().and_then(|c| c.reply().ok()).map(|r| r.child).filter(|c| *c != 0) else { break };
        at = child;
        if x.number(at, "_NET_WM_PID").is_some() {
            break;
        }
    }
    at as isize
}
pub fn held(key: VIRTUAL_KEY) -> bool {
    STATE.load(Relaxed) & mask_of(key) != 0
}
/// Tombol sedang ditekan saat ini juga, di jendela mana pun.
pub fn held_now(key: VIRTUAL_KEY) -> bool {
    let Some(x) = side() else { return false };
    match mask_of(key) {
        0 => {
            let Some(down) = x.conn.query_keymap().ok().and_then(|c| c.reply().ok()) else { return false };
            keymap::Keymap::read(x).codes(key).iter().any(|c| down.keys[*c as usize / 8] >> (c % 8) & 1 != 0)
        }
        mask => x.pointer().is_some_and(|p| p.1 & mask != 0),
    }
}
/// Di sini setiap tekanan selalu dikabarkan, jadi tidak ada yang perlu ditanyakan.
pub fn struck(_except: u16) -> bool {
    false
}
/// Salah satu tombol mouse sedang ditekan.
pub fn pressed() -> bool {
    side().and_then(Server::pointer).is_some_and(|p| p.1 & 0x700 != 0)
}
pub fn caps_on() -> bool {
    side().and_then(Server::pointer).is_some_and(|p| p.1 & keymap::CAPS != 0)
}
pub fn bind_key(_window: Handle, id: i32, held: u32, key: u16) -> bool {
    cfg!(test) || desk().is_some_and(|d| d.bind(id, held, key))
}
pub fn free_key(_window: Handle, id: i32) {
    if let Some(d) = desk() {
        d.free(id);
    }
}
/// Mendengar Caps Lock dari semua aplikasi, dan tombol lain bila `all`. Tidak ada yang disimpan atau dicatat.
pub fn hear_keys(_window: Handle, caps: bool, all: bool) {
    if let Some(d) = desk() {
        d.hear(caps, all);
    }
}
pub fn shape_cursor(window: isize, shape: Shape) {
    if let Some(d) = desk().filter(|_| window != 0) {
        d.set_cursor(window as u32, shape);
    }
}
/// Menyembunyikan kursor di atas jendela milik KCG Notch, atau menampilkannya lagi.
pub fn show_cursor(on: bool) {
    use x11rb::protocol::xfixes::ConnectionExt as _;
    if let Some(d) = desk() {
        let _ = if on { d.x.conn.xfixes_show_cursor(d.x.root) } else { d.x.conn.xfixes_hide_cursor(d.x.root) };
        let _ = x11rb::connection::Connection::flush(&d.x.conn);
    }
}
/// Pengguna tidak mematikan animasi di pengaturan desktopnya.
pub fn animates() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cfg!(test) || !crate::win::program::output("gsettings", &["get", "org.gnome.desktop.interface", "enable-animations"]).is_some_and(|t| t.contains("false")))
}
