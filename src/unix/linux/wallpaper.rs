//! Wallpaper desktopnya: GNOME, KDE Plasma, Xfce, Cinnamon, dan MATE. Hanya Plasma dan Xfce yang bisa berbeda di tiap layar.
use super::{
    bus::{self, Session},
    desktop::{self, Cinnamon, Kde, Mate, Xfce},
    scheme, tools,
    window::monitors,
};
use crate::{
    clock,
    gfx::{Error, Result},
    theme::{Color, rgb},
};
pub use crate::shared::wallpaper::*;
use serde_json::Value as Json;
use std::{
    fs,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread::spawn,
    time::{Duration, Instant},
};

/// Gambar tiap layar menurut nama perangkatnya. `moving` berarti gambarnya berganti menurut jam, jadi perlu dibaca lagi.
#[derive(Clone)]
struct Kept {
    at: Instant,
    paths: Vec<(String, String)>,
    moving: bool,
}
/// Ditanyakan setiap detik, sedangkan membacanya menjalankan program. Karena itu diingat sampai desktopnya mengabarkan perubahan.
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

fn known() -> Option<Kept> {
    KEPT.lock().ok().and_then(|k| k.clone())
}
/// Membacanya lagi, setelah wallpapernya berganti.
pub(super) fn refresh() {
    if cfg!(test) {
        return;
    }
    let (paths, moving) = read();
    if let Ok(mut k) = KEPT.lock() {
        *k = Some(Kept { at: Instant::now(), paths, moving });
    }
}

/// Di layar utama.
pub fn path() -> String {
    static BUSY: AtomicBool = AtomicBool::new(false);
    let Some(k) = known() else {
        refresh();
        return known().map(|k| first(&k.paths)).unwrap_or_default();
    };
    if k.moving && k.at.elapsed() > Duration::from_secs(300) && !BUSY.swap(true, Relaxed) {
        spawn(|| {
            refresh();
            BUSY.store(false, Relaxed);
        });
    }
    first(&k.paths)
}
fn first(all: &[(String, String)]) -> String {
    all.first().map(|p| p.1.clone()).unwrap_or_default()
}
/// Wallpaper di tiap monitor.
pub fn on_monitors() -> Result<Vec<Shown>> {
    if cfg!(test) {
        return Err(Error);
    }
    if known().is_none() {
        refresh();
    }
    let all = known().ok_or(Error)?.paths;
    let of = |device: &str| all.iter().find(|p| p.0 == device).map_or_else(|| first(&all), |p| p.1.clone());
    // Layar utama paling akhir: di desktop yang hanya punya satu gambar, yang dipasang terakhir yang berlaku.
    Ok(monitors().into_iter().rev().map(|m| Shown { path: of(&m.device), id: m.device, left: m.left, top: m.top, w: m.w, h: m.h }).collect())
}
/// Memasang gambar; tanpa `monitor` berarti di semua layar sekaligus.
pub fn set(monitor: Option<&str>, path: &str) -> bool {
    if cfg!(test) {
        return false;
    }
    let uri = tools::uri(path);
    let done = match desktop::now() {
        Kde => plasma_write(monitor, "Image", &Json::from(uri)),
        Xfce => xfce_write(monitor, "last-image", "string", path),
        Mate => desktop::set("org.mate.background", "picture-filename", path),
        Cinnamon => desktop::set("org.cinnamon.desktop.background", "picture-uri", &uri),
        _ => {
            desktop::set(GNOME, "picture-uri-dark", &uri);
            desktop::set(GNOME, "picture-uri", &uri)
        }
    };
    refresh();
    done
}

// ---------------------------------------------------------------- cara menempatkan gambarnya

/// Cara menempatkan gambarnya; 4 berarti memenuhi layar.
pub const FILL: i32 = 4;
/// Di tengah, berderet, ditarik, utuh, memenuhi, dan membentang di semua layar; urutannya sama dengan angka di Windows.
const OPTIONS: [&str; 6] = ["centered", "wallpaper", "stretched", "scaled", "zoom", "spanned"];
const PLASMA: [i32; 6] = [6, 3, 0, 1, 2, 2];
const XFCE: [i32; 6] = [1, 2, 3, 4, 5, 6];

