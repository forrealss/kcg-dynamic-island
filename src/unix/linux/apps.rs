//! Aplikasi yang terpasang, dan cara membuka apa saja.
use super::{
    ask::{self, Mark},
    bus::{self, Session},
    desktop::{self, Cinnamon, Gnome, Kde, Mate, Xfce},
    entries, places, tools,
};
use crate::{core::search::fold, lang::f, win::program::find};
pub use crate::shared::apps::*;
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Read,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::Path,
    time::{Duration, Instant},
};
use zbus::zvariant::Value;

/// Awalan alamat aplikasi, lalu nama berkas .desktop-nya. Sama dengan di Windows, karena pencocokan jendela, isi Dock, dan tata letak
/// yang dibagikan mengenali aplikasi dari awalan ini.
pub const FOLDER: &str = crate::core::docking::FOLDER;
/// Awalan versi C#, yang bisa datang dari cadangannya.
const OLD: &str = "app:";

/// Nomor aplikasi di dalam alamat ini, misalnya "firefox.desktop".
pub(super) fn id_of(target: &str) -> Option<&str> {
    let known = target.get(..FOLDER.len()).is_some_and(|t| t.eq_ignore_ascii_case(FOLDER));
    if known { target.get(FOLDER.len()..) } else { target.strip_prefix(OLD) }
}

/// Membaca semuanya menurut namanya; dipanggil dari thread sendiri.
pub fn read() -> Vec<Installed> {
    let shown = entries::all();
    let mut all: Vec<Installed> = shown.values().filter(|e| !e.hidden && !e.exec.is_empty()).map(|e| Installed { name: e.name.clone(), target: format!("{FOLDER}{}", entries::public(&e.id)), path: e.program() }).collect();
    all.sort_by_cached_key(|a| fold(&a.name));
    all
}

/// Membuka aplikasi, folder, berkas, atau alamat, tanpa menahan pemanggilnya. Yang tidak bisa dibuka dijelaskan ke pengguna.
pub fn open(target: &str, arguments: &str) {
    open_or(target, arguments, || {});
}
/// Seperti `open`; `failed` dijalankan di thread latar bila tidak bisa dibuka.
pub fn open_or(target: &str, arguments: &str, failed: impl FnOnce() + Send + 'static) {
    let (target, arguments) = (target.to_owned(), arguments.to_owned());
    std::thread::spawn(move || {
        if cfg!(test) {
            return failed();
        }
        if let Err(why) = attempt(&target, &arguments) {
            failed();
            let name = id_of(&target).unwrap_or(&target);
            let text = f("Tidak bisa membuka {0}.", &[&name]);
            ask::tell(0, &if why.is_empty() { text } else { format!("{text}\n{why}") }, Mark::Warning);
        }
    });
}
/// Membuka berkas dengan aplikasi tertentu. Salah bila aplikasinya tidak menerimanya.
pub fn open_files(id: &str, files: &[String]) -> bool {
    let Some(e) = entries::find(id) else { return false };
    match e.takes() {
        0 => false,
        1 => files.iter().fold(true, |all, f| e.launch(std::slice::from_ref(f), &[]).is_ok() && all),
        _ => e.launch(files, &[]).is_ok(),
    }
}

type Done = Result<(), String>;

fn attempt(target: &str, arguments: &str) -> Done {
    let more = entries::split(arguments);
    if let Some(id) = id_of(target) {
        return entries::find(id).ok_or_else(String::new)?.launch(&[], &more);
    }
    if let Some(page) = target.strip_prefix("ms-settings:") {
        return settings(page);
    }
    // Program Windows yang disebut kode bersama, dan padanannya di tiap desktop.
    match target {
        "explorer.exe" => return reveal(arguments),
        "calc.exe" => return first(&["gnome-calculator", "kcalc", "mate-calc", "galculator", "qalculate-gtk", "qalculate-qt", "xcalc"]),
        "taskmgr.exe" => return first(&["gnome-system-monitor", "plasma-systemmonitor", "resources", "missioncenter", "xfce4-taskmanager", "mate-system-monitor", "ksysguard", "lxtask"]),
        "wt.exe" => return entries::terminal().ok_or_else(String::new).and_then(|t| entries::start(&t[0], &[], None)),
        _ => {}
    }
    if target == places::RECYCLE_BIN {
        return address(if desktop::now() == Kde { "trash:/" } else { target });
    }
    let path = Path::new(target);
    if target.ends_with(".desktop")
        && let Some(e) = entries::read(path)
    {
        return e.launch(&[], &more);
    }
    if is_program(path) || !more.is_empty() && (path.is_file() || find(target).is_some()) {
        return entries::start(target, &more, path.parent().filter(|_| target.contains('/')));
    }
    if path.exists() || is_address(target) {
        return address(target);
    }
    if find(target).is_some() && !target.contains('/') { entries::start(target, &more, None) } else { Err(String::new()) }
}
/// Berkas program, bukan naskah: naskah yang dibuka dari hasil pencarian lebih aman tampil di penyunting daripada langsung berjalan.
fn is_program(path: &Path) -> bool {
    let mut head = [0u8; 4];
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) && File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && head == *b"\x7fELF"
}
/// Punya skema seperti https: atau mailto:.
fn is_address(target: &str) -> bool {
    target.split_once(':').is_some_and(|(s, _)| s.len() > 1 && s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b)))
}
fn first(names: &[&str]) -> Done {
    entries::start(tools::first(names).ok_or_else(|| names[0].to_owned())?, &[], None)
}

