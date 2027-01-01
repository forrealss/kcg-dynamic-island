//! Tangkapan layar: seluruh layar, daerah atau jendela pilihan, atau tulisannya saja.
//! Perintahnya: "pilih" dan "daerah" membuka layar pilihan, "penuh" menangkap monitor tempat mouse berada,
//! dan "teks" menyalin tulisan di daerah pilihan (angka 1 menyerahkannya ke halaman Terjemahan).
use super::{Part, lyric::Lyric};
use crate::{
    Page,
    app::{Alert, App, Badge},
    clock,
    core::pixels,
    geom::rect,
    gfx::{Gfx, Picture, Surface, Txt},
    lang::{f, t},
    options::Rows,
    settings::{AlertSound, Settings},
    theme::{Color, WHITE, rgba},
    win::{
        apps,
        capture::{self, Area, Shot},
        clip, icons, images,
        sheet::Sheet,
        shell, window::{self, Pane},
    },
};
use std::{any::Any, path::Path, sync::Arc, time::Duration};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree},
    UI::{
        Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN},
        Shell::{FOLDERID_Pictures, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath},
    },
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Goal {
    Picture,
    /// Seluruh monitor tempat mouse berada, tanpa memilih.
    Whole,
    Text,
    Translate,
}

enum News {
    Grabbed(Option<Shot>, Goal, Vec<Area>),
    Done(Done),
    Read(Option<String>, Goal),
    NoReader,
}

struct Done {
    size: (u32, u32),
    copied: bool,
    file: Option<String>,
    error: Option<String>,
    small: Picture,
}

/// Layar beku di satu monitor: seret untuk memilih daerah, klik untuk jendela, Enter untuk seluruh layar.
struct Overlay {
    sheet: Sheet,
    /// Letak monitornya; semua yang lain dihitung dari sudut kirinya, dalam piksel.
    area: Area,
    k: f32,
    back: Surface,
    hint: Option<Surface>,
    hinted: bool,
    start: Option<(i32, i32)>,
    hole: Option<Area>,
    label: Option<Surface>,
    accent: Color,
}

struct Stage {
    shot: Shot,
    windows: Vec<Area>,
    overlays: Vec<Overlay>,
    goal: Goal,
    /// Jendela yang dipakai sebelum layar pilihannya muncul.
    previous: HWND,
}

#[derive(Default)]
pub struct Capture {
    busy: bool,
    /// Jendela HanzDeck yang disembunyikan selama layarnya ditangkap.
    hidden: Vec<isize>,
    stage: Option<Stage>,
    /// Berkas yang disimpan selama HanzDeck berjalan, untuk tombol di kartunya.
    files: Vec<String>,
    /// Tulisan terakhir untuk tombol "Terjemahkan", dan sampai kapan diingat.
    text: Option<(String, f64)>,
}

/// Tulisan putih di kotak gelap membulat.
fn pill(g: &Gfx, text: &str, style: Txt, (px, py): (f32, f32), radius: f32, k: f32) -> Option<Surface> {
    let (w, h) = (g.width(text, style) + px * 2.0, (style.tall() + py * 2.0).round());
    let s = Surface::new((w * k).ceil() as i32, (h * k).ceil() as i32).ok()?;
    g.begin(&s).ok()?;
    g.place(k, 0.0, 0.0);
    g.fill(rect(0.0, 0.0, w, h), radius, rgba(0x08080A, 0xE6));
    g.text(text, rect(px, 0.0, w - px, h), style);
    g.end().ok()?;
    Some(s)
}