fn schema() -> &'static str {
    match desktop::now() {
        Cinnamon => "org.cinnamon.desktop.background",
        Mate => "org.mate.background",
        _ => GNOME,
    }
}
pub fn position() -> i32 {
    let at = |i: Option<usize>| i.map_or(FILL, |i| i as i32);
    match desktop::now() {
        Kde => at(plasma().first().and_then(|d| PLASMA.iter().position(|p| *p == d.fill))),
        Xfce => at(xfce().iter().find(|p| p.0.ends_with("/image-style")).and_then(|p| XFCE.iter().position(|x| p.1.parse() == Ok(*x)))),
        _ => at(desktop::setting(schema(), "picture-options").and_then(|t| OPTIONS.iter().position(|o| *o == t))),
    }
}
pub fn set_position(position: i32) {
    let Some(i) = usize::try_from(position).ok().filter(|i| *i < 6 && !cfg!(test)) else { return };
    match desktop::now() {
        Kde => plasma_write(None, "FillMode", &Json::from(PLASMA[i])),
        Xfce => xfce_write(None, "image-style", "int", &XFCE[i].to_string()),
        _ => desktop::set(schema(), "picture-options", OPTIONS[i]),
    };
}
/// Desktopnya sedang mengganti wallpaper sendiri.
pub fn managed() -> bool {
    match desktop::now() {
        Kde => plasma().iter().any(|d| d.plugin != IMAGE),
        Xfce => xfce().iter().any(|p| p.0.ends_with("/backdrop-cycle-enable") && p.1 == "true"),
        Cinnamon => desktop::setting("org.cinnamon.desktop.background.slideshow", "slideshow-enabled").as_deref() == Some("true"),
        _ => known().is_some_and(|k| k.moving),
    }
}
/// Desktop Linux tidak menyimpan daftar wallpaper yang pernah dipakai.
pub fn recent() -> Vec<String> {
    vec![]
}
pub fn set_recent(_all: &[String]) {}
/// Warna desktop bila tanpa gambar.
pub fn background() -> Color {
    let text = match desktop::now() {
        Kde => plasma().first().map(|d| d.color.clone()),
        Xfce => None,
        _ => desktop::setting(schema(), "primary-color"),
    };
    rgb(text.and_then(|t| color(&t)).unwrap_or(0x2E_3436))
}
/// "#023c88", "rgb(2,60,136)", atau "2,60,136".
fn color(text: &str) -> Option<u32> {
    if let Some(hex) = text.trim().strip_prefix('#') {
        // GNOME lama menulis enam belas bit untuk tiap warna.
        let short: String = if hex.len() == 12 { [0, 4, 8].iter().filter_map(|i| hex.get(*i..i + 2)).collect() } else { hex.to_owned() };
        return u32::from_str_radix(&short, 16).ok().filter(|_| short.len() == 6);
    }
    let all: Vec<u32> = text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).filter(|n| *n < 256).collect();
    (all.len() >= 3).then(|| all[0] << 16 | all[1] << 8 | all[2])
}

// ---------------------------------------------------------------- membaca

const GNOME: &str = "org.gnome.desktop.background";

