//! Ikon di bar menu, mulai otomatis, dialog berkas, daya, tema, dan papan klip.
use super::{
    bits, clip,
    sys::{self, ns},
    view::{self, desk},
};
use crate::{
    theme::{Color, rgb},
    win::{
        keys::VIRTUAL_KEY,
        program,
        window::{Handle, Input, TRAY_LEFT, TRAY_RIGHT},
    },
};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    AnyThread, ClassType, MainThreadMarker, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::Bool,
    sel,
};
use objc2_app_kit::*;
use objc2_core_graphics::CGImage;
use objc2_foundation::*;
use objc2_user_notifications::*;
use std::{io::Write, path::PathBuf, sync::mpsc::channel};

/// Argumen saat dijalankan otomatis sesudah masuk.
pub const BY_WINDOWS: &str = "--mulai";

// ---------------------------------------------------------------- bar menu

pub struct Tray(Option<Retained<NSStatusItem>>);
impl Tray {
    pub fn new(_window: Handle) -> Tray {
        Tray(desk().map(|d| {
            autoreleasepool(|_| {
                let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
                if let Some(b) = item.button(d.mtm) {
                    b.setImage(mark().as_deref());
                    b.setToolTip(Some(&ns("HanzDeck")));
                    unsafe {
                        b.setTarget(Some(&d.ear));
                        b.setAction(Some(sel!(clicked:)));
                    }
                    b.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
                }
                // Letak pilihan pengguna diingat menurut nama ini.
                item.setAutosaveName(Some(&ns("HanzDeck")));
                item
            })
        }))
    }
    /// Gambarnya templat, jadi warnanya sudah mengikuti bar menunya dengan sendirinya.
    pub fn paint(&mut self) {}
    pub fn again(&self) {}
    /// Notifikasi macOS, untuk saat notch tidak terlihat.
    pub fn tell(&self, title: &str, text: &str) {
        if cfg!(test) {
            return;
        }
        let (title, text) = (title.to_owned(), text.to_owned());
        // Hanya aplikasi yang dibungkus .app yang dikenal pusat notifikasinya; yang lain langsung dihentikan.
        if NSBundle::mainBundle().bundleIdentifier().is_none() {
            return by_script(&title, &text);
        }
        autoreleasepool(|_| {
            let done = RcBlock::new(move |ok: Bool, problem: *mut NSError| {
                if ok.as_bool() {
                    post(&title, &text);
                } else if !problem.is_null() {
                    // Programnya belum ditandatangani. Kalau pengguna yang menolak, tidak ada galatnya dan keputusannya dihormati.
                    by_script(&title, &text);
                }
            });
            UNUserNotificationCenter::currentNotificationCenter().requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &done);
        });
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        if let Some(i) = &self.0 {
            autoreleasepool(|_| NSStatusBar::systemStatusBar().removeStatusItem(i));
        }
    }
}
/// Ikonnya diklik; dipanggil lewat `Ear`.
pub fn clicked(mtm: MainThreadMarker) {
    let e = NSApplication::sharedApplication(mtm).currentEvent();
    let right = e.is_some_and(|e| e.r#type() == NSEventType::RightMouseUp || e.modifierFlags().contains(NSEventModifierFlags::Control));
    view::hear(Input::Tray(if right { TRAY_RIGHT } else { TRAY_LEFT }));
}
fn post(title: &str, text: &str) {
    autoreleasepool(|_| {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&ns(title));
        content.setBody(&ns(text));
        let one = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSUUID::new().UUIDString(), &content, None);
        UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(&one, None);
    });
}
/// Isinya lewat masukan standar, supaya tidak terlihat di daftar proses.
fn by_script(title: &str, text: &str) {
    let quoted = |t: &str| format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\" & return & \""));
    script(format!("display notification {} with title {}", quoted(text), quoted(title)));
}
/// Menjalankan AppleScript di thread sendiri.
pub fn script(text: String) {
    use std::process::{Command, Stdio};
    std::thread::spawn(move || {
        let Ok(mut run) = Command::new("/usr/bin/osascript").arg("-").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return };
        if let Some(mut to) = run.stdin.take() {
            let _ = to.write_all(text.as_bytes());
        }
        let _ = run.wait();
    });
}

