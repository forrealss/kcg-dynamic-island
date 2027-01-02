//! Layar, jendela aplikasi lain, mouse, dan tombol. Yang dipanggil dari thread lain memakai CoreGraphics atau salinan yang
//! disimpan thread utama.
pub use super::view::Pace;
use super::{
    hotkeys, keymap, sys,
    view::{self, Desk, desk},
};
use crate::win::{
    keys::*,
    window::{Handle, Monitor, Shape, side_by_side},
};
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_app_kit::*;
use objc2_core_foundation::{CFRetained, CFString, CFUUID};
use objc2_core_graphics::*;
use objc2_foundation::*;
use std::{
    ptr::NonNull,
    sync::Mutex,
    time::{Duration, Instant},
};

pub fn wake(_window: isize) {
    view::wake();
}

// ---------------------------------------------------------------- layar

static SCREENS: Mutex<Option<(Instant, Vec<Monitor>)>> = Mutex::new(None);

/// Susunan layarnya berubah, jadi dibaca ulang.
pub fn forget() {
    if let Ok(mut s) = SCREENS.lock() {
        *s = None;
    }
}
/// Semua layar, yang utama lebih dulu. Hanya thread utama yang membacanya dari AppKit; thread lain memakai salinannya.
pub fn monitors() -> Vec<Monitor> {
    let known = SCREENS.lock().ok().and_then(|s| s.clone());
    let fresh = known.as_ref().is_some_and(|s| s.0.elapsed() < Duration::from_secs(2));
    let all = match (sys::main(), known) {
        (Some(mtm), _) if !fresh => autoreleasepool(|_| read(mtm)),
        (_, Some(s)) => return s.1,
        _ => vec![],
    };
    if all.is_empty() {
        return vec![Monitor { device: "layar".into(), primary: true, left: 0, top: 0, w: 1920, h: 1080, work: (0, 0, 1920, 1080), dpi: 1.0, hz: 60, roof: 0 }];
    }
    if let Ok(mut s) = SCREENS.lock() {
        *s = Some((Instant::now(), all.clone()));
    }
    all
}
fn read(mtm: MainThreadMarker) -> Vec<Monitor> {
    let screens = NSScreen::screens(mtm);
    let Some(first) = screens.iter().next() else { return vec![] };
    let k = screens.iter().map(|s| s.backingScaleFactor()).fold(1.0, f64::max);
    let tall = first.frame().size.height;
    view::measure(k, tall);
    let modern = objc2::available!(macos = 12.0);
    let mut all = vec![];
    for s in screens.iter() {
        let id = display(&s);
        let (left, top, w, h) = view::inner(s.frame(), k, tall);
        let (l, t, wide, high) = view::inner(s.visibleFrame(), k, tall);
        // Takik kamera ada di tengah bar menu; notch-nya menempel di tepi layar supaya menyatu dengannya.
        let notched = modern && s.safeAreaInsets().top > 0.0;
        let hz = if modern { s.maximumFramesPerSecond() as u32 } else { rate(id) };
        all.push(Monitor {
            device: name(id),
            primary: all.is_empty(),
            left,
            top,
            w,
            h,
            work: (l, t, l + wide, t + high),
            dpi: k as f32,
            hz: if (24..=500).contains(&hz) { hz } else { 60 },
            roof: if notched { top } else { t.clamp(top, top + h / 8) },
        });
    }
    all
}
/// Nomor layarnya di CoreGraphics.
pub fn display(s: &NSScreen) -> CGDirectDisplayID {
    s.deviceDescription().objectForKey(&sys::ns("NSScreenNumber")).and_then(|n| n.downcast::<NSNumber>().ok()).map_or(0, |n| n.unsignedIntValue())
}
fn rate(id: CGDirectDisplayID) -> u32 {
    CGDisplayCopyDisplayMode(id).map_or(0, |m| CGDisplayMode::refresh_rate(Some(&m)).round() as u32)
}
/// Pengenal yang tetap sama setelah layarnya dilepas dan dipasang lagi; nomornya tidak.
pub fn name(id: CGDirectDisplayID) -> String {
    #[link(name = "ColorSync", kind = "framework")]
    unsafe extern "C" {
        fn CGDisplayCreateUUIDFromDisplayID(display: CGDirectDisplayID) -> Option<NonNull<CFUUID>>;
    }
    let uuid = unsafe { CGDisplayCreateUUIDFromDisplayID(id).map(|u| CFRetained::from_raw(u)) };
    uuid.and_then(|u| CFUUID::new_string(None, Some(&u))).map_or_else(|| format!("layar-{id}"), |t| t.to_string())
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

/// Jendela yang terlihat di layar.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub id: isize,
    pub pid: i32,
    /// Lapisannya; 0 untuk jendela biasa, 24 untuk bar menu.
    pub layer: i64,
    /// Kiri, atas, kanan, bawah dalam piksel.
    pub at: [i32; 4],
}
static WINDOWS: Mutex<Option<(Instant, Vec<Seen>)>> = Mutex::new(None);