/// Gambar tiap layar, dan apakah berganti sendiri menurut jam.
fn read() -> (Vec<(String, String)>, bool) {
    let screens = monitors();
    let main = screens.first().map(|m| m.device.clone()).unwrap_or_default();
    match desktop::now() {
        Kde => {
            // Plasma memberi nomor sendiri untuk tiap layar, jadi dicocokkan menurut urutan letaknya.
            let (mut order, mut all) = (screens.clone(), plasma());
            order.sort_by_key(|m| (m.left, m.top));
            all.sort_by_key(|d| (d.x, d.y));
            let of = |m: &str| order.iter().zip(&all).find(|(o, _)| o.device == m).map(|(o, d)| (o.device.clone(), file(&d.image, (o.w, o.h))));
            (screens.iter().filter_map(|m| of(&m.device)).collect(), false)
        }
        Xfce => {
            let all = xfce();
            let mut found: Vec<(String, String)> = screens.iter().filter_map(|m| Some((m.device.clone(), all.iter().find(|p| p.0.contains(&format!("/monitor{}/", m.device)) && p.0.ends_with("/last-image"))?.1.clone()))).collect();
            if found.is_empty() {
                found.extend(all.iter().find(|p| p.0.ends_with("/last-image")).map(|p| (main, p.1.clone())));
            }
            (found, false)
        }
        Mate => (vec![(main, desktop::setting("org.mate.background", "picture-filename").unwrap_or_default())], false),
        now => {
            let key = if now != Cinnamon && !scheme::light() { "picture-uri-dark" } else { "picture-uri" };
            let text = if desktop::setting(schema(), "picture-options").as_deref() == Some("none") { None } else { desktop::setting(schema(), key) };
            let path = local(&text.unwrap_or_default());
            if !path.ends_with(".xml") {
                return (vec![(main, path)], false);
            }
            let (path, moving) = timed(&fs::read_to_string(&path).unwrap_or_default(), clock::local()).unwrap_or_default();
            (vec![(main, path)], moving)
        }
    }
}
fn local(text: &str) -> String {
    tools::path_of(text).unwrap_or_else(|| text.to_owned())
}
/// Daftar gambar GNOME yang berganti menurut jam. Hasilnya gambar yang sedang berlaku, dan apakah ada lebih dari satu.
fn timed(xml: &str, now: i64) -> Option<(String, bool)> {
    let inside = |text: &str, tag: &str| Some(text.split_once(&format!("<{tag}"))?.1.split_once('>')?.1.split_once(&format!("</{tag}>"))?.0.trim().to_owned());
    let number = |text: &str, tag: &str| inside(text, tag).and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
    // Satu gambar bisa ditulis dalam beberapa ukuran; yang terakhir biasanya yang terbesar.
    let image = |text: &str, tag: &str| inside(text, tag).map(|t| if t.contains("<size") { t.rsplit_once("</size>").and_then(|t| t.0.rsplit_once('>')).map(|t| t.1.trim().to_owned()).unwrap_or_default() } else { t });
    let begin = inside(xml, "starttime").unwrap_or_default();
    let part = |tag: &str| number(&begin, tag) as i64;
    let start = clock::days(part("year"), part("month").clamp(1, 12), part("day").clamp(1, 31)) * clock::DAY + part("hour") * 3600 + part("minute") * 60 + part("second");
    let (mut steps, mut rest) = (vec![], xml);
    while let Some(at) = ["<static>", "<transition"].iter().filter_map(|t| rest.find(t)).min() {
        rest = &rest[at..];
        let still = rest.starts_with("<static>");
        let end = rest.find(if still { "</static>" } else { "</transition>" })?;
        steps.push((number(&rest[..end], "duration"), image(&rest[..end], if still { "file" } else { "to" }).unwrap_or_default()));
        rest = &rest[end..];
    }
    let whole: f64 = steps.iter().map(|s| s.0).sum();
    let mut left = if whole > 0.0 { ((now - start) as f64).rem_euclid(whole) } else { 0.0 };
    let different = steps.iter().any(|s| s.1 != steps[0].1);
    let current = steps.iter().find(|s| {
        left -= s.0;
        left < 0.0
    });
    current.or(steps.first()).map(|s| (local(&s.1), different))
}

// ---------------------------------------------------------------- KDE Plasma

const IMAGE: &str = "org.kde.image";