impl Overlay {
    fn all(&self) -> Area {
        Area { left: 0, top: 0, w: self.back.w, h: self.back.h }
    }
    fn px(&self, v: f32) -> i32 {
        (v * self.k).round() as i32
    }
    fn hint_at(&self) -> Area {
        self.hint.as_ref().filter(|_| self.hinted).map_or(Area::default(), |h| Area { left: (self.back.w - h.w) / 2, top: self.px(60.0), w: h.w, h: h.h })
    }
    /// Ukurannya ditulis di bawah kanan pilihannya, atau di dalamnya bila tidak ada tempat.
    fn label_at(&self) -> Area {
        let (Some(l), Some(hole)) = (&self.label, self.hole) else { return Area::default() };
        let most = (self.back.w - l.w - self.px(4.0)).max(self.px(4.0));
        let below = hole.bottom() + self.px(8.0);
        Area { left: (hole.right() - l.w).clamp(self.px(4.0), most), top: if below + l.h > self.back.h { hole.bottom() - self.px(8.0) - l.h } else { below }, w: l.w, h: l.h }
    }
    /// Semua yang berbeda dari layar gelap biasa.
    fn extent(&self) -> Area {
        self.hole.map_or(Area::default(), |h| h.grown(self.px(2.0) + 1)).with(self.label_at()).with(self.hint_at())
    }

    fn set(&mut self, g: &Gfx, shot: &Shot, hole: Option<Area>, text: &str, hinted: bool) {
        if (self.hole, self.hinted) == (hole, hinted) {
            return;
        }
        let before = self.extent();
        self.label = if text.is_empty() { None } else { pill(g, text, Txt::new(12.5, WHITE).small(), (8.0, 3.7), 12.0, self.k) };
        (self.hole, self.hinted) = (hole, hinted);
        let changed = before.with(self.extent()).cross(self.all());
        self.compose(shot, changed);
        self.sheet.present(&self.back, (changed.left, changed.top, changed.w, changed.h));
    }

    /// Menyusun ulang satu bagian: layar yang digelapkan, lubang terang, bingkai, lalu tulisannya.
    fn compose(&mut self, shot: &Shot, part: Area) {
        let part = part.cross(self.all());
        let hole = self.hole.unwrap_or_default();
        let (stride, line) = (self.back.w as usize * 4, shot.area.w as usize * 4);
        let corner = (self.area.top - shot.area.top) as usize * line + (self.area.left - shot.area.left) as usize * 4;
        let lit = hole.cross(part);
        let (border, c) = (self.px(2.0).max(1), self.accent);
        let (outer, ink) = (hole.grown(border / 2), [c.b, c.g, c.r, 1.0].map(|v| (v * 255.0) as u8));
        let notes = [(self.label_at(), &self.label), (self.hint_at(), &self.hint)];
        let to = self.back.pixels_mut();
        for y in part.top..part.bottom() {
            let from = &shot.pixels[corner + y as usize * line..][..stride];
            let row = &mut to[y as usize * stride..][..stride];
            let span = |a: i32, b: i32| a as usize * 4..(b.max(a)) as usize * 4;
            let (a, b) = if y >= lit.top && y < lit.bottom() { (lit.left, lit.right()) } else { (part.right(), part.right()) };
            for r in [span(part.left, a), span(b, part.right())] {
                for (t, f) in row[r.clone()].chunks_exact_mut(4).zip(from[r].chunks_exact(4)) {
                    t.copy_from_slice(&[f[0] >> 1, f[1] >> 1, f[2] >> 1, 255]);
                }
            }
            for (t, f) in row[span(a, b)].chunks_exact_mut(4).zip(from[span(a, b)].chunks_exact(4)) {
                t.copy_from_slice(&[f[0], f[1], f[2], 255]);
            }
        }
        if hole.w > 0 {
            let inner = outer.grown(-border);
            for strip in [
                Area { h: border, ..outer },
                Area { top: inner.bottom(), h: border, ..outer },
                Area { w: border, ..outer },
                Area { left: inner.right(), w: border, ..outer },
            ] {
                let s = strip.cross(part);
                for y in s.top..s.bottom() {
                    to[y as usize * stride..][s.left as usize * 4..s.right() as usize * 4].chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&ink));
                }
            }
        }
        for (at, s) in notes {
            if let Some(s) = s {
                blend(to, stride, s, at, part);
            }
        }
    }
}

