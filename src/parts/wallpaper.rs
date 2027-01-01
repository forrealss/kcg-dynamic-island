//! Membuat dan memasang wallpaper. Wallpaper asli pengguna disalin dulu, jadi selalu bisa dipulihkan.
use super::{Call, Part};
use crate::{
    app::App,
    clock,
    core::wallpaper::{self as painter, PALETTES, Recipe},
    geom::{Rect, rect},
    gfx::Picture,
    lang::{f, t},
    news::News,
    options::{Action, Editor, Paper, Rows, TALL, VALUE, word},
    settings::{Settings, Store, WallpaperKind, WallpaperRotation},
    theme::{Color, rgb},
    win::{
        images, shell,
        wallpaper::{self as desk, Shown},
    },
};
use serde::{Deserialize, Serialize};
use std::{
    any::Any,
    cell::Cell,
    collections::HashMap,
    path::{Path, PathBuf},
};

const TYPES: [&str; 8] = ["jpg", "jpeg", "png", "bmp", "webp", "heic", "tif", "tiff"];
/// Ukuran gambar pratinjau di Pengaturan.
const SHOWN: (u32, u32) = (560, 350);
/// Geseran penggeser datang beruntun, jadi pratinjaunya menunggu sebentar; cukup gambar yang terakhir.
const SETTLE: f64 = 60.0;
const CHIP: (f32, f32) = (42.0, 34.0);
const CHIPS: usize = 7;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Original {
    monitor: String,
    path: String,
    /// Salinannya; kosong bila dulu tanpa gambar.
    copy: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Saved {
    originals: Vec<Original>,
    position: i32,
    /// Sebelumnya Windows yang mengganti gambarnya: slideshow atau Spotlight.
    was_managed: bool,
    period: String,
    /// Daftar gambar terbaru milik pengguna di Pengaturan Windows.
    recent: Vec<String>,
    /// Dua nama berkas dipakai bergantian: Windows selalu memuat gambar baru, dan daftar gambar terbarunya tidak penuh oleh HanzDeck.
    second: bool,
}
impl Default for Saved {
    fn default() -> Self {
        Saved { originals: vec![], position: desk::FILL, was_managed: false, period: String::new(), recent: vec![], second: false }
    }
}

/// Yang menentukan gambarnya.
#[derive(Clone, PartialEq, Debug)]
struct Plan {
    kind: WallpaperKind,
    palette: i32,
    seed: i32,
    grain: i32,
    rotation: WallpaperRotation,
    image: String,
    tile: i32,
    whole: bool,
}
impl Plan {
    fn of(s: &Settings) -> Plan {
        Plan {
            kind: s.wallpaper_kind,
            palette: s.wallpaper_palette,
            seed: s.wallpaper_seed,
            grain: s.wallpaper_grain,
            rotation: s.wallpaper_rotation,
            image: s.wallpaper_image.clone(),
            tile: s.wallpaper_tile,
            whole: s.wallpaper_whole,
        }
    }
    fn painted(&self) -> bool {
        matches!(self.kind, WallpaperKind::Gradient | WallpaperKind::Abstract)
    }

    /// Pikselnya untuk ukuran ini, atau None bila fotonya tidak bisa dibuka. `scale` memperkecil polanya untuk pratinjau.
    fn paint(&self, (w, h): (u32, u32), scale: f64, now: i64) -> Option<Vec<u8>> {
        let period = painter::period(now, self.rotation);
        let recipe = painter::recipe(self.kind, self.palette, self.seed, self.grain, &period);
        let size = (w as usize, h as usize);
        if self.painted() {
            return Some(painter::paint(&recipe, size.0, size.1));
        }
        let file = if Path::new(&self.image).is_dir() { painter::photo(&photos(&self.image), now, self.rotation)?.clone() } else { self.image.clone() };
        let bytes = std::fs::read(file).ok()?;
        let mut pixels = if self.kind == WallpaperKind::Photo {
            // Foto tegak perlu lebih lebar dari layar supaya bagian yang terpakai tetap tajam.
            let photo = images::photo(&bytes, (w as f64 * 2.0, f64::INFINITY)).ok()?;
            if self.whole { images::whole(&photo, (w, h)) } else { images::cover(&photo, (w, h)) }.ok()?
        } else {
            let tile = images::photo(&bytes, ((self.tile as f64 * scale).floor().max(16.0), f64::INFINITY)).ok()?;
            let mut pixels = painter::paint(&Recipe { kind: WallpaperKind::Gradient, grain: 0, ..recipe }, size.0, size.1);
            painter::add_pattern(&mut pixels, size.0, &tile.pixels, tile.shown.0 as usize, tile.shown.1 as usize);
            pixels
        };
        painter::add_grain(&mut pixels, size.0, self.grain, recipe.seed);
        Some(pixels)
    }
}
fn photos(folder: &str) -> Vec<String> {
    let known = |p: &Path| p.extension().is_some_and(|e| TYPES.contains(&e.to_string_lossy().to_lowercase().as_str()));
    std::fs::read_dir(folder).map_or(vec![], |all| all.flatten().map(|e| e.path()).filter(|p| known(p)).map(|p| p.display().to_string()).collect())
}

/// Desktop yang wallpapernya diganti; di tes diganti dengan karangan.
trait Desk {
    fn read(&self) -> Vec<Shown>;
    fn set(&mut self, monitor: Option<&str>, path: &str) -> bool;
    fn position(&self) -> i32;
    fn set_position(&mut self, position: i32);
    fn managed(&self) -> bool;
    fn recent(&self) -> Vec<String>;
    fn set_recent(&mut self, all: &[String]);
}
struct Windows;
impl Desk for Windows {
    fn read(&self) -> Vec<Shown> {
        desk::on_monitors().unwrap_or_default()
    }
    fn set(&mut self, monitor: Option<&str>, path: &str) -> bool {
        desk::set(monitor, path)
    }
    fn position(&self) -> i32 {
        desk::position()
    }
    fn set_position(&mut self, position: i32) {
        desk::set_position(position);
    }
    fn managed(&self) -> bool {
        desk::managed()
    }
    fn recent(&self) -> Vec<String> {
        desk::recent()
    }
    fn set_recent(&mut self, all: &[String]) {
        // Windows menambahkan gambar yang baru dipasang ke daftarnya sesaat kemudian.
        std::thread::sleep(std::time::Duration::from_millis(1200));
        desk::set_recent(all);
    }
}

/// Satu pekerjaan di latar: folder gambarnya dan keadaan yang tersimpan.
struct Job<D: Desk> {
    folder: PathBuf,
    saved: Saved,
    desk: D,
}
impl<D: Desk> Job<D> {
    fn ours(&self, path: &str) -> bool {
        path.to_lowercase().starts_with(&self.folder.display().to_string().to_lowercase())
    }
    fn keep(&self) -> bool {
        Store(self.folder.clone()).save("asli.json", &self.saved)
    }

    /// None bila berhasil, atau penjelasan masalahnya.
    fn apply(&mut self, plan: &Plan, everywhere: bool, now: i64) -> Option<String> {
        let monitors = self.desk.read();
        let _ = std::fs::create_dir_all(&self.folder);
        if let Err(problem) = self.backup(&monitors) {
            return Some(f("Wallpaper tidak bisa dipasang: {0}", &[&problem]));
        }
        let targets: Vec<&Shown> = monitors.iter().filter(|m| everywhere || (m.left, m.top) == (0, 0)).collect();
        self.saved.second = !self.saved.second;
        let name = if self.saved.second { "hanzdeck-b" } else { "hanzdeck-a" };
        let mut files: HashMap<(i32, i32), String> = HashMap::new();
        for m in &targets {
            if files.contains_key(&(m.w, m.h)) {
                continue;
            }
            let size = (m.w as u32, m.h as u32);
            let Some(pixels) = plan.paint(size, m.h as f64 / 1200.0, now) else { return Some(t("Gambarnya tidak bisa dibuka. Pilih gambar lain.")) };
            let file = self.folder.join(format!("{name}-{}x{}.jpg", m.w, m.h));
            let written = images::jpeg(size, &pixels, 0.97).map_err(|e| e.message()).and_then(|jpeg| std::fs::write(&file, jpeg).map_err(|e| e.to_string()));
            if let Err(problem) = written {
                return Some(f("Wallpaper tidak bisa dipasang: {0}", &[&problem]));
            }
            files.insert((m.w, m.h), file.display().to_string());
        }
        self.desk.set_position(desk::FILL);
        let set = targets.iter().map(|m| (m.id.clone(), files[&(m.w, m.h)].clone())).collect();
        if !self.set(set, monitors.len()) {
            return Some(t("Windows menolak mengganti wallpaper. Mungkin dikunci oleh kebijakan perangkat."));
        }
        self.saved.period = painter::period(now, plan.rotation);
        self.keep();
        let used: Vec<String> = self.desk.read().into_iter().map(|m| m.path).chain(files.into_values()).map(|p| p.to_lowercase()).collect();
        for old in std::fs::read_dir(&self.folder).into_iter().flatten().flatten().map(|e| e.path()) {
            let made = old.file_name().is_some_and(|n| n.to_string_lossy().starts_with("hanzdeck-"));
            if made && !used.contains(&old.display().to_string().to_lowercase()) {
                // Yang masih dibaca Windows dihapus lain kali.
                let _ = std::fs::remove_file(old);
            }
        }
        None
    }

    /// Yang disimpan selalu wallpaper terakhir yang bukan buatan HanzDeck.
    fn backup(&mut self, monitors: &[Shown]) -> Result<(), String> {
        let others: Vec<&Shown> = monitors.iter().filter(|m| !self.ours(&m.path)).collect();
        if others.is_empty() {
            return Ok(());
        }
        if others.len() == monitors.len() {
            (self.saved.position, self.saved.was_managed) = (self.desk.position(), self.desk.managed());
            self.saved.recent = self.desk.recent().into_iter().filter(|p| !self.ours(p)).collect();
        }
        for (i, m) in others.iter().enumerate() {
            let mut copy = String::new();
            if Path::new(&m.path).is_file() {
                // Windows menimpa berkas sementaranya, dan foto aslinya bisa dipindah, jadi isinya ikut disimpan.
                let kind = Path::new(&m.path).extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
                let to = self.folder.join(format!("asli-{i}-{:x}{kind}", clock::unix_ms()));
                std::fs::copy(&m.path, &to).map_err(|e| e.to_string())?;
                copy = to.display().to_string();
            }
            let new = Original { monitor: m.id.clone(), path: m.path.clone(), copy };
            match self.saved.originals.iter_mut().find(|o| o.monitor == m.id) {
                Some(o) => {
                    let before = std::mem::replace(o, new);
                    if !before.copy.is_empty() {
                        let _ = std::fs::remove_file(before.copy);
                    }
                }
                None => self.saved.originals.push(new),
            }
        }
        if self.keep() { Ok(()) } else { Err(t("cadangan wallpaper asli gagal disimpan")) }
    }

    /// Mengembalikan wallpaper yang terpasang sebelum HanzDeck mengubahnya.
    fn restore(&mut self) -> bool {
        let Some(first) = self.saved.originals.first().cloned() else { return false };
        let monitors = self.desk.read();
        let paths = monitors
            .iter()
            .map(|m| {
                let o = self.saved.originals.iter().find(|o| o.monitor == m.id).unwrap_or(&first);
                let temporary = o.path.to_lowercase().contains(r"\microsoft\windows\themes\");
                (m.id.clone(), if !temporary && Path::new(&o.path).is_file() { o.path.clone() } else { o.copy.clone() })
            })
            .collect();
        let ok = self.set(paths, monitors.len());
        self.desk.set_position(self.saved.position);
        if !self.saved.recent.is_empty() {
            let recent = self.saved.recent.clone();
            self.desk.set_recent(&recent);
        }
        ok
    }

    /// Bila semua layar memakai gambar yang sama, dipasang sekaligus: hanya dengan cara itu Windows mencatat berkas aslinya, bukan salinannya.
    fn set(&mut self, targets: Vec<(String, String)>, monitors: usize) -> bool {
        if targets.len() == monitors && targets.iter().all(|x| x.1.eq_ignore_ascii_case(&targets[0].1)) {
            return targets.first().is_some_and(|x| self.desk.set(None, &x.1));
        }
        let mut ok = true;
        for (monitor, path) in &targets {
            ok &= self.desk.set(Some(monitor), path);
        }
        ok
    }
}

/// Saat HanzDeck dihapus: wallpaper asli kembali, kecuali pengguna sudah memilih gambar lain.
pub fn undo(folder: &Path) {
    let folder = folder.join("wallpaper");
    let mut job = Job { saved: Store(folder.clone()).load("asli.json"), folder, desk: Windows };
    if !job.saved.originals.is_empty() && job.desk.read().iter().any(|m| job.ours(&m.path)) {
        job.restore();
    }
}

enum Done {
    Seen((Plan, String), Option<Picture>),
    Applied(Saved, Option<String>, bool),
    Restored(Saved, bool),
    /// Wallpaper yang terpasang masih buatan HanzDeck.
    Ours(bool),
}

pub struct Wallpaper {
    folder: PathBuf,
    saved: Saved,
    busy: bool,
    /// Kapan penggantian otomatisnya diperiksa lagi.
    next: f64,
    /// Pratinjau di Pengaturan, dan yang digambarnya.
    seen: Option<((Plan, String), Option<Picture>)>,
    drawn: Cell<bool>,
    waiting: Option<((Plan, String), f64)>,
    painting: bool,
}

impl Wallpaper {
    pub fn new(folder: PathBuf) -> Wallpaper {
        let folder = folder.join("wallpaper");
        let saved = if folder.is_dir() { Store(folder.clone()).load("asli.json") } else { Saved::default() };
        Wallpaper { folder, saved, busy: false, next: 0.0, seen: None, drawn: Cell::new(false), waiting: None, painting: false }
    }
    /// Menjalankan pekerjaannya di latar. Saat diuji tidak melakukan apa-apa, supaya wallpaper laptopnya tidak berubah.
    fn work(&mut self, a: &App, f: impl FnOnce(Job<Windows>) -> Done + Send + 'static) {
        self.busy = true;
        if cfg!(test) {
            return;
        }
        let (link, job) = (a.link(), Job { folder: self.folder.clone(), saved: self.saved.clone(), desk: Windows });
        std::thread::spawn(move || {
            let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
            link.send(News::Part("wallpaper", Box::new(f(job))));
        });
    }
    /// `aloud` bila hasilnya perlu dikabarkan di Pengaturan.
    fn apply(&mut self, a: &mut App, aloud: bool) {
        if self.busy {
            return;
        }
        let (plan, everywhere, now) = (Plan::of(&a.set), a.set.wallpaper_all_screens, clock::local());
        self.work(a, move |mut job| {
            let problem = job.apply(&plan, everywhere, now);
            Done::Applied(job.saved, problem, aloud)
        });
        a.repaint_options();
    }
    fn wanted(a: &App) -> (Plan, String) {
        let plan = Plan::of(&a.set);
        let period = painter::period(clock::local(), plan.rotation);
        (plan, period)
    }

    /// Gambarnya di tengah, lalu tombolnya di bawahnya.
    fn draw_stage(&self, a: &App, p: &Paper, r: Rect) -> Vec<(Rect, Call)> {
        let (w, h, k) = stage(p, r.w);
        let stage = rect(r.x + p.px.mid(r.w, w * k), r.y + 8.0 + 2.0 * k, w * k, h * k);
        p.g.fill(stage, 12.0, p.look.field);
        let seen = self.seen.as_ref().map(|s| &s.1);
        match seen {
            Some(Some(picture)) => p.g.picture(picture, stage, 12.0),
            Some(None) => {
                let text = if a.set.wallpaper_image.is_empty() { "Pilih gambarnya dulu di bawah." } else { "Gambarnya tidak bisa dibuka. Pilih gambar lain." };
                p.g.text(&t(text), stage.inset((stage.w - 300.0 * k).max(0.0) / 2.0, 0.0), word(14.0 * k, p.look.ink.fade(0.72)).wrap().center());
            }
            None => {}
        }
        let (set, back) = (t("Pasang di desktop"), t("Pulihkan wallpaper asli"));
        let (w1, w2) = (p.wide(&set), p.wide(&back));
        let (x, y) = (r.x + p.px.mid(r.w, w1 + 8.0 + w2), r.bottom() - 10.0 - TALL);
        let (one, two) = (rect(x, y, w1, TALL), rect(x + w1 + 8.0, y, w2, TALL));
        let (can_set, can_restore) = (matches!(seen, Some(Some(_))) && !self.busy, !self.saved.originals.is_empty() && !self.busy);
        let calls: [Call; 2] = [("wallpaper", "pasang", 0), ("wallpaper", "pulihkan", 0)];
        p.button(one, &set, can_set, true, calls[0]);
        p.button(two, &back, can_restore, false, calls[1]);
        [(one, calls[0], can_set), (two, calls[1], can_restore)].into_iter().filter(|x| x.2).map(|x| (x.0, x.1)).collect()
    }
    /// Pilihan palet, lalu tombol untuk mengacak bentuknya.
    fn draw_palettes(&self, a: &App, p: &Paper, r: Rect) -> Vec<(Rect, Call)> {
        let mut spots = vec![];
        for i in 0..=PALETTES.len() {
            let n = i as i32 - 1;
            let b = rect(r.x + (i % CHIPS) as f32 * (CHIP.0 + 8.0), r.y + (i / CHIPS) as f32 * (CHIP.1 + 8.0), CHIP.0, CHIP.1);
            // "Acak" memperlihatkan warna tengah dari beberapa palet.
            let colors: Vec<Color> = if n < 0 { PALETTES.iter().take(9).step_by(2).map(|x| rgb(x.1[2])).collect() } else { PALETTES[n as usize].1.iter().map(|c| rgb(*c)).collect() };
            let call = ("wallpaper", "palet", n as i64);
            p.swatch(b, &colors, a.set.wallpaper_palette == n, p.focus(call));
            p.tip(b, t(if n < 0 { "Acak" } else { PALETTES[n as usize].0 }));
            spots.push((b, call));
        }
        let label = t("Variasi lain");
        let b = rect(r.x, r.bottom() - TALL, p.wide(&label), TALL);
        p.button(b, &label, true, false, ("wallpaper", "variasi", 0));
        spots.push((b, ("wallpaper", "variasi", 0)));
        spots
    }
}

impl Part for Wallpaper {
    fn name(&self) -> &'static str {
        "wallpaper"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
        match what {
            "pasang" => self.apply(a, true),
            "pulihkan" if !self.busy => {
                self.work(a, |mut job| {
                    let ok = job.restore();
                    Done::Restored(job.saved, ok)
                });
                a.repaint_options();
            }
            "palet" => a.change(|s| s.wallpaper_palette = n as i32),
            "variasi" => {
                let seed = (clock::unix_ms() * 7919 + 17).rem_euclid(999_999) as i32 + 1;
                a.change(|s| s.wallpaper_seed = seed);
            }
            "gambar" => {
                let kinds = TYPES.map(|t| format!("*.{t}")).join(";");
                if let Some(path) = shell::pick_file(a.options_hwnd(), &t("Pilih gambar"), (&t("Gambar"), &kinds)) {
                    a.change(|s| s.wallpaper_image = path);
                }
            }
            "folder" => {
                if let Some(path) = shell::pick_folder(a.options_hwnd(), &t("Folder foto")) {
                    a.change(|s| s.wallpaper_image = path);
                }
            }
            _ => {}
        }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let Ok(done) = news.downcast::<Done>() else { return };
        match *done {
            Done::Seen(what, picture) => (self.painting, self.seen) = (false, Some((what, picture))),
            Done::Applied(saved, problem, aloud) => {
                (self.saved, self.busy) = (saved, false);
                if problem.is_none() && !a.set.wallpaper_on {
                    a.change(|s| s.wallpaper_on = true);
                }
                if aloud {
                    a.say(problem.unwrap_or_else(|| t("Wallpaper dipasang. Yang asli tersimpan dan bisa dipulihkan kapan saja.")), None);
                }
            }
            Done::Restored(saved, ok) => {
                (self.saved, self.busy) = (saved, false);
                if ok {
                    a.change(|s| s.wallpaper_on = false);
                }
                let text = match (ok, self.saved.was_managed) {
                    (false, _) => "Wallpaper asli tidak bisa dipasang kembali.",
                    (true, true) => "Gambar aslinya kembali. Slideshow atau Spotlight perlu dinyalakan lagi di Pengaturan Windows.",
                    (true, false) => "Wallpaper asli sudah kembali.",
                };
                a.say(t(text), None);
            }
            Done::Ours(true) => {
                self.busy = false;
                self.next = now + 20_000.0;
                return self.apply(a, false);
            }
            Done::Ours(false) => {
                self.busy = false;
                a.change(|s| s.wallpaper_on = false);
            }
        }
        a.repaint_options();
    }

    /// Mengganti gambarnya saat jam atau harinya berganti.
    fn second(&mut self, a: &mut App, now: f64) {
        let s = &a.set;
        if !s.wallpaper_on || s.wallpaper_rotation == WallpaperRotation::Off || self.busy || now < self.next {
            return;
        }
        self.next = now + 20_000.0;
        if painter::period(clock::local(), s.wallpaper_rotation) != self.saved.period {
            // Pilihan pengguna lewat Pengaturan Windows tidak ditimpa.
            self.work(a, |job| Done::Ours(job.desk.read().iter().any(|m| job.ours(&m.path))));
        }
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if a.options.is_none() {
            (self.seen, self.waiting) = (None, None);
            self.drawn.set(false);
            return;
        }
        if self.drawn.replace(false) {
            let wanted = Self::wanted(a);
            if self.seen.as_ref().is_some_and(|s| s.0 == wanted) {
                self.waiting = None;
            } else if self.waiting.as_ref().is_none_or(|w| w.0 != wanted) {
                // Pratinjau pertama tidak perlu menunggu.
                self.waiting = Some((wanted, if self.seen.is_none() { now } else { now + SETTLE }));
            }
        }
        if !self.painting
            && let Some((what, _)) = self.waiting.take_if(|w| now >= w.1)
        {
            self.painting = true;
            let link = a.link();
            std::thread::spawn(move || {
                let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
                let picture = what.0.paint(SHOWN, SHOWN.1 as f64 / 1200.0, clock::local()).map(picture);
                link.send(News::Part("wallpaper", Box::new(Done::Seen(what, picture))));
            });
        }
    }
    fn wake(&self, _a: &App, _now: f64) -> Option<f64> {
        self.waiting.as_ref().filter(|_| !self.painting).map(|w| w.1)
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Wallpaper"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        let plan = Plan::of(s);
        r.head("Wallpaper");
        // Gambarnya, lalu tombol di bawahnya.
        r.item("", Editor::Drawn { part: self.name(), what: "pratinjau", wide: 0.0, tall: |p, w| 8.0 + p.px.at((stage(p, w).1 + 12.0) * stage(p, w).2) + TALL + 10.0 });
        r.choice("Jenis", &[("Gradasi", WallpaperKind::Gradient), ("Abstrak", WallpaperKind::Abstract), ("Foto", WallpaperKind::Photo), ("Pola dari gambar", WallpaperKind::Pattern)], s.wallpaper_kind, |s, v| s.wallpaper_kind = v);
        if plan.kind != WallpaperKind::Photo {
            let tall = |_: &Paper, _: f32| (PALETTES.len() + 1).div_ceil(CHIPS) as f32 * (CHIP.1 + 8.0) + 2.0 + TALL;
            r.item(t("Warna"), Editor::Drawn { part: self.name(), what: "palet", wide: CHIPS as f32 * (CHIP.0 + 8.0), tall }).gap = 8.0;
        }
        if !plan.painted() {
            let name = if plan.image.is_empty() { t("Belum dipilih") } else { Path::new(&plan.image).file_name().map_or(plan.image.clone(), |n| n.to_string_lossy().into_owned()) };
            let item = r.item(t("Gambar"), Editor::Said(name, vec![("Pilih gambar", Action::Part(("wallpaper", "gambar", 0))), ("Pilih folder", Action::Part(("wallpaper", "folder", 0)))]));
            item.tips = vec![(VALUE, plan.image.clone()), (1, t("Foto di folder ini bergantian bila penggantian otomatis dinyalakan"))];
        }
        if plan.kind == WallpaperKind::Photo {
            r.choice("Penempatan foto", &[("Penuhi layar", false), ("Utuh, sisanya buram", true)], s.wallpaper_whole, |s, v| s.wallpaper_whole = v);
        }
        if plan.kind == WallpaperKind::Pattern {
            r.range("Ukuran pola", (80, 800, 40), s.wallpaper_tile, |v| format!("{v} px"), |s, v| s.wallpaper_tile = v);
        }
        r.range("Butiran", (0, 100, 5), s.wallpaper_grain, |v| format!("{v}%"), |s, v| s.wallpaper_grain = v);
        r.choice("Ganti otomatis", &[("Tidak", WallpaperRotation::Off), ("Tiap jam", WallpaperRotation::Hourly), ("Tiap hari", WallpaperRotation::Daily)], s.wallpaper_rotation, |s, v| s.wallpaper_rotation = v);
        r.toggle("Pasang di semua layar", s.wallpaper_all_screens, |s, v| s.wallpaper_all_screens = v);
        r.note("Penggantian otomatis berhenti sendiri bila Anda memilih wallpaper lain di Pengaturan Windows.");
    }
    fn drawn(&self, a: &App, p: &Paper, what: &str, r: Rect) -> Vec<(Rect, Call)> {
        if what == "palet" {
            return self.draw_palettes(a, p, r);
        }
        self.drawn.set(true);
        self.draw_stage(a, p, r)
    }
}
/// Ukuran pratinjaunya, dan seberapa kecil supaya muat di ruang selebar ini.
fn stage(p: &Paper, room: f32) -> (f32, f32, f32) {
    let (w, h) = (SHOWN.0 as f32 * 0.75, p.px.at(SHOWN.1 as f32 * 0.75));
    (w, h, (room / w).min(1.0))
}
fn picture(pixels: Vec<u8>) -> Picture {
    Picture { w: SHOWN.0, h: SHOWN.1, pixels, id: clock::unix_ms() as u64 ^ 0x77A1_0000_0000 }
}

/// Pratinjaunya sudah selesai dibuat di latar.
#[cfg(test)]
pub fn ready(a: &App) -> bool {
    a.part::<Wallpaper>().is_some_and(|w| w.seen.as_ref().is_some_and(|s| s.0 == Wallpaper::wanted(a)))
}
/// Pratinjau yang sudah jadi, untuk foto halamannya.
#[cfg(test)]
pub fn sample(a: &mut App) {
    let what = Wallpaper::wanted(a);
    let made = what.0.paint(SHOWN, SHOWN.1 as f64 / 1200.0, clock::local()).map(picture);
    a.with::<Wallpaper>(|w, _| w.seen = Some((what, made)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Desktop karangan dengan dua layar.
    #[derive(Default)]
    struct Fake {
        shown: Vec<Shown>,
        position: i32,
        recent: Vec<String>,
        calls: Vec<Option<String>>,
        locked: bool,
    }
    impl Desk for Fake {
        fn read(&self) -> Vec<Shown> {
            self.shown.clone()
        }
        fn set(&mut self, monitor: Option<&str>, path: &str) -> bool {
            self.calls.push(monitor.map(str::to_owned));
            if self.locked {
                return false;
            }
            self.shown.iter_mut().filter(|m| monitor.is_none_or(|x| x == m.id)).for_each(|m| m.path = path.into());
            true
        }
        fn position(&self) -> i32 {
            self.position
        }
        fn set_position(&mut self, position: i32) {
            self.position = position;
        }
        fn managed(&self) -> bool {
            false
        }
        fn recent(&self) -> Vec<String> {
            self.recent.clone()
        }
        fn set_recent(&mut self, all: &[String]) {
            self.recent = all.to_vec();
        }
    }
    fn plan() -> Plan {
        Plan { kind: WallpaperKind::Gradient, palette: 1, seed: 5, grain: 20, rotation: WallpaperRotation::Off, image: String::new(), tile: 240, whole: false }
    }
    fn com() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
    }
    fn room(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("hanzdeck-wallpaper-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn wallpaper_asli_disalin_dulu_dan_bisa_kembali() {
        com();
        let folder = room("pulih");
        let (one, two) = (folder.join("foto satu.jpg"), folder.join("dua.png"));
        std::fs::write(&one, b"foto pertama").unwrap();
        std::fs::write(&two, b"foto kedua").unwrap();
        let screen = |id: &str, left: i32, path: &Path| Shown { id: id.into(), path: path.display().to_string(), left, top: 0, w: 64, h: 40 };
        let desk = Fake { shown: vec![screen("A", 0, &one), screen("B", 64, &two)], position: 2, recent: vec!["lama.jpg".into()], ..Default::default() };
        let mut job = Job { folder: folder.join("wallpaper"), saved: Saved::default(), desk };
        assert_eq!(job.apply(&plan(), true, 0), None);
        assert!(job.desk.shown.iter().all(|m| job.ours(&m.path) && Path::new(&m.path).is_file()) && job.desk.position == desk::FILL);
        assert_eq!(job.desk.calls, [None], "layar seukuran memakai satu berkas dan dipasang sekaligus");
        assert!(job.saved.originals.len() == 2 && job.saved.position == 2 && job.saved.recent == ["lama.jpg"]);

        // Dipasang lagi: cadangannya tetap foto pengguna, dan berkas lama dibersihkan.
        let first = job.desk.shown[0].path.clone();
        assert_eq!(job.apply(&plan(), true, 0), None);
        assert!(job.desk.shown[0].path != first && !Path::new(&first).exists());
        assert!(job.saved.originals[0].path == one.display().to_string());

        // Foto aslinya sudah dihapus pengguna, jadi yang dipasang salinannya.
        std::fs::remove_file(&one).unwrap();
        job.desk.recent = vec!["hanzdeck.jpg".into()];
        let kept: Saved = Store(job.folder.clone()).load("asli.json");
        assert_eq!(kept.originals, job.saved.originals);
        assert!(job.restore());
        assert_eq!(std::fs::read(&job.desk.shown[0].path).unwrap(), b"foto pertama");
        assert!(job.desk.shown[1].path == two.display().to_string() && job.desk.position == 2 && job.desk.recent == ["lama.jpg"]);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn hanya_layar_utama_dan_windows_yang_menolak() {
        com();
        let folder = room("utama");
        let screen = |id: &str, left: i32| Shown { id: id.into(), path: String::new(), left, top: 0, w: 64, h: 40 };
        let mut job = Job { folder: folder.join("wallpaper"), saved: Saved::default(), desk: Fake { shown: vec![screen("A", 0), screen("B", 64)], ..Default::default() } };
        assert_eq!(job.apply(&plan(), false, 0), None);
        assert!(job.desk.calls == [Some("A".to_owned())] && job.desk.shown[1].path.is_empty());
        job.desk.locked = true;
        assert!(job.apply(&plan(), true, 0).is_some_and(|p| p.starts_with("Windows menolak")));
        assert!(job.apply(&Plan { kind: WallpaperKind::Photo, image: "tidak ada.jpg".into(), ..plan() }, true, 0).is_some_and(|p| p.starts_with("Gambarnya tidak bisa dibuka")));
        let mut empty = Job { folder: folder.join("kosong"), saved: Saved::default(), desk: Fake::default() };
        assert!(!empty.restore(), "tidak ada yang bisa dipulihkan");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn foto_bergiliran_dan_pola() {
        com();
        let folder = room("foto");
        let solid = |c: [u8; 4]| images::png((40, 30), &c.repeat(40 * 30)).unwrap();
        std::fs::write(folder.join("a.png"), solid([0, 0, 200, 255])).unwrap();
        std::fs::write(folder.join("B.PNG"), solid([200, 0, 0, 255])).unwrap();
        std::fs::write(folder.join("catatan.txt"), b"bukan gambar").unwrap();
        let image = folder.display().to_string();
        assert_eq!(photos(&image).len(), 2);
        let p = Plan { kind: WallpaperKind::Photo, image, grain: 0, rotation: WallpaperRotation::Hourly, ..plan() };
        let at = |hour: i64| p.paint((32, 20), 1.0, hour * 3600).unwrap()[..3].to_vec();
        assert!(at(0) != at(1) && at(0) == at(2), "bergantian tiap jam");
        let tiles = Plan { kind: WallpaperKind::Pattern, image: folder.join("a.png").display().to_string(), ..p.clone() };
        assert!(tiles.paint((64, 40), 1.0, 0).unwrap().chunks_exact(4).all(|c| c[2] > 190 && c[0] < 10), "gambar tanpa bagian tembus pandang menutup semuanya");
        let _ = std::fs::remove_dir_all(folder);
    }
}