/// Daftarnya dibaca lagi saat berikutnya dibutuhkan.
pub fn forget_windows() {
    if let Ok(mut w) = WINDOWS.lock() {
        *w = None;
    }
}
/// Semua jendela yang terlihat, yang terdepan lebih dulu. Letak dan pemiliknya boleh dibaca tanpa izin perekaman layar.
pub fn seen() -> Vec<Seen> {
    if cfg!(test) {
        return vec![];
    }
    if let Some((_, all)) = WINDOWS.lock().ok().and_then(|w| w.clone()).filter(|w| w.0.elapsed() < Duration::from_millis(200)) {
        return all;
    }
    let all = autoreleasepool(|_| listed(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements, 0));
    if let Ok(mut w) = WINDOWS.lock() {
        *w = Some((Instant::now(), all.clone()));
    }
    all
}
/// Jendela ini, juga yang sedang tidak terlihat.
pub fn one(window: isize) -> Option<Seen> {
    if cfg!(test) || window <= 0 {
        return None;
    }
    autoreleasepool(|_| listed(CGWindowListOption::OptionIncludingWindow, window as u32)).into_iter().find(|w| w.id == window)
}

type Record = NSDictionary<NSString, AnyObject>;
fn number(d: &Record, key: &CFString) -> Option<f64> {
    // CFString dan NSString adalah objek yang sama, begitu juga kamus dan deretannya.
    let key: &NSString = key.as_ref();
    d.objectForKey(key)?.downcast::<NSNumber>().ok().map(|n| n.doubleValue())
}
fn listed(what: CGWindowListOption, window: u32) -> Vec<Seen> {
    let Some(all) = CGWindowListCopyWindowInfo(what, window) else { return vec![] };
    let all: Retained<NSArray<Record>> = unsafe { Retained::cast_unchecked(Retained::<objc2_core_foundation::CFArray>::from(all)) };
    let k = view::scale();
    let one = |w: &Record| unsafe {
        if number(w, kCGWindowAlpha).is_some_and(|a| a <= 0.0) {
            return None;
        }
        let key: &NSString = kCGWindowBounds.as_ref();
        let bounds: Retained<Record> = Retained::cast_unchecked(w.objectForKey(key)?);
        let side = |name: &'static str| number(&bounds, &CFString::from_static_str(name)).map(|v| v * k);
        let (x, y, wide, high) = (side("X")?, side("Y")?, side("Width")?, side("Height")?);
        let at = [x, y, x + wide, y + high].map(|v| v.round() as i32);
        Some(Seen { id: number(w, kCGWindowNumber)? as isize, pid: number(w, kCGWindowOwnerPID)? as i32, layer: number(w, kCGWindowLayer)? as i64, at })
    };
    all.iter().filter_map(|w| one(&w)).collect()
}

const MENU_BAR: i64 = 24;
/// Jendela biasa milik aplikasi lain di layar ini, yang terdepan lebih dulu.
fn ordinary<'a>(all: &'a [Seen], m: &'a Monitor, own: i32) -> impl Iterator<Item = &'a Seen> {
    let on = |a: &[i32; 4]| a[0] < m.left + m.w && a[2] > m.left && a[1] < m.top + m.h && a[3] > m.top;
    // Jendela yang sangat kecil biasanya milik pembantu yang tidak terlihat.
    all.iter().filter(move |w| w.layer == 0 && w.pid != own && on(&w.at) && w.at[2] - w.at[0] > 40 && w.at[3] - w.at[1] > 40)
}
/// Jendela terdepan di layar ini bila memenuhinya. Di Mac bertakik, aplikasi satu layar penuh mulai di bawah takiknya, sama
/// seperti jendela yang hanya dibesarkan; bedanya, bar menunya ikut hilang.
fn covering<'a>(all: &'a [Seen], m: &'a Monitor, own: i32) -> Option<&'a Seen> {
    let bar = all.iter().any(|w| w.layer == MENU_BAR && w.at[0] < m.left + m.w && w.at[2] > m.left && w.at[1] < m.top + m.h / 8 && w.at[3] > m.top);
    let roof = if bar { m.top } else { m.top + m.h / 16 };
    ordinary(all, m, own).next().filter(|w| w.at[0] <= m.left && w.at[1] <= roof && w.at[2] >= m.left + m.w && w.at[3] >= m.top + m.h)
}
pub fn program_path(pid: i32) -> String {
    let mut path = vec![0u8; 4096];
    let n = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    String::from_utf8_lossy(&path[..n.max(0) as usize]).into_owned()
}
/// Nama program untuk pengaturan layar penuh, yang mengenal peramban menurut nama programnya di Windows.
fn known(path: &str) -> String {
    let path = path.to_lowercase();
    match path.rsplit('/').next().unwrap_or_default() {
        "google chrome" => "chrome",
        "microsoft edge" => "msedge",
        "brave browser" => "brave",
        // Tidak ada di daftar itu; yang penting diperlakukan sebagai peramban.
        "safari" | "orion" => "firefox",
        name => name,
    }
    .to_owned()
}
fn me() -> i32 {
    std::process::id() as i32
}
/// Nama program aplikasi yang memenuhi layar ini, juga saat pengguna sedang memakai layar lain.
pub fn fullscreen(m: &Monitor) -> Option<String> {
    covering(&seen(), m, me()).map(|w| known(&program_path(w.pid)))
}
/// Dua jendela terdepan berdampingan memenuhi lebar layar.
pub fn split(m: &Monitor) -> bool {
    let all = seen();
    let two: Vec<[i32; 4]> = ordinary(&all, m, me()).take(2).map(|w| w.at).collect();
    let [mut a, mut b] = two[..] else { return false };
    if a[0] > b[0] {
        std::mem::swap(&mut a, &mut b);
    }
    side_by_side(a, b, m.work)
}