/// Menaruh gambar tembus pandang di atas piksel yang penuh, hanya di dalam `part`.
fn blend(to: &mut [u8], stride: usize, s: &Surface, at: Area, part: Area) {
    let (r, from) = (at.cross(part), s.pixels());
    for y in r.top..r.bottom() {
        let src = &from[((y - at.top) * s.w + r.left - at.left) as usize * 4..][..r.w as usize * 4];
        for (t, f) in to[y as usize * stride + r.left as usize * 4..].chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            let clear = 255 - f[3] as u32;
            (0..3).for_each(|c| t[c] = (f[c] as u32 + (t[c] as u32 * clear + 127) / 255).min(255) as u8);
        }
    }
}

/// Folder pilihan pengguna, atau folder Screenshots bawaan Windows.
fn folder(s: &Settings) -> String {
    if !s.capture_folder.is_empty() {
        return s.capture_folder.clone();
    }
    unsafe {
        let pictures = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DONT_VERIFY, None).ok().and_then(|p| {
            let text = p.to_string().ok();
            CoTaskMemFree(Some(p.0.cast()));
            text
        });
        format!("{}\\Screenshots", pictures.unwrap_or_else(|| r"C:".into()))
    }
}

/// Menyalin dan menyimpan satu tangkapan, di thread latar.
fn keep(owner: HWND, size: (u32, u32), px: &[u8], copy: bool, save: bool, folder: &str, name: &str) -> Done {
    let copied = copy
        && (0..5).any(|i| {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(60));
            }
            clip::write_image(owner, size, px)
        });
    let (mut file, mut error) = (None, None);
    if save || !copied {
        let path = Path::new(folder).join(name);
        let png = images::png(size, px).map_err(|e| e.message());
        match png.and_then(|png| std::fs::create_dir_all(folder).and_then(|_| std::fs::write(&path, png)).map_err(|e| e.to_string())) {
            Ok(()) => file = Some(path.display().to_string()),
            Err(e) => error = Some(e),
        }
    }
    let to = pixels::fit(size, 240);
    Done { size, copied, file, error, small: icons::picture(to.0, to.1, pixels::shrink(px, size, to)) }
}

/// Tulisan kecil jauh lebih mudah dikenali setelah diperbesar.
fn enlarged((w, h): (u32, u32), longest: u32) -> (u32, u32) {
    let wanted = if h < 60 { 3.0 } else if h < 1000 { 2.0 } else { 1.0 };
    let k = (longest as f64 / w.max(h) as f64).min(wanted);
    (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1))
}

