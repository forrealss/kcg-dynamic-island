//! Hal yang ditanyakan sesekali: lama diam, layar yang harus tetap menyala, dan lokasi perangkat.
use super::{
    bus::{self, Look, Props, Session, System},
    desktop, x11,
};
use crate::{
    clock::unix_ms,
    gfx::{Error, Result},
};
use std::{
    sync::Mutex,
    thread::sleep,
    time::{Duration, Instant},
};
use x11rb::protocol::screensaver::ConnectionExt as _;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

/// Lama sejak mouse atau keyboard terakhir disentuh, dalam milidetik.
pub fn idle() -> u32 {
    if cfg!(test) {
        return 0;
    }
    // Server X11 di dalam Wayland tidak tahu apa yang disentuh di aplikasi lain.
    if x11::on_wayland() {
        return by_desktop().unwrap_or(0);
    }
    x11::side().and_then(|x| x.conn.screensaver_query_info(x.root).ok()?.reply().ok()).map_or(0, |r| r.ms_since_user_input)
}
fn by_desktop() -> Option<u32> {
    if desktop::now() == desktop::Gnome {
        return bus::ask::<u64, _>(Session, "org.gnome.Mutter.IdleMonitor", "/org/gnome/Mutter/IdleMonitor/Core", "org.gnome.Mutter.IdleMonitor", "GetIdletime", &()).map(|n| n.min(u64::from(u32::MAX)) as u32);
    }
    // Sebagian desktop lain mencatatnya di logind setelah cukup lama didiamkan.
    let s: Props = bus::props(System, "org.freedesktop.login1", "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session")?;
    let since = s.number("IdleSinceHint").filter(|t| s.yes("IdleHint") && *t > 0.0)?;
    Some((unix_ms() as f64 - since / 1000.0).clamp(0.0, f64::from(u32::MAX)) as u32)
}

/// Ada aplikasi yang meminta layar tetap menyala, misalnya pemutar video atau presentasi.
pub fn screen_in_use() -> bool {
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    // Ditanyakan setiap detik, padahal jawabannya baru berarti setelah komputernya lama didiamkan.
    if cfg!(test) || idle() < 90_000 {
        return false;
    }
    let Ok(mut last) = LAST.lock() else { return false };
    if let Some((_, on)) = last.filter(|l| l.0.elapsed() < Duration::from_secs(10)) {
        return on;
    }
    let on = inhibited();
    *last = Some((Instant::now(), on));
    on
}
fn inhibited() -> bool {
    const POLICY: &str = "org.kde.Solid.PowerManagement.PolicyAgent";
    let here = |name: &str| bus::has(Session, name);
    let gnome = || here("org.gnome.SessionManager") && bus::ask(Session, "org.gnome.SessionManager", "/org/gnome/SessionManager", "org.gnome.SessionManager", "IsInhibited", &8u32) == Some(true);
    let kde = || here(POLICY) && bus::ask(Session, POLICY, "/org/kde/Solid/PowerManagement/PolicyAgent", POLICY, "HasInhibition", &4u32) == Some(true);
    let others = || here("org.freedesktop.PowerManagement") && bus::ask(Session, "org.freedesktop.PowerManagement", "/org/freedesktop/PowerManagement/Inhibit", "org.freedesktop.PowerManagement.Inhibit", "HasInhibit", &()) == Some(true);
    let system = || bus::prop(System, "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "BlockInhibited").and_then(|v| bus::text(&v)).is_some_and(|t| t.split(':').any(|w| w == "idle"));
    gnome() || kde() || others() || system()
}

/// Jenis kolom di aplikasi lain tidak terbaca di sini.
pub struct Passwords;
impl Passwords {
    pub fn new() -> Result<Passwords> {
        Err(Error)
    }
    pub fn typing(&self) -> bool {
        false
    }
}

/// Lokasi perangkat bila diizinkan: lintang, bujur, dan ketinggian. Lewat GeoClue; izinnya ditanyakan desktopnya.
pub fn location() -> Option<(f64, f64, f64)> {
    const SERVICE: &str = "org.freedesktop.GeoClue2";
    const CLIENT: &str = "org.freedesktop.GeoClue2.Client";
    // Pengguna bisa lama menjawab, dan semua panggilannya harus dari sambungan yang sama.
    let c = bus::open(System, 45)?;
    let client: OwnedObjectPath = bus::take(&bus::call(&c, SERVICE, "/org/freedesktop/GeoClue2/Manager", "org.freedesktop.GeoClue2.Manager", "GetClient", &())?)?;
    let set = |name: &str, v: Value| bus::call(&c, SERVICE, &client, bus::PROPERTIES, "Set", &(CLIENT, name, v));
    set("DesktopId", Value::from("kcgnotch-rust"));
    // Setingkat kota sudah cukup untuk cuaca dan waktu ibadah.
    set("RequestedAccuracyLevel", Value::from(4u32));
    bus::call(&c, SERVICE, &client, CLIENT, "Start", &())?;
    let get = |path: &str, face: &str, name: &str| bus::take::<OwnedValue>(&bus::call(&c, SERVICE, path, bus::PROPERTIES, "Get", &(face, name))?);
    let number = |path: &str, name: &str| get(path, "org.freedesktop.GeoClue2.Location", name).and_then(|v| bus::number(&v));
    let mut found = None;
    for _ in 0..40 {
        sleep(Duration::from_millis(500));
        let Some(place) = get(&client, CLIENT, "Location").and_then(|v| bus::text(&v)).filter(|p| p != "/") else { continue };
        found = number(&place, "Latitude").zip(number(&place, "Longitude")).map(|(lat, lon)| (lat, lon, number(&place, "Altitude").filter(|h| *h > 0.0).unwrap_or(0.0)));
        break;
    }
    bus::call(&c, SERVICE, &client, CLIENT, "Stop", &());
    found
}