/// Logo HanzDeck dalam satu warna: tujuh ubin bersudut bulat yang membentuk huruf H, sama seperti `Gfx::logo`.
fn tiles(side: usize) -> Vec<u8> {
    let k = side as f32 / 20.0;
    let cover = |x: f32, y: f32| {
        let one = |(column, row): (u8, u8)| {
            // Jarak ke tepi ubinnya; negatif di dalam.
            let far = |v: f32, n: u8| ((v - (f32::from(n) * 7.0 + 3.0) * k).abs() - 1.5 * k).max(0.0);
            0.5 - (far(x, column).hypot(far(y, row)) - 1.5 * k)
        };
        [(0, 0), (0, 1), (0, 2), (1, 1), (2, 0), (2, 1), (2, 2)].into_iter().map(one).fold(0.0, f32::max).min(1.0)
    };
    (0..side * side).flat_map(|i| [0, 0, 0, (cover((i % side) as f32 + 0.5, (i / side) as f32 + 0.5) * 255.0).round() as u8]).collect()
}
fn mark() -> Option<Retained<NSImage>> {
    const SIDE: usize = 64;
    let (image, _) = bits::image((SIDE, SIDE), &tiles(SIDE), true)?;
    let image: &CGImage = &image;
    let made = NSImage::initWithCGImage_size(NSImage::alloc(), image, NSSize::new(16.0, 16.0));
    made.setTemplate(true);
    Some(made)
}

// ---------------------------------------------------------------- mulai otomatis

const LABEL: &str = "hanzdeck.rust";
fn agent() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    Some(PathBuf::from(home).join("Library/LaunchAgents").join(format!("{LABEL}.plist")))
}
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
/// "Interactive" berarti diperlakukan seperti aplikasi yang dibuka pengguna; tanpa itu prosesor dan disknya dibatasi.
fn plist(exe: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{}</string>
		<string>{BY_WINDOWS}</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#,
        escaped(exe)
    )
}
fn own() -> String {
    std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned()
}
pub fn starts() -> bool {
    !cfg!(test) && agent().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|t| t.contains(&format!("<string>{}</string>", escaped(&own()))))
}
/// Berlaku sejak masuk berikutnya. Yang sedang berjalan tidak diapa-apakan.
pub fn set_starts(on: bool) -> bool {
    if cfg!(test) {
        return true;
    }
    let Some(file) = agent() else { return false };
    if !on {
        return std::fs::remove_file(&file).is_ok() || !file.exists();
    }
    file.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&file, plist(&own())).is_ok()
}

// ---------------------------------------------------------------- tema

/// macOS memakai tema terang.
pub fn light() -> bool {
    if cfg!(test) {
        return false;
    }
    autoreleasepool(|_| match sys::main() {
        Some(mtm) => {
            let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
            let now = NSApplication::sharedApplication(mtm).effectiveAppearance();
            now.bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[light, dark])).is_none_or(|n| &*n == light)
        }
        None => NSUserDefaults::standardUserDefaults().stringForKey(&ns("AppleInterfaceStyle")).is_none(),
    })
}
/// Warna aksen pilihan pengguna.
pub fn accent(_light: bool) -> Color {
    let plain = rgb(0x0A84FF);
    if cfg!(test) {
        return plain;
    }
    autoreleasepool(|_| {
        let part = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()).map_or(plain, |c| rgb(part(c.redComponent()) << 16 | part(c.greenComponent()) << 8 | part(c.blueComponent())))
    })
}
/// Hanya bisa lewat System Events; macOS menanyakan izinnya saat pertama kali.
pub fn set_light(on: bool) {
    if !cfg!(test) {
        script(format!("tell application \"System Events\" to tell appearance preferences to set dark mode to {}", !on));
    }
}

// ---------------------------------------------------------------- dialog berkas