fn read(size: (u32, u32), px: Vec<u8>) -> Option<String> {
    let to = enlarged(size, capture::longest());
    let px = if to == size { px } else { images::scale(size, &px, to).ok()? };
    capture::read_text(to, &px).ok().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

impl Capture {
    fn start(&mut self, a: &mut App, goal: Goal) {
        if self.busy || self.stage.is_some() || cfg!(test) {
            return;
        }
        self.busy = true;
        let windows = if goal == Goal::Whole { vec![] } else { capture::windows() };
        // Tangkapan layar lebih berguna tanpa notch, seperti pada laptop yang notch-nya memang fisik.
        let mine = [Some(a.hwnd().0 as isize), a.part::<Lyric>().and_then(Lyric::window)];
        self.hidden = mine.into_iter().flatten().filter(|_| !a.set.capture_shows_notch).collect();
        // Panel Pusat Kontrol yang sedang masuk lagi setelah ubin tangkapannya diklik.
        self.hidden.extend(a.leaving_shade());
        self.hidden.iter().for_each(|w| capture::hide(*w, true));
        let (link, wait) = (a.link(), !self.hidden.is_empty());
        std::thread::spawn(move || {
            if wait {
                std::thread::sleep(Duration::from_millis(70)); // menunggu Windows menggambar ulang layar tanpanya
            }
            link.send(crate::news::News::Part("tangkap", Box::new(News::Grabbed(capture::grab(), goal, windows))));
        });
    }

    /// Membekukan semua layar supaya pengguna bisa memilih.
    fn choose(&mut self, a: &App, shot: Shot, goal: Goal, windows: Vec<Area>) {
        let hint = t(if goal == Goal::Picture { "Seret untuk memilih area, klik untuk satu jendela, Enter untuk seluruh layar, Esc untuk batal." } else { "Seret area yang ada tulisannya. Esc untuk batal." });
        let previous = window::foreground();
        let overlays: Vec<Overlay> = window::monitors().iter().filter_map(|m| overlay(a.gfx(), &shot, Area { left: m.left, top: m.top, w: m.w, h: m.h }, m.dpi, &hint, a.th.accent)).collect();
        overlays.iter().for_each(|o| o.sheet.show(&o.back));
        if let Some(first) = overlays.first() {
            first.sheet.focus();
            self.stage = Some(Stage { shot, windows, overlays, goal, previous });
        }
    }

    fn finish(&mut self, a: &App, chosen: Option<Area>) {
        let Some(Stage { shot, overlays, goal, previous, .. }) = self.stage.take() else { return };
        drop(overlays);
        window::activate(previous);
        if let Some(area) = chosen {
            self.work(a, shot, area, goal);
        }
    }

    fn work(&self, a: &App, shot: Shot, area: Area, goal: Goal) {
        let (link, owner, s) = (a.link(), a.hwnd().0 as isize, &a.set);
        let (copy, save, folder) = (s.capture_copy, s.capture_save, folder(s));
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let Some((w, h, px)) = shot.crop(area) else { return };
            drop(shot);
            let news = match goal {
                Goal::Picture | Goal::Whole => News::Done(keep(HWND(owner as *mut _), (w, h), &px, copy, save, &folder, &file_name(clock::local()))),
                _ if capture::no_reader() => News::NoReader,
                _ => News::Read(read((w, h), px), goal),
            };
            link.send(crate::news::News::Part("tangkap", Box::new(news)));
        });
    }

    fn tell(&mut self, a: &mut App, d: Done, now: f64) {
        let title = match (d.copied, &d.file, &d.error) {
            (false, _, Some(_)) => "Tangkapan layar gagal disimpan",
            (true, Some(_), _) => "Tangkapan layar disalin dan disimpan",
            (true, None, _) => "Tangkapan layar disalin",
            _ => "Tangkapan layar disimpan",
        };
        let text = d.error.unwrap_or_else(|| format!("{} × {}", d.size.0, d.size.1));
        let actions = match d.file {
            Some(file) => {
                self.files.push(file);
                let n = self.files.len() as i64 - 1;
                vec![(t("Buka"), ("tangkap", "buka", n)), (t("Lihat di folder"), ("tangkap", "folder", n)), (t("Taruh di rak"), ("tangkap", "rak", n))]
            }
            None => vec![],
        };
        a.announce(Alert { sound: Some(AlertSound::None), image: Some(Badge::Shot(Arc::new(d.small))), actions, ..Alert::new("\u{E722}", t(title), text) }, now);
    }
    fn tell_text(&mut self, a: &mut App, text: Option<String>, goal: Goal, now: f64) {
        if let (Goal::Translate, Some(text)) = (goal, &text) {
            return a.translate(&text.clone());
        }
        let quiet = |title: &str, text: String| Alert { sound: Some(AlertSound::None), logged: false, ..Alert::new("\u{E8C8}", t(title), text) };
        let Some(text) = text else { return a.announce(quiet("Tidak ada tulisan yang terbaca", t("Coba pilih area yang lebih dekat ke tulisannya.")), now) };
        let title = if a.copy(&text) { "Teks disalin" } else { "Clipboard sedang dipakai aplikasi lain" };
        let line = text.replace('\n', " ");
        let short = line.char_indices().nth(140).map_or(line.clone(), |(i, _)| format!("{}…", &line[..i]));
        let actions = if a.has_page(Page::Translate) { vec![(t("Terjemahkan"), ("tangkap", "terjemahkan", 0))] } else { vec![] };
        a.announce(Alert { actions, ..quiet(title, short) }, now);
        self.text = Some((text, now + 60_000.0));
    }
}