/// Yang menerima ketikan: jendela sendiri menurut nomornya, atau aplikasi lain sebagai nomor prosesnya yang dibuat negatif.
/// Jendela aplikasi lain tidak bisa diaktifkan satu per satu tanpa izin Aksesibilitas.
pub fn foreground() -> Handle {
    let Some(d) = desk() else { return Handle(-(view::before() as isize)) };
    autoreleasepool(|_| {
        let app = || NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |a| a.processIdentifier());
        Handle(d.key().unwrap_or_else(|| -(app().max(0) as isize)))
    })
}
pub fn activate(window: Handle) {
    let Some(d) = desk().filter(|_| !window.is_invalid()) else { return };
    autoreleasepool(|_| match d.window(window.0) {
        Some(w) => w.makeKeyAndOrderFront(None),
        None => activate_app(&d, if window.0 < 0 { -window.0 as i32 } else { one(window.0).map_or(0, |w| w.pid) }),
    });
}
/// Mengembalikan fokus ke aplikasi ini.
pub fn activate_app(d: &Desk, pid: i32) {
    // Notch menerima ketikan tanpa mengaktifkan KCG Notch, jadi aplikasinya sering kali memang masih aktif.
    if d.key().is_some() && !d.app.isActive() {
        d.let_go();
    }
    let front = NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier());
    if pid <= 0 || pid == me() || front == Some(pid) {
        return;
    }
    let Some(to) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else { return };
    if objc2::available!(macos = 14.0) {
        // Sejak macOS 14 yang aktif harus mempersilakan lebih dulu.
        d.app.yieldActivationToApplication(&to);
        to.activateFromApplication_options(&NSRunningApplication::currentApplication(), NSApplicationActivationOptions::empty());
    } else {
        #[allow(deprecated)]
        to.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps);
    }
}
/// Menaruh jendela sendiri tepat di bawah jendela lain.
pub fn place_below(window: Handle, above: Handle) {
    if let Some(w) = desk().filter(|_| above.0 > 0).and_then(|d| d.window(window.0)) {
        w.orderWindow_relativeTo(NSWindowOrderingMode::Below, above.0);
    }
}
pub fn class_of(window: Handle) -> String {
    super::appwindows::class_of(window.0)
}
/// Kabar aplikasi yang aktif selalu didengarkan sejak awal, jadi tidak ada yang perlu dipasang.
pub fn watch_shell(_window: Handle, _on: bool) {}
pub struct ForegroundWatch;
impl ForegroundWatch {
    pub fn start() -> ForegroundWatch {
        ForegroundWatch
    }
}

// ---------------------------------------------------------------- mouse dan tombol

const NOW: CGEventSourceStateID = CGEventSourceStateID::CombinedSessionState;