/// Yang dicari lewat dialognya.
#[derive(Default)]
struct Wish {
    title: String,
    /// Akhiran berkas yang boleh dipilih; kosong berarti semuanya.
    kinds: Vec<String>,
    folder: String,
    /// Nama yang disarankan; None berarti membuka, bukan menyimpan.
    name: Option<String>,
    folders: bool,
    many: bool,
    /// Alias dipilih sebagai aliasnya, bukan tujuannya.
    aliases: bool,
}
/// Dari "*.png;*.jpg" ke ["png", "jpg"]. Kosong bila salah satunya berarti semua berkas.
fn endings(kinds: &[(&str, &str)]) -> Vec<String> {
    let all: Vec<&str> = kinds.iter().flat_map(|k| k.1.split(';')).map(str::trim).collect();
    if all.iter().any(|p| matches!(*p, "*.*" | "*")) {
        return vec![];
    }
    all.iter().filter_map(|p| p.strip_prefix("*.")).map(str::to_owned).collect()
}
fn panel(w: &Wish, mtm: MainThreadMarker) -> Retained<NSSavePanel> {
    let p = match &w.name {
        Some(name) => {
            let p = NSSavePanel::savePanel(mtm);
            p.setNameFieldStringValue(&ns(name));
            p
        }
        None => {
            let p = NSOpenPanel::openPanel(mtm);
            p.setCanChooseFiles(!w.folders);
            p.setCanChooseDirectories(w.folders);
            p.setAllowsMultipleSelection(w.many);
            p.setResolvesAliases(!w.aliases);
            Retained::into_super(p)
        }
    };
    p.setCanCreateDirectories(true);
    // Judul jendela dialog tidak terlihat lagi sejak macOS 11.
    p.setTitle(Some(&ns(&w.title)));
    p.setMessage(Some(&ns(&w.title)));
    if !w.folder.is_empty() {
        p.setDirectoryURL(Some(&sys::file(&w.folder)));
    }
    if !w.kinds.is_empty() {
        let kinds: Vec<_> = w.kinds.iter().map(|k| ns(k)).collect();
        // Penggantinya memakai jenis berkas, yang tidak ada untuk sebagian akhiran.
        #[allow(deprecated)]
        p.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&kinds)));
    }
    p
}
fn chosen(p: &NSSavePanel) -> Vec<String> {
    match p.downcast_ref::<NSOpenPanel>() {
        Some(o) => o.URLs().iter().filter_map(|u| sys::path(&u)).collect(),
        None => p.URL().iter().filter_map(|u| sys::path(u)).collect(),
    }
}
/// Menunggu sampai pengguna memilih. Dari thread lain dialognya berjalan sendiri, jadi notch tetap hidup.
fn choose(w: Wish) -> Vec<String> {
    if cfg!(test) {
        return vec![];
    }
    if let Some(d) = desk() {
        return autoreleasepool(|_| {
            let p = panel(&w, d.mtm);
            d.activate();
            let all = if p.runModal() == NSModalResponseOK { chosen(&p) } else { vec![] };
            d.rest();
            all
        });
    }
    let (to, answer) = channel();
    DispatchQueue::main().exec_async(move || {
        let Some(d) = desk() else { return };
        autoreleasepool(|_| {
            let p = panel(&w, d.mtm);
            let same = p.clone();
            let done = RcBlock::new(move |r: NSModalResponse| {
                let _ = to.send(if r == NSModalResponseOK { chosen(&same) } else { vec![] });
                if let Some(d) = desk() {
                    d.rest();
                }
            });
            d.activate();
            p.beginWithCompletionHandler(&done);
        });
    });
    answer.recv().unwrap_or_default()
}
fn one(w: Wish) -> Option<String> {
    choose(w).into_iter().next()
}
/// Satu dari tujuh warna aksen Windows, dari terang ke gelap; di sini hanya satu.
pub fn accent_shade(_: usize) -> Color {
    accent(false)
}
pub fn pick_file(owner: Handle, title: &str, kind: (&str, &str)) -> Option<String> {
    pick_kinds(owner, title, &[kind])
}
/// Beberapa jenis berkas sekaligus. Dialog macOS tidak punya pilihan jenis, jadi semuanya terlihat bersama.
pub fn pick_kinds(_owner: Handle, title: &str, kinds: &[(&str, &str)]) -> Option<String> {
    one(Wish { title: title.into(), kinds: endings(kinds), ..Default::default() })
}
/// Seperti `pick_file`, dimulai dari folder ini.
pub fn pick_file_from(_owner: Handle, title: &str, kind: (&str, &str), folder: &str) -> Option<String> {
    one(Wish { title: title.into(), kinds: endings(&[kind]), folder: folder.into(), ..Default::default() })
}
pub fn pick_any(_owner: Handle, title: &str) -> Option<String> {
    one(Wish { title: title.into(), aliases: true, ..Default::default() })
}
pub fn pick_folder(owner: Handle, title: &str) -> Option<String> {
    pick_folder_from(owner, title, "")
}
pub fn pick_folder_from(_owner: Handle, title: &str, folder: &str) -> Option<String> {
    one(Wish { title: title.into(), folder: folder.into(), folders: true, ..Default::default() })
}
pub fn pick_many(_owner: Handle, title: &str, folders: bool) -> Vec<String> {
    choose(Wish { title: title.into(), folders, many: true, ..Default::default() })
}
pub fn save_file(_owner: Handle, title: &str, name: &str, kind: (&str, &str)) -> Option<String> {
    one(Wish { title: title.into(), kinds: endings(&[kind]), name: Some(name.into()), ..Default::default() })
}