/// "Tangkapan 2027-01-01 093005.png"
fn file_name(at: i64) -> String {
    let ((y, m, d), s) = (clock::date(clock::day_of(at)), at.rem_euclid(clock::DAY));
    format!("{} {y:04}-{m:02}-{d:02} {:02}{:02}{:02}.png", t("Tangkapan"), s / 3600, s / 60 % 60, s % 60)
}

fn overlay(g: &Gfx, shot: &Shot, area: Area, k: f32, hint: &str, accent: Color) -> Option<Overlay> {
    if shot.area.cross(area) != area {
        return None; // susunan layarnya berubah selagi ditangkap
    }
    let sheet = Sheet::new(&t("Pilih area layar"), false, true).ok()?;
    sheet.place(area.left, area.top, area.w, area.h);
    let mut o = Overlay { sheet, area, k, back: Surface::new(area.w, area.h).ok()?, hint: pill(g, hint, Txt::new(13.0, WHITE), (16.0, 9.0), 18.0, k), hinted: true, start: None, hole: None, label: None, accent };
    o.compose(shot, o.all());
    Some(o)
}

impl Stage {
    /// Jendela terdepan di titik ini, dipotong sebatas monitornya; letaknya dihitung dari sudut monitornya.
    fn window_at(&self, o: &Overlay, x: i32, y: i32) -> Option<Area> {
        let (x, y) = (x + o.area.left, y + o.area.top);
        self.windows.iter().find(|w| w.has(x, y)).map(|w| w.cross(o.area).moved(-o.area.left, -o.area.top))
    }
    fn moved(&mut self, g: &Gfx, i: usize, x: i32, y: i32) {
        let o = &self.overlays[i];
        let far = o.px(4.0);
        let dragging = o.start.is_some_and(|s| (x - s.0).abs() > far || (y - s.1).abs() > far);
        let (hole, text) = match o.start {
            Some(s) if dragging => {
                let r = between(s, (x, y)).cross(o.all());
                (Some(r), format!("{} × {}", r.w, r.h))
            }
            Some(_) => (o.hole, String::new()),
            None => (self.window_at(o, x, y), String::new()),
        };
        self.overlays[i].set(g, &self.shot, hole, &text, !dragging);
    }
    /// Pilihan saat tombol mouse-nya dilepas, dalam piksel layar.
    fn released(&mut self, i: usize, x: i32, y: i32) -> Option<Area> {
        let start = self.overlays[i].start.take()?;
        let o = &self.overlays[i];
        let far = o.px(4.0);
        let chosen = if (x - start.0).abs() > far && (y - start.1).abs() > far { between(start, (x, y)).cross(o.all()) } else { self.window_at(o, x, y).unwrap_or(o.all()) };
        Some(chosen.moved(o.area.left, o.area.top))
    }
}

fn between(a: (i32, i32), b: (i32, i32)) -> Area {
    Area { left: a.0.min(b.0), top: a.1.min(b.1), w: (a.0 - b.0).abs(), h: (a.1 - b.1).abs() }
}