/// Satu layar Plasma beserta setelan wallpapernya.
struct Plasma {
    id: i64,
    x: i64,
    y: i64,
    plugin: String,
    image: String,
    fill: i32,
    color: String,
}
/// Plasma tidak punya perintah per layar, tetapi menerima naskah kecil lewat D-Bus.
fn script(text: &str) -> Option<String> {
    bus::ask(Session, "org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell", "evaluateScript", &text)
}
fn plasma() -> Vec<Plasma> {
    const READ: &str = r#"var all = []; desktops().forEach(function (d) { if (d.screen < 0) return; var g = screenGeometry(d.screen); d.currentConfigGroup = ["Wallpaper", d.wallpaperPlugin, "General"]; all.push([d.id, g.x, g.y, d.wallpaperPlugin, String(d.readConfig("Image", "")), Number(d.readConfig("FillMode", 2)), String(d.readConfig("Color", ""))]); }); print(JSON.stringify(all));"#;
    script(READ).map(|t| parse(&t)).unwrap_or_default()
}
fn parse(text: &str) -> Vec<Plasma> {
    let all: Vec<Json> = serde_json::from_str(text.trim()).unwrap_or_default();
    let read = |d: &Json| {
        let (n, t) = (|i: usize| d.get(i).and_then(Json::as_f64).map(|n| n as i64), |i: usize| d.get(i).and_then(Json::as_str).unwrap_or_default().to_owned());
        Some(Plasma { id: n(0)?, x: n(1)?, y: n(2)?, plugin: t(3), image: t(4), fill: n(5).unwrap_or(2) as i32, color: t(6) })
    };
    all.iter().filter_map(read).collect()
}
fn plasma_write(monitor: Option<&str>, name: &str, value: &Json) -> bool {
    let chosen = monitor.and_then(|m| {
        let (mut order, mut all) = (monitors(), plasma());
        order.sort_by_key(|o| (o.left, o.top));
        all.sort_by_key(|d| (d.x, d.y));
        order.iter().zip(&all).find(|(o, _)| o.device == m).map(|(_, d)| d.id)
    });
    let id = chosen.map_or_else(|| "null".to_owned(), |i| i.to_string());
    let text = format!(r#"desktops().forEach(function (d) {{ if ({id} !== null && d.id != {id}) return; d.wallpaperPlugin = "{IMAGE}"; d.currentConfigGroup = ["Wallpaper", "{IMAGE}", "General"]; d.writeConfig("{name}", {value}); d.reloadConfig(); }});"#);
    script(&text).is_some()
}
/// Wallpaper Plasma bisa berupa folder berisi beberapa ukuran, kadang dengan versi gelapnya.
fn file(image: &str, size: (i32, i32)) -> String {
    let path = local(if image.is_empty() { "/usr/share/wallpapers/Next" } else { image });
    if !Path::new(&path).is_dir() {
        return path;
    }
    let names = |folder: &str| fs::read_dir(Path::new(&path).join("contents").join(folder)).into_iter().flatten().flatten().map(|e| e.path().to_string_lossy().into_owned()).collect::<Vec<_>>();
    let dark = if scheme::light() { vec![] } else { names("images_dark") };
    fitting(&if dark.is_empty() { names("images") } else { dark }, size).unwrap_or_default()
}
/// Yang terkecil di antara yang cukup besar untuk layarnya, atau yang terbesar.
fn fitting(all: &[String], (w, h): (i32, i32)) -> Option<String> {
    let size = |p: &String| Some(p.rsplit('/').next()?.rsplit_once('.')?.0.split_once('x').and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?))).unwrap_or((1, 1)));
    let rank = |p: &&String| size(p).map(|(a, b)| if a >= w && b >= h { (0, i64::from(a) * i64::from(b)) } else { (1, -i64::from(a) * i64::from(b)) });
    all.iter().min_by_key(rank).cloned()
}

// ---------------------------------------------------------------- Xfce