// ---------------------------------------------------------------- daya dan lainnya

pub fn open(target: &str) {
    super::apps::open(target, "");
}
/// Tidak ada cara resmi untuk mengunci layar; bila yang ini sudah hilang, layarnya dimatikan dan terkunci menurut pengaturannya.
pub fn lock() {
    if cfg!(test) {
        return;
    }
    unsafe {
        let login = libc::dlopen(c"/System/Library/PrivateFrameworks/login.framework/Versions/Current/login".as_ptr(), libc::RTLD_LAZY);
        let lock = if login.is_null() { login } else { libc::dlsym(login, c"SACLockScreenImmediate".as_ptr()) };
        if !lock.is_null() {
            let lock: extern "C" fn() -> i32 = std::mem::transmute(lock);
            lock();
            return;
        }
    }
    std::thread::spawn(|| program::run("pmset", &["displaysleepnow"]));
}
pub fn sleep() {
    if !cfg!(test) {
        std::thread::spawn(|| program::run("pmset", &["sleepnow"]));
    }
}
/// Permintaan ke loginwindow, sama seperti menu Apple tetapi tanpa bertanya lagi.
fn ask_login(what: &[u8; 4]) {
    if cfg!(test) {
        return;
    }
    let what = u32::from_be_bytes(*what);
    std::thread::spawn(move || {
        autoreleasepool(|_| {
            let to = NSAppleEventDescriptor::descriptorWithBundleIdentifier(&ns("com.apple.loginwindow"));
            let event: Retained<NSAppleEventDescriptor> = unsafe { msg_send![NSAppleEventDescriptor::class(), appleEventWithEventClass: u32::from_be_bytes(*b"aevt"), eventID: what, targetDescriptor: &*to, returnID: -1i16, transactionID: 0i32] };
            let _ = event.sendEventWithOptions_timeout_error(NSAppleEventSendOptions::NoReply, 10.0);
        });
    });
}
pub fn sign_out() {
    ask_login(b"rlgo");
}
pub fn restart() {
    ask_login(b"rest");
}
pub fn shut_down() {
    ask_login(b"shut");
}
/// Satu-satunya yang dipakai, Windows+K, membuka pilihan layar tanpa kabel; padanannya ada di pengaturan layar.
pub fn win_key(key: u16) {
    if key == u16::from(b'K') {
        super::apps::open("ms-settings:display", "");
    }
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
    fn logo_tujuh_ubin() {
        let px = tiles(40);
        let at = |x: usize, y: usize| px[(y * 40 + x) * 4 + 3];
        let tiles: Vec<bool> = (0..9).map(|i| at(6 + i % 3 * 14, 6 + i / 3 * 14) == 255).collect();
        assert_eq!(tiles, [true, false, true, true, true, true, true, false, true]);
        assert!(at(13, 6) == 0 && at(0, 0) < 128, "selanya kosong dan sudutnya membulat");
        assert!(mark().is_some_and(|m| m.isTemplate()));
    }

    #[test]
    fn akhiran_berkas() {
        assert_eq!(endings(&[("Gambar", "*.png;*.jpg"), ("SVG", "*.svg")]), ["png", "jpg", "svg"]);
        assert!(endings(&[("Naskah", "*.txt"), ("Semua", "*.*")]).is_empty() && endings(&[]).is_empty());
    }

    #[test]
    fn berkas_mulai_otomatis() {
        let text = plist("/Applications/A & B.app/Contents/MacOS/hanzdeck");
        assert!(text.contains("<string>/Applications/A &amp; B.app/Contents/MacOS/hanzdeck</string>\n\t\t<string>--mulai</string>"));
        assert!(!starts() && set_starts(true), "tes tidak menulis apa pun");
    }
}