impl Part for Capture {
    fn name(&self) -> &'static str {
        "tangkap"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
        let file = self.files.get(n as usize).cloned().unwrap_or_default();
        match what {
            "penuh" => self.start(a, Goal::Whole),
            "pilih" | "daerah" | "teks" => {
                a.leave_notch();
                self.start(a, if what != "teks" { Goal::Picture } else if n == 1 { Goal::Translate } else { Goal::Text });
            }
            "buka" => apps::open(&file, ""),
            "folder" => apps::open("explorer.exe", &format!("/select,\"{file}\"")),
            "rak" => a.shelve(&[file]),
            "bahasa" => apps::open("ms-settings:regionlanguage", ""),
            "terjemahkan" => {
                if let Some((text, _)) = self.text.take() {
                    a.translate(&text);
                }
            }
            "ganti-folder" => {
                if let Some(path) = shell::pick_folder_from(a.options_hwnd(), &t("Folder tangkapan layar"), &folder(&a.set)) {
                    a.change(|s| s.capture_folder = path);
                }
            }
            "folder-bawaan" => a.change(|s| s.capture_folder.clear()),
            _ => {}
        }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let Ok(news) = news.downcast::<News>() else { return };
        match *news {
            News::Grabbed(shot, goal, windows) => {
                self.busy = false;
                self.hidden.drain(..).for_each(|w| capture::hide(w, false));
                match shot {
                    None => a.announce(Alert::new("\u{E783}", t("Layar tidak bisa ditangkap"), t("Windows menolak permintaannya. Coba lagi.")), now),
                    Some(shot) if goal == Goal::Whole => {
                        let (x, y) = window::cursor();
                        let all: Vec<Area> = window::monitors().iter().map(|m| Area { left: m.left, top: m.top, w: m.w, h: m.h }).collect();
                        if let Some(area) = all.iter().find(|m| m.has(x, y)).or(all.first()) {
                            self.work(a, shot, *area, goal);
                        }
                    }
                    Some(shot) => self.choose(a, shot, goal, windows),
                }
            }
            News::Done(d) => self.tell(a, d, now),
            News::Read(text, goal) => self.tell_text(a, text, goal, now),
            News::NoReader => a.announce(
                Alert { logged: false, actions: vec![(t("Buka"), ("tangkap", "bahasa", 0))], ..Alert::new("\u{E783}", t("Pengenal teks Windows belum terpasang"), t("Tambahkan paket bahasa di Pengaturan Windows, lalu coba lagi.")) },
                now,
            ),
        }
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, _now: f64) -> bool {
        let Some(stage) = &mut self.stage else { return false };
        let Some(i) = stage.overlays.iter().position(|o| o.sheet.id() == id) else { return false };
        match pane {
            Pane::Down(x, y) | Pane::Double(x, y) => stage.overlays[i].start = Some((x, y)),
            Pane::Move(x, y) => {
                stage.overlays[i].sheet.track();
                stage.moved(a.gfx(), i, x, y);
            }
            Pane::Leave if stage.overlays[i].start.is_none() => {
                let hinted = stage.overlays[i].hinted;
                stage.overlays[i].set(a.gfx(), &stage.shot, None, "", hinted);
            }
            Pane::Up(x, y) => {
                if let Some(area) = stage.released(i, x, y) {
                    self.finish(a, Some(area));
                }
            }
            Pane::Right(..) | Pane::Close => self.finish(a, None),
            Pane::Key(k) if k == VK_ESCAPE.0 => self.finish(a, None),
            Pane::Key(k) if k == VK_RETURN.0 => {
                let area = stage.overlays[i].area;
                self.finish(a, Some(area));
            }
            // Beralih ke jendela lain berarti batal, supaya layar beku tidak pernah tertinggal.
            Pane::Blur if !stage.overlays.iter().any(|o| o.sheet.hwnd == window::foreground()) => self.finish(a, None),
            Pane::Paint => {
                let o = &stage.overlays[i];
                o.sheet.present(&o.back, (0, 0, o.back.w, o.back.h));
            }
            _ => {}
        }
        true
    }
    fn second(&mut self, _a: &mut App, now: f64) {
        if self.text.as_ref().is_some_and(|t| now >= t.1) {
            self.text = None;
        }
    }
    fn quit(&mut self, _a: &mut App) {
        self.stage = None;
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Tangkapan dan pencarian"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Tangkapan layar");
        r.toggle("Salin ke clipboard", s.capture_copy, |s, v| s.capture_copy = v);
        r.toggle("Simpan sebagai berkas", s.capture_save, |s, v| s.capture_save = v);
        r.toggle("Sertakan notch di gambar", s.capture_shows_notch, |s, v| s.capture_shows_notch = v);
        let path = if cfg!(test) { r"D:\Gambar\Screenshots".to_owned() } else { folder(s) };
        r.call(f("Folder: {0}", &[&path]), "Ganti folder", ("tangkap", "ganti-folder", 0));
        if !s.capture_folder.is_empty() {
            r.call("Folder bawaan Windows", "Pakai", ("tangkap", "folder-bawaan", 0));
        }
        r.head("Teks dari layar");
        r.call("Membaca tulisan di gambar, video, atau aplikasi", "Salin teks dari layar", ("tangkap", "teks", 0));
        r.note("Dikerjakan pengenal teks Windows di komputer ini, tanpa internet. Pintasannya bisa diganti di Pintasan keyboard.");
    }
}