/// Membuka berkas atau alamat dengan aplikasi pilihan pengguna di desktopnya.
fn address(target: &str) -> Done {
    let Some(name) = tools::first(&["xdg-open", "gio", "kde-open", "kde-open5", "exo-open"]) else {
        let none: HashMap<&str, Value> = HashMap::new();
        let sent = is_address(target) && bus::send(Session, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.OpenURI", "OpenURI", &("", target, none));
        return if sent { Ok(()) } else { Err("xdg-open".into()) };
    };
    let Some(mut c) = tools::plain(name) else { return Err(name.into()) };
    if name == "gio" {
        c.arg("open");
    }
    // Di sesi sendiri, supaya yang dibuka tetap berjalan setelah KCG Notch ditutup.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let start = Instant::now();
    let good = c.arg(target).status().map_err(|e| e.to_string())?.success();
    // Di sebagian desktop pembukanya baru selesai saat aplikasinya ditutup, jadi hasil yang lama datang bukan kegagalan membuka.
    if good || start.elapsed() > Duration::from_secs(4) { Ok(()) } else { Err(String::new()) }
}

/// Menyorot berkasnya di pengelola berkas; tanpa berkas berarti folder pengguna. Bentuk argumennya sama dengan explorer.exe.
fn reveal(arguments: &str) -> Done {
    let path = arguments.trim().trim_start_matches("/select,").trim_matches('"');
    if path.is_empty() {
        let home = entries::home().to_string_lossy().into_owned();
        return entries::file_manager().map(|e| e.launch(std::slice::from_ref(&home), &[])).filter(Result::is_ok).unwrap_or_else(|| address(&home));
    }
    let shown = Path::new(path).exists() && bus::send(Session, "org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1", "ShowItems", &(vec![tools::uri(path)], ""));
    let folder = || Path::new(path).parent().filter(|p| p.is_dir()).map(|p| p.to_string_lossy().into_owned());
    if shown { Ok(()) } else { address(&folder().ok_or_else(String::new)?) }
}

/// Halaman pengaturan desktopnya yang paling dekat dengan halaman Windows ini.
fn settings(page: &str) -> Done {
    // GNOME, KDE, Cinnamon, lalu program tersendiri untuk desktop lain.
    let (gnome, kde, cinnamon, alone): (&str, &str, &str, &[&str]) = match page {
        "network-wifi" => ("wifi", "kcm_networkmanagement", "network", &["nm-connection-editor"]),
        "network" | "network-status" => ("network", "kcm_networkmanagement", "network", &["nm-connection-editor"]),
        "bluetooth" => ("bluetooth", "kcm_bluetooth", "bluetooth", &["blueman-manager", "blueberry"]),
        "sound" => ("sound", "kcm_pulseaudio", "sound", &["mate-volume-control", "pavucontrol", "pavucontrol-qt"]),
        "display" => ("display", "kcm_kscreen", "display", &["xfce4-display-settings", "mate-display-properties", "arandr", "wdisplays"]),
        "nightlight" => ("display", "kcm_nightlight", "nightlight", &["xfce4-display-settings", "mate-display-properties", "arandr", "wdisplays"]),
        "personalization-background" => ("background", "kcm_wallpaper", "backgrounds", &["xfdesktop-settings", "mate-appearance-properties", "nitrogen", "waypaper"]),
        "notifications" | "privacy-notifications" => ("notifications", "kcm_notifications", "notifications", &["xfce4-notifyd-config", "mate-notification-properties"]),
        "powersleep" | "batterysaver" => ("power", "kcm_powerdevilprofilesconfig", "power", &["xfce4-power-manager-settings", "mate-power-preferences"]),
        "regionlanguage" => ("keyboard", "kcm_keyboard", "keyboard", &["xfce4-keyboard-settings", "mate-keyboard-properties"]),
        "dateandtime" => ("datetime", "kcm_clock", "calendar", &["xfce4-time-settings", "time-admin"]),
        "yourinfo" => ("user-accounts", "kcm_users", "user", &["users-admin", "mugshot"]),
        "privacy-webcam" => ("camera", "", "", &[]),
        "privacy-location" => ("privacy", "", "", &[]),
        "appsfeatures" => return first(&["gnome-software", "snap-store", "plasma-discover", "mintinstall", "pamac-manager", "io.elementary.appcenter", "synaptic"]),
        _ => ("", "", "", &[]),
    };
    let (program, page) = match desktop::now() {
        Gnome => ("gnome-control-center", gnome),
        Kde => (if find("systemsettings").is_some() { "systemsettings" } else { "systemsettings5" }, kde),
        Cinnamon => ("cinnamon-settings", cinnamon),
        Xfce => ("xfce4-settings-manager", ""),
        Mate => ("mate-control-center", ""),
        desktop::Other => ("", ""),
    };
    if page.is_empty()
        && let Some(own) = tools::first(alone)
    {
        return entries::start(own, &[], None);
    }
    if !program.is_empty() && find(program).is_some() {
        return entries::start(program, &if page.is_empty() { vec![] } else { vec![page.to_owned()] }, None);
    }
    first(&["gnome-control-center", "systemsettings", "cinnamon-settings", "xfce4-settings-manager", "mate-control-center", "lxqt-config"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alamat_dikenali_menurut_bentuknya() {
        assert_eq!([id_of(r"SHELL:AppsFolder\firefox.desktop"), id_of("app:a.desktop"), id_of("/usr/bin/a")], [Some("firefox.desktop"), Some("a.desktop"), None]);
        assert!(is_address("https://contoh.id") && is_address("mailto:a@b.id") && is_address("trash:///"));
        assert!(!is_address("/home/a:b") && !is_address(r"C:\a.txt") && !is_address("nama program") && !is_address("ada spasi:x"));
    }
}