/// Semua setelan desktop Xfce: nama dan nilainya.
fn xfce() -> Vec<(String, String)> {
    tools::read("xfconf-query", &["-c", "xfce4-desktop", "-l", "-v"]).map(|t| rows(&t)).unwrap_or_default()
}
fn rows(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(|l| l.trim().split_once(char::is_whitespace)).map(|(k, v)| (k.to_owned(), v.trim().to_owned())).collect()
}
fn xfce_write(monitor: Option<&str>, name: &str, kind: &str, value: &str) -> bool {
    let wanted = |key: &String| key.ends_with("/last-image") && monitor.is_none_or(|m| key.contains(&format!("/monitor{m}/")));
    let mut keys: Vec<String> = xfce().into_iter().map(|p| p.0).filter(wanted).collect();
    // Layar yang baru pertama kali dipasang belum punya setelan.
    if keys.is_empty() {
        keys.extend(monitors().iter().filter(|m| monitor.is_none_or(|own| own == m.device)).map(|m| format!("/backdrop/screen0/monitor{}/workspace0/last-image", m.device)));
    }
    keys.iter().map(|k| k.replace("/last-image", &format!("/{name}"))).fold(!keys.is_empty(), |all, key| tools::run("xfconf-query", &["-c", "xfce4-desktop", "-p", &key, "-n", "-t", kind, "-s", value]) && all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gambar_menurut_jam() {
        let xml = "<background><starttime><year>2027</year><month>1</month><day>1</day><hour>8</hour><minute>0</minute><second>0</second></starttime>\n<static><duration>3600.0</duration><file>/a/pagi.png</file></static>\n<transition type=\"overlay\"><duration>60.0</duration><from>/a/pagi.png</from><to>/a/malam.png</to></transition>\n<static><duration>82740.0</duration><file><size width=\"800\" height=\"600\">/a/kecil.png</size><size width=\"1920\" height=\"1080\">/a/malam.png</size></file></static></background>";
        let at = |day: i64, hour: i64, minute: i64| clock::days(2027, 1, day) * clock::DAY + hour * 3600 + minute * 60;
        assert_eq!([timed(xml, at(2, 8, 30)), timed(xml, at(2, 9, 30)), timed(xml, at(5, 7, 59))], [Some(("/a/pagi.png".into(), true)), Some(("/a/malam.png".into(), true)), Some(("/a/malam.png".into(), true))]);
        assert_eq!(timed("<background><static><duration>100</duration><file>/a/satu.jxl</file></static></background>", 5), Some(("/a/satu.jxl".into(), false)));
        assert_eq!(timed("rusak", 5), None);
    }

    #[test]
    fn jawaban_plasma_dan_xfce() {
        let all = parse("[[25,1920,0,\"org.kde.image\",\"file:///a%20b.png\",2,\"1,2,3\"],[30,0,0,\"org.kde.slideshow\",\"\",6,\"\"]]\n");
        assert_eq!(all.iter().map(|d| (d.id, d.x, d.plugin.as_str(), d.fill)).collect::<Vec<_>>(), [(25, 1920, IMAGE, 2), (30, 0, "org.kde.slideshow", 6)]);
        assert_eq!((local(&all[0].image).as_str(), color(&all[0].color)), ("/a b.png", Some(0x01_0203)));
        assert!(parse("Widgets are locked").is_empty());
        let all = rows("/backdrop/screen0/monitorHDMI-1/workspace0/image-style  5\n/backdrop/screen0/monitorHDMI-1/workspace0/last-image   /a b/c.jpg\n");
        assert_eq!(all[1], ("/backdrop/screen0/monitorHDMI-1/workspace0/last-image".into(), "/a b/c.jpg".into()));
    }

    #[test]
    fn ukuran_dan_warna() {
        let all = ["/w/1280x800.png", "/w/3840x2160.png", "/w/1920x1080.jpg", "/w/720x1440.png"].map(str::to_owned);
        assert_eq!([fitting(&all, (1920, 1080)), fitting(&all, (5120, 2880)), fitting(&[], (1, 1))], [Some(all[2].clone()), Some(all[1].clone()), None]);
        assert_eq!([color("#023c88"), color("#02023c3c8888"), color("rgb(2,60,136)"), color("")], [Some(0x02_3C88), Some(0x02_3C88), Some(0x02_3C88), None]);
    }
}