/// Layar pilihan di atas gambar ini pada skala 1, untuk foto pembanding: saat menunjuk jendela `window`, lalu saat menyeret `drag`.
#[cfg(test)]
pub fn photos_on(a: &App, (w, h): (i32, i32), pixels: Vec<u8>, window: Area, drag: [(i32, i32); 2], save: &dyn Fn(&Surface, &str)) {
    let area = Area { left: 0, top: 0, w, h };
    let shot = Shot { area, pixels };
    let hint = t("Seret untuk memilih area, klik untuk satu jendela, Enter untuk seluruh layar, Esc untuk batal.");
    let o = overlay(a.gfx(), &shot, area, 1.0, &hint, a.th.accent).unwrap();
    let mut stage = Stage { shot, windows: vec![window], overlays: vec![o], goal: Goal::Picture, previous: HWND::default() };
    stage.moved(a.gfx(), 0, window.left + 50, window.top + 50);
    save(&stage.overlays[0].back, "tangkap-jendela");
    stage.overlays[0].start = Some(drag[0]);
    stage.moved(a.gfx(), 0, drag[1].0, drag[1].1);
    save(&stage.overlays[0].back, "tangkap-area");
}
/// Layar pilihan di atas gambar buatan; layar pengguna tidak ditangkap.
#[cfg(test)]
pub fn photos(a: &App, save: &dyn Fn(&Surface, &str)) {
    let (w, h) = (1500, 940);
    let area = Area { left: 0, top: 0, w, h };
    let pixels = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let window = (150..750).contains(&x) && (150..600).contains(&y);
            if window { if y < 190 { [70, 60, 60, 0] } else { [235, 240, 244, 0] } } else { [(150 - y / 8) as u8, (110 + x / 16) as u8, (70 + y / 12) as u8, 0] }
        })
        .collect();
    let shot = Shot { area, pixels };
    let hint = t("Seret untuk memilih area, klik untuk satu jendela, Enter untuk seluruh layar, Esc untuk batal.");
    let Some(o) = overlay(a.gfx(), &shot, area, 1.5, &hint, a.th.accent) else { return };
    let mut stage = Stage { shot, windows: vec![Area { left: 150, top: 150, w: 600, h: 450 }], overlays: vec![o], goal: Goal::Picture, previous: HWND::default() };
    save(&stage.overlays[0].back, "tangkap-mulai");
    stage.moved(a.gfx(), 0, 225, 225);
    save(&stage.overlays[0].back, "tangkap-jendela");
    stage.overlays[0].start = Some((300, 180));
    stage.moved(a.gfx(), 0, 780, 495);
    save(&stage.overlays[0].back, "tangkap-daerah");
    assert_eq!(stage.released(0, 780, 495), Some(Area { left: 300, top: 180, w: 480, h: 315 }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_berkas_dan_pembesaran() {
        let at = clock::days(2027, 1, 1) * clock::DAY + 9 * 3600 + 30 * 60 + 5;
        assert_eq!(file_name(at), "Tangkapan 2027-01-01 093005.png");
        assert_eq!(enlarged((400, 40), 10_000), (1200, 120));
        assert_eq!(enlarged((800, 600), 10_000), (1600, 1200));
        assert_eq!(enlarged((3000, 2000), 10_000), (3000, 2000));
        assert_eq!(enlarged((4000, 500), 2000), (2000, 250), "tidak melebihi batas pengenalnya");
    }

    #[test]
    fn kartu_hasil_tangkapan() {
        super::super::trial("tangkap", |a| {
            let file = std::path::Path::new(&a.folder()).join("a.png").display().to_string();
            std::fs::write(&file, "").unwrap();
            let done = |copied, file: Option<&String>, error: Option<&str>| Done { size: (640, 400), copied, file: file.cloned(), error: error.map(String::from), small: icons::picture(1, 1, vec![0; 4]) };
            let cases = [
                (done(true, Some(&file), None), "Tangkapan layar disalin dan disimpan", "640 × 400", 3),
                (done(true, None, None), "Tangkapan layar disalin", "640 × 400", 0),
                (done(false, Some(&file), None), "Tangkapan layar disimpan", "640 × 400", 3),
                (done(true, None, Some("penuh")), "Tangkapan layar disalin", "penuh", 0),
                (done(false, None, Some("penuh")), "Tangkapan layar gagal disimpan", "penuh", 0),
            ];
            for (d, title, text, actions) in cases {
                a.with::<Capture>(|c, a| c.tell(a, d, 0.0));
                let card = a.alert.take().unwrap();
                assert_eq!((card.title.as_str(), card.text.as_str(), card.actions.len()), (title, text, actions));
            }
            a.order(("tangkap", "rak", 0));
            assert!(std::fs::read_to_string(std::path::Path::new(&a.folder()).join("rak.json")).unwrap().contains("a.png"));
            a.with::<Capture>(|c, a| c.tell_text(a, None, Goal::Text, 0.0));
            assert_eq!(a.alert.take().unwrap().title, "Tidak ada tulisan yang terbaca");
            a.with::<Capture>(|c, a| {
                c.tell_text(a, Some(format!("baris\n{}", "é".repeat(200))), Goal::Text, 0.0);
                let card = a.alert.take().unwrap();
                assert!(card.text.starts_with("baris é") && card.text.chars().count() == 141 && !card.logged);
                c.second(a, 59_000.0);
                assert!(c.text.is_some());
                c.second(a, 60_000.0);
                assert!(c.text.is_none(), "isi layar tidak diingat lama-lama");
            });
        });
    }

    #[test]
    fn hasil_tangkapan_disimpan_ke_folder_pilihan() {
        let _ = unsafe { CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let dir = std::env::temp_dir().join(format!("hanzdeck-tangkap-{}", std::process::id()));
        let px = vec![120u8; 600 * 300 * 4];
        let d = keep(HWND::default(), (600, 300), &px, false, false, &dir.display().to_string(), "a.png");
        assert!(!d.copied && d.error.is_none(), "yang tidak disalin selalu disimpan");
        assert!(std::fs::read(d.file.unwrap()).unwrap().starts_with(&[0x89, b'P', b'N', b'G']));
        assert_eq!((d.small.w, d.small.h), (240, 120));
        std::fs::write(dir.join("berkas"), "").unwrap();
        let bad = keep(HWND::default(), (600, 300), &px, false, true, &dir.join("berkas").display().to_string(), "a.png");
        assert!(bad.file.is_none() && bad.error.is_some_and(|e| !e.is_empty()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