/// Letak mouse dalam piksel; (0, 0) di sudut kiri atas layar utama, sama seperti CoreGraphics.
pub fn cursor() -> (i32, i32) {
    if cfg!(test) {
        return (0, 0);
    }
    let (p, k) = (CGEvent::location(CGEvent::new(None).as_deref()), view::scale());
    ((p.x * k).floor() as i32, (p.y * k).floor() as i32)
}
/// Jendela paling atas di bawah mouse, menurut aturan yang sama dengan klik: bagian yang kosong dilewati.
pub fn at_mouse() -> isize {
    let Some(d) = desk() else { return 0 };
    autoreleasepool(|_| {
        let top = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(NSEvent::mouseLocation(), 0, d.mtm);
        if view::is_own(top) { top } else { d.pointed().unwrap_or(top) }
    })
}
pub fn held(key: VIRTUAL_KEY) -> bool {
    keymap::flags(key).map_or_else(|| held_now(key), |f| f.intersects(view::flags()))
}
/// Tombol sedang ditekan saat ini juga, di aplikasi mana pun.
pub fn held_now(key: VIRTUAL_KEY) -> bool {
    if cfg!(test) {
        return false;
    }
    let button = match key {
        VK_LBUTTON => Some(CGMouseButton::Left),
        VK_RBUTTON => Some(CGMouseButton::Right),
        VK_MBUTTON => Some(CGMouseButton::Center),
        _ => None,
    };
    match (button, keymap::flags(key)) {
        (Some(b), _) => CGEventSource::button_state(NOW, b),
        (_, Some(f)) => f.intersects(CGEventSource::flags_state(NOW)),
        _ => keymap::code(key).is_some_and(|c| CGEventSource::key_state(NOW, c)),
    }
}
/// Di sini setiap tekanan selalu dikabarkan, jadi tidak ada yang perlu ditanyakan.
pub fn struck(_except: u16) -> bool {
    false
}
/// Salah satu tombol mouse sedang ditekan.
pub fn pressed() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(held_now)
}
pub fn caps_on() -> bool {
    !cfg!(test) && CGEventSource::flags_state(NOW).contains(CGEventFlags::MaskAlphaShift)
}
/// `held` memakai angka Windows: 1 Option, 2 Control, 4 Shift, 8 Command.
pub fn bind_key(_window: Handle, id: i32, held: u32, key: u16) -> bool {
    cfg!(test) || hotkeys::bind(id, held, key)
}
pub fn free_key(_window: Handle, id: i32) {
    hotkeys::free(id);
}
/// Mendengar Caps Lock dari semua aplikasi. Tombol lain tidak pernah didengarkan: pratinjau dengan Spasi dan Menu Mulai yang
/// membutuhkannya tidak ada di macOS.
pub fn hear_keys(_window: Handle, caps: bool, _all: bool) {
    if let Some(d) = desk() {
        autoreleasepool(|_| d.hear_caps(caps));
    }
}
pub fn shape_cursor(window: isize, shape: Shape) {
    if let Some(c) = desk().and_then(|d| d.canvas(window)) {
        autoreleasepool(|_| c.set_shape(shape));
    }
}
/// Menyembunyikan kursor, atau menampilkannya lagi.
pub fn show_cursor(on: bool) {
    if !cfg!(test) {
        let _ = if on { CGDisplayShowCursor(CGMainDisplayID()) } else { CGDisplayHideCursor(CGMainDisplayID()) };
    }
}
/// Pengguna tidak meminta gerakan dikurangi di pengaturan Aksesibilitas.
pub fn animates() -> bool {
    cfg!(test) || !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Monitor {
        Monitor { device: "a".into(), primary: true, left: 0, top: 0, w: 3024, h: 1964, work: (0, 74, 3024, 1964), dpi: 2.0, hz: 120, roof: 0 }
    }
    fn win(id: isize, pid: i32, layer: i64, at: [i32; 4]) -> Seen {
        Seen { id, pid, layer, at }
    }

    #[test]
    fn layar_penuh_tanpa_bar_menu() {
        let m = screen();
        let (bar, big) = (win(1, 90, MENU_BAR, [0, 0, 3024, 74]), win(2, 7, 0, [0, 74, 3024, 1964]));
        assert!(covering(&[bar.clone(), big.clone()], &m, 5).is_none(), "jendela yang dibesarkan selagi Dock bersembunyi");
        assert_eq!(covering(&[big], &m, 5).map(|w| w.pid), Some(7), "di bawah takiknya");
        let whole = win(3, 8, 0, [0, 0, 3024, 1964]);
        assert_eq!(covering(&[bar, whole.clone()], &m, 5).map(|w| w.pid), Some(8), "permainan yang menutupi bar menu");
        assert!(covering(&[whole.clone()], &m, 8).is_none(), "jendela sendiri");
        assert!(covering(&[win(4, 9, 0, [200, 200, 900, 900]), whole.clone()], &m, 5).is_none(), "ada jendela lain di depannya");
        assert!(covering(&[win(4, 9, 0, [3024, 0, 6000, 1900]), whole], &m, 5).is_some(), "jendela di layar sebelah");
    }

    #[test]
    fn nama_program_layar_penuh() {
        assert_eq!((known("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"), known("/Applications/IINA.app/Contents/MacOS/IINA")), ("chrome".into(), "iina".into()));
        assert!(program_path(0).is_empty() && known("").is_empty());
    }
}
