//! Menu Mulai: sematan, semua aplikasi, dan pencarian. Bergaya klasik sebagai panel, atau laci selebar layar.
use super::{Part, dock_icons::dock_icon, glass, menu::Item, search::{self, Search}};
use crate::{
    Act, ScrollId,
    app::{App, Board, View},
    core::{
        docking::{AppMatch, FOLDER, KnownApp},
        start,
    },
    geom::{Rect, rect},
    gfx::{Gfx, Picture, Txt},
    lang::t,
    motion::Anim,
    news::News,
    options::{List, Rows},
    settings::{BarItem, DockItem, DockMaterial, Settings, StartLogo, StartPlace, StartSize, StartStyle},
    theme::Theme,
    ui::Ui,
    win::{
        apps, appwindows, icons,
        layer::{Layer, Level},
        media, places, shell, shortcuts, user,
        window::{self, Monitor, Pane},
    },
};
use std::{any::Any, cell::RefCell, collections::HashSet, sync::Arc};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Jarak menu dari tepi area kerja, dan ruang untuk geserannya saat muncul.
const EDGE: f32 = 10.0;
const FOOT: f32 = 56.0;
const SCROLL: ScrollId = ScrollId::Part("mulai");

/// Tombol yang membuka menunya: layarnya, letak tengahnya sebagai bagian dari lebar layar, dan apakah ia di bar atas.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub device: String,
    pub center: f32,
    pub from_top: bool,
}

#[derive(Clone)]
struct Entry {
    app: KnownApp,
    icon: String,
    arguments: String,
}

enum Row {
    Title(String),
    Note,
    /// Ikon besar berjajar, dari isi nomor sekian sampai sebelum sekian.
    Cells(usize, usize),
    Letter(String),
    Names(usize, usize),
}

enum Seen {
    Apps(Vec<KnownApp>),
    Pins(Vec<DockItem>),
    User(String, Option<Picture>),
}

#[derive(Default)]
pub struct Start {
    layer: Option<Layer>,
    board: Board,
    open: bool,
    fade: Option<Anim>,
    slide: Option<Anim>,
    monitor: Monitor,
    anchor: Option<Anchor>,
    /// Letak jendelanya dalam piksel, dan ukuran menunya tanpa skala.
    place: (i32, i32),
    size: (f32, f32),
    before: isize,
    /// Berapa kali lagi mencoba mengambil fokus, dan kapan.
    tries: (u8, f64),
    apps: Vec<KnownApp>,
    entries: Vec<Entry>,
    rows: Vec<(f32, f32, Row)>,
    glass: Option<Arc<Picture>>,
    user: Option<(String, Option<Picture>)>,
    at: Option<usize>,
    /// Kotak tiap isi yang terakhir ditata, untuk berpindah dengan panah.
    spots: RefCell<Vec<(usize, Rect)>>,
    stale: bool,
    /// Tombol Windows sedang ditahan, dan belum ada tombol lain yang ikut ditekan.
    held: Option<bool>,
    seeding: bool,
    outside: bool,
    /// Aplikasi yang sedang ditekan dan tempat tekanannya.
    press: Option<(usize, i32, i32)>,
}

fn act(what: &'static str, n: usize) -> Act {
    Act::Part("mulai", what, n as i64)
}

impl App {
    /// Membuka Menu Mulai di dekat tombolnya, atau menutupnya bila sudah terbuka.
    pub fn toggle_start(&mut self, anchor: Option<Anchor>) {
        let now = self.now();
        self.with::<Start>(|s, a| s.toggle(a, anchor, now));
    }
    /// Layar tempat menunya terbuka dari bar atas, supaya bar itu tidak bersembunyi.
    pub fn start_on_top(&self) -> Option<&str> {
        self.part::<Start>().filter(|s| s.open && s.anchor.as_ref().is_some_and(|x| x.from_top)).map(|s| s.monitor.device.as_str())
    }
}

impl Start {
    fn drawer(a: &App) -> bool {
        a.set.start_style == StartStyle::Drawer
    }
    fn panel(size: StartSize) -> (f32, f32) {
        match size {
            StartSize::Small => (500.0, 560.0),
            StartSize::Medium => (620.0, 660.0),
            StartSize::Large => (780.0, 740.0),
        }
    }
    /// Banyak kolom ikon besar, dan lebar selnya.
    fn grid(&self, a: &App) -> (usize, f32) {
        if Start::drawer(a) {
            let n = ((self.monitor.w as f32 / self.monitor.dpi.max(1.0) * 0.82 / 124.0) as usize).clamp(5, 12);
            return (n, 124.0);
        }
        let n = match a.set.start_size {
            StartSize::Small => 5,
            StartSize::Medium => 6,
            StartSize::Large => 8,
        };
        (n, (Start::panel(a.set.start_size).0 - 32.0) / n as f32)
    }
    fn theme(a: &App) -> (Theme, bool) {
        let light = glass::is_light(a, a.set.dock_theme);
        (if light == a.th.light { a.th } else { glass::theme(&a.set, light) }, light)
    }

    fn toggle(&mut self, a: &mut App, anchor: Option<Anchor>, now: f64) {
        if self.open {
            return self.dismiss(a, true, now);
        }
        let all = window::monitors();
        let at = window::cursor();
        let here = |m: &&Monitor| at.0 >= m.left && at.0 < m.left + m.w && at.1 >= m.top && at.1 < m.top + m.h;
        let anchor = anchor.or_else(|| {
            // Lewat keyboard, menunya muncul di atas tombolnya bila tombolnya ada di Dock atau bar.
            let device = all.iter().find(here)?.device.clone();
            a.start_button(&device)
        });
        let wanted = anchor.as_ref().and_then(|x| all.iter().find(|m| m.device == x.device));
        let Some(m) = wanted.or_else(|| all.iter().find(here)).or(all.first()).cloned() else { return };
        (self.monitor, self.anchor, self.before) = (m, anchor, window::foreground().0 as isize);
        if self.layer.is_none() {
            self.layer = Layer::new(&t("Menu Mulai"), Level::Top, true).ok();
        }
        self.board = Board::default();
        self.board.set_focus(Some(search::FIELD));
        a.set_field(search::FIELD, "");
        (self.open, self.at, self.outside, self.tries) = (true, None, false, (8, now));
        if let Some(apps) = apps::latest(&a.link(), "mulai") {
            self.apps = sorted(apps.iter().map(|x| KnownApp { name: x.name.clone(), target: x.target.clone(), path: x.path.clone() }));
        }
        a.with_part("cari", |p, a| p.opened(a, now));
        self.fill(a);
        self.locate(a);
        self.glass = if a.set.dock_material == DockMaterial::Glass { a.glass(&self.monitor.clone(), 100) } else { None };
        let from = if Start::drawer(a) { 0.0 } else if self.from_top() { -12.0 } else { 14.0 };
        (self.fade, self.slide) = (Some(Anim::from_to(now, 0.0, 1.0, a.ms(130.0))), Some(Anim::from_to(now, from, 0.0, a.ms(190.0))));
        self.paint(a, now);
        if let Some(l) = &self.layer {
            l.show(true);
            l.focus();
        }
        // Pertama kali, membaca sematan Windows bisa beberapa detik; menunya sudah tampil selama itu.
        if !a.set.start_seeded && !self.seeding && !cfg!(test) {
            self.seeding = true;
            let (link, folder) = (a.link(), a.store().0.clone());
            std::thread::spawn(move || {
                let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
                let all: Vec<KnownApp> = apps::installed().into_iter().map(|x| KnownApp { name: x.name, target: x.target, path: x.path }).collect();
                let known = AppMatch::new(all.iter().cloned());
                let mut seen = HashSet::new();
                let pins = start::read_layout(&user::start_layout(&folder)).into_iter().filter_map(|p| resolve(&p, &known, &all)).filter(|i| seen.insert(i.target.to_lowercase())).collect();
                link.send(News::Part("mulai", Box::new(Seen::Pins(pins))));
            });
        }
        if self.user.is_none() && !cfg!(test) {
            let link = a.link();
            std::thread::spawn(move || {
                let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
                let (name, picture) = user::read();
                let picture = picture.and_then(|p| media::decode(&p, 64).ok()).map(|(w, h, px)| icons::picture(w, h, px));
                link.send(News::Part("mulai", Box::new(Seen::User(name, picture))));
            });
        }
    }
    fn from_top(&self) -> bool {
        self.anchor.as_ref().is_some_and(|x| x.from_top)
    }
    /// `back` berarti fokus kembali ke jendela yang tadi dipakai.
    fn dismiss(&mut self, a: &mut App, back: bool, now: f64) {
        if !std::mem::take(&mut self.open) {
            return;
        }
        if back {
            appwindows::hand_back(self.before);
        }
        let from = self.fade.map_or(1.0, |x| x.at(now));
        self.fade = Some(Anim::from_to(now, from, 0.0, a.ms(110.0)));
        a.with_part("cari", |p, a| p.closed(a, now));
    }

    /// Menyusun isinya: sematan, lalu semua aplikasi.
    fn fill(&mut self, a: &App) {
        let (columns, _) = self.grid(a);
        let drawer = Start::drawer(a);
        let pins = &a.set.start_pins;
        let mut all: Vec<Entry> = pins.iter().map(|p| Entry { app: KnownApp { name: p.name.clone(), target: p.target.clone(), path: p.program.clone() }, icon: p.icon.clone(), arguments: p.arguments.clone() }).collect();
        let (mut rows, mut y) = (vec![], 0.0f32);
        let mut push = |tall: f32, row: Row| {
            rows.push((y, tall, row));
            y += tall;
        };
        let cell = if drawer { 116.0 } else { 82.0 };
        push(35.0, Row::Title(t("Disematkan")));
        if pins.is_empty() {
            push(29.0, Row::Note);
        }
        for from in (0..pins.len()).step_by(columns) {
            push(cell, Row::Cells(from, (from + columns).min(pins.len())));
        }
        push(35.0, Row::Title(t("Semua aplikasi")));
        let base = all.len();
        let plain = |app: &KnownApp| Entry { app: app.clone(), icon: String::new(), arguments: String::new() };
        if drawer {
            all.extend(self.apps.iter().map(plain));
            for from in (base..all.len()).step_by(columns) {
                push(cell, Row::Cells(from, (from + columns).min(all.len())));
            }
        } else {
            let across = if a.set.start_size == StartSize::Large { 3 } else { 2 };
            let mut i = 0;
            while i < self.apps.len() {
                let letter = start::letter(&self.apps[i].name);
                let end = self.apps[i..].iter().position(|x| start::letter(&x.name) != letter).map_or(self.apps.len(), |n| i + n);
                push(31.0, Row::Letter(letter));
                for from in (i..end).step_by(across) {
                    push(38.0, Row::Names(base + from, base + (from + across).min(end)));
                }
                all.extend(self.apps[i..end].iter().map(plain));
                i = end;
            }
        }
        (self.entries, self.rows, self.stale) = (all, rows, true);
    }

    /// Letak dan ukuran jendelanya, menurut tombol, pilihan pengguna, dan area kerja layarnya.
    fn locate(&mut self, a: &App) {
        let (m, k) = (&self.monitor, self.monitor.dpi);
        if Start::drawer(a) {
            (self.place, self.size) = ((m.left, m.top), (m.w as f32 / k, m.h as f32 / k));
            return;
        }
        let (l, top, r, b) = m.work;
        let (wide, tall) = ((r - l) as f32 / k, (b - top) as f32 / k);
        let (width, height) = Start::panel(a.set.start_size);
        // Jika bar tidak memesan ruang, menu tetap mulai di bawahnya.
        let inset = if self.from_top() { (a.set.bar_height as f32 - (top - m.top) as f32 / k).max(0.0) } else { 0.0 };
        let height = height.min(tall - inset - 24.0);
        let center = match (a.set.start_place, &self.anchor) {
            (StartPlace::Left, _) => 0.0,
            (StartPlace::Right, _) => wide,
            (StartPlace::Auto, Some(x)) => x.center * m.w as f32 / k - (l - m.left) as f32 / k,
            _ => wide / 2.0,
        };
        let last = (wide - width - EDGE).max(EDGE);
        // Tombol di bar atas ada di pojok; menunya rata kiri dengan tombolnya.
        let left = if self.from_top() && a.set.start_place == StartPlace::Auto { center - 24.0 } else { center - width / 2.0 }.clamp(EDGE, last);
        let y = if self.from_top() { EDGE + inset } else { tall - height - EDGE };
        self.place = (l + (left * k).round() as i32, top + (y * k).round() as i32);
        self.size = (width, height);
    }

    fn view(&self) -> View {
        (self.monitor.dpi, 0.0, 0.0)
    }
    fn paint(&mut self, a: &mut App, now: f64) {
        self.stale = false;
        let Some(mut layer) = self.layer.take() else { return };
        let k = self.monitor.dpi;
        if let Some(s) = layer.take((self.size.0 * k).round() as i32, (self.size.1 * k).round() as i32) {
            let mut board = std::mem::take(&mut self.board);
            let (th, light) = Start::theme(a);
            a.draw_board(&mut board, self.view(), &s, th, |a, ui| self.draw(a, ui, light));
            self.board = board;
            self.send(&mut layer, s, now);
        }
        self.layer = Some(layer);
    }
    /// Muncul dan hilang hanya menggeser dan memudarkan gambar yang sudah jadi.
    fn send(&self, layer: &mut Layer, s: crate::gfx::Surface, now: f64) {
        let (fade, slide) = (self.fade.map_or(1.0, |x| x.at(now)), self.slide.map_or(0.0, |x| x.at(now)));
        layer.present(s, self.place.0, self.place.1 + (slide * self.monitor.dpi).round() as i32, fade);
    }

    fn draw(&self, a: &App, ui: &mut Ui, light: bool) {
        let (drawer, k, m) = (Start::drawer(a), self.monitor.dpi, &self.monitor);
        let whole = rect(0.0, 0.0, self.size.0, self.size.1);
        let screen = rect((m.left - self.place.0) as f32 / k, (m.top - self.place.1) as f32 / k, m.w as f32 / k, m.h as f32 / k);
        // Cukup pekat supaya puluhan nama aplikasi tetap mudah dibaca di atas wallpaper apa pun.
        let share = if self.glass.is_none() { 1.0 } else if drawer { 0.62 } else { 0.8 };
        ui.g.plate(whole, if drawer { 0.0 } else { 20.0 }, self.glass.as_deref().map(|p| (p, screen)), glass::base(light).fade(share), light, !drawer);
        let (columns, cell) = self.grid(a);
        let searching = a.part::<Search>().is_some_and(|s| !s.empty());
        let (field, body) = if drawer {
            let side = ((whole.w - columns as f32 * cell) / 2.0).max(48.0);
            let (top, bottom) = ((m.work.1 - m.top) as f32 / k + 64.0, ((m.top + m.h - m.work.3) as f32 / k + 24.0).max(24.0));
            let field = rect(whole.cx() - 230.0, top, 460.0, 40.0);
            (field, rect(side, field.bottom() + 20.0, whole.w - 2.0 * side, whole.h - field.bottom() - 20.0 - bottom))
        } else {
            (rect(16.0, 16.0, whole.w - 32.0, 40.0), rect(16.0, 64.0, whole.w - 24.0, whole.h - 64.0 - FOOT))
        };
        a.paint_field_sized(ui, field, search::FIELD, &t("Cari aplikasi, berkas, atau pengaturan"), 15.0, 14.0);
        if searching {
            let list = if drawer { rect(body.cx() - 310.0, body.y, 620.0, body.h) } else { rect(body.x, body.y, whole.w - 32.0, body.h) };
            ui.scroll(list, ScrollId::Part("mulai.hasil"), |ui, r| a.part::<Search>().map_or(0.0, |s| s.paint_list(a, ui, r)));
        } else {
            ui.scroll(body, SCROLL, |ui, r| self.list(a, ui, r, body, drawer, columns, cell));
        }
        if !drawer {
            self.foot(ui, rect(16.0, whole.h - FOOT, whole.w - 28.0, FOOT));
        }
    }
    fn list(&self, a: &App, ui: &mut Ui, r: Rect, seen: Rect, drawer: bool, columns: usize, cell: f32) -> f32 {
        let g = ui.g;
        let mut spots = vec![];
        for (y, tall, row) in &self.rows {
            let line = rect(r.x, r.y + y, r.w, *tall);
            let visible = line.bottom() > seen.y && line.y < seen.bottom();
            match row {
                Row::Title(text) if visible => ui.text(text, rect(line.x + 10.0, line.y + 10.0, line.w - 20.0, 19.0), ui.strong(14.0)),
                Row::Note if visible => ui.text(&t("Klik kanan aplikasi di bawah, lalu pilih Sematkan."), rect(line.x + 10.0, line.y + 2.0, line.w - 20.0, 17.0), ui.dim(13.0)),
                Row::Letter(text) if visible => ui.text(text, rect(line.x + 12.0, line.y + 10.0, 60.0, 17.0), Txt::new(13.0, ui.th.accent_text).bold()),
                Row::Cells(from, to) => {
                    for i in *from..*to {
                        let b = rect(line.x + (i - from) as f32 * cell, line.y, cell, *tall);
                        spots.push((i, b));
                        if visible {
                            self.spot(ui, b, i);
                            if self.entries[i].app.name.chars().count() > 14 {
                                ui.tip(b, &self.entries[i].app.name, false);
                            }
                            let side = if drawer { 56.0 } else { 36.0 };
                            let top = b.cy() - (side + if drawer { 9.0 + 17.0 } else { 7.0 + 16.0 }) / 2.0;
                            self.icon(a, g, i, rect(b.cx() - side / 2.0, top, side, side));
                            let size = if drawer { 13.0 } else { 12.0 };
                            ui.text(&self.entries[i].app.name, rect(b.x + 6.0, top + side + if drawer { 9.0 } else { 7.0 }, b.w - 12.0, 17.0), ui.plain(size).center());
                        }
                    }
                }
                Row::Names(from, to) => {
                    let wide = (columns as f32 * cell) / if a.set.start_size == StartSize::Large { 3.0 } else { 2.0 };
                    for i in *from..*to {
                        let b = rect(line.x + (i - from) as f32 * wide, line.y, wide, *tall);
                        spots.push((i, b));
                        if visible {
                            self.spot(ui, b, i);
                            self.icon(a, g, i, rect(b.x + 12.0, b.cy() - 12.0, 24.0, 24.0));
                            ui.text(&self.entries[i].app.name, rect(b.x + 46.0, b.y, b.w - 54.0, b.h), ui.plain(13.5));
                        }
                    }
                }
                _ => {}
            }
        }
        // Letaknya disimpan tanpa geseran, jadi tetap benar setelah digulir.
        for s in &mut spots {
            s.1 = s.1.moved(0.0, -r.y);
        }
        *self.spots.borrow_mut() = spots;
        self.rows.last().map_or(0.0, |r| r.0 + r.1) + 8.0
    }
    fn spot(&self, ui: &mut Ui, b: Rect, i: usize) {
        ui.row(b, self.at == Some(i), act("pilih", i));
        ui.right(b, act("menu", i));
    }
    fn icon(&self, a: &App, g: &Gfx, i: usize, r: Rect) {
        let e = &self.entries[i];
        let pixels = (r.w * self.monitor.dpi.max(1.25)).ceil() as u32;
        if let Some(p) = dock_icon(a, &e.app.target, &e.app.name, &e.icon, pixels) {
            g.picture(&p, icons::inside(&p, r), 0.0);
        }
    }
    fn foot(&self, ui: &mut Ui, mut r: Rect) {
        let fg = ui.th.fg;
        for (icon, name, what) in [("\u{E7E8}", "Daya", "daya"), ("\u{E713}", "Pengaturan Windows", "atur"), ("\u{E896}", "Unduhan", "unduhan"), ("\u{E8A5}", "Dokumen", "dokumen")] {
            let b = r.cut_right(38.0);
            ui.icon_button(rect(b.x, b.cy() - 18.0, 38.0, 36.0), icon, 15.0, fg, &t(name), act(what, 0), true);
        }
        let Some((name, picture)) = &self.user else { return };
        let wide = ui.g.width(name, ui.plain(13.5)).min(r.w - 70.0);
        let b = rect(r.x, r.cy() - 19.0, wide + 56.0, 38.0);
        ui.row(b, false, act("akun", 0));
        let face = rect(b.x + 6.0, b.cy() - 15.0, 30.0, 30.0);
        match picture {
            Some(p) => ui.g.picture(p, face, 15.0),
            None => {
                ui.g.fill(face, 15.0, ui.th.soft);
                ui.text(&name.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default(), face, ui.strong(14.0).center());
            }
        }
        ui.text(name, rect(face.right() + 10.0, b.y, wide + 2.0, b.h), ui.plain(13.5));
    }

    /// Berpindah dengan panah, ke isi terdekat di arah itu.
    fn step_to(&mut self, key: VIRTUAL_KEY) {
        let spots = self.spots.borrow();
        let Some(now) = self.at.and_then(|i| spots.iter().find(|s| s.0 == i)) else {
            let first = spots.first().map(|s| s.0);
            drop(spots);
            self.at = if key == VK_DOWN { first } else { None };
            return self.reveal();
        };
        let at = spots.iter().position(|s| s.0 == now.0).unwrap_or(0);
        let next = match key {
            VK_RIGHT => spots.get(at + 1),
            VK_LEFT => at.checked_sub(1).and_then(|i| spots.get(i)),
            _ => {
                let down = key == VK_DOWN;
                let far = |r: &Rect| ((r.cy() - now.1.cy()).abs(), (r.cx() - now.1.cx()).abs());
                let other = spots.iter().filter(|s| if down { s.1.y > now.1.y + 1.0 } else { s.1.y < now.1.y - 1.0 });
                other.min_by(|a, b| far(&a.1).partial_cmp(&far(&b.1)).unwrap_or(std::cmp::Ordering::Equal))
            }
        };
        let next = next.map(|s| s.0);
        let gone = next.is_none() && key == VK_UP;
        drop(spots);
        // Dari baris teratas, panah atas kembali ke kolom pencarian.
        self.at = if gone { None } else { next.or(self.at) };
        self.reveal();
    }
    fn reveal(&mut self) {
        let Some(r) = self.at.and_then(|i| self.spots.borrow().iter().find(|s| s.0 == i).map(|s| s.1)) else { return };
        let body = self.size.1 - 64.0 - FOOT;
        let now = self.board.scrolled_to(SCROLL);
        if r.y < now + 40.0 {
            self.board.scroll_to(SCROLL, (r.y - 40.0).max(0.0));
        } else if r.bottom() > now + body {
            self.board.scroll_to(SCROLL, r.bottom() - body + 8.0);
        }
    }

    fn menu(&mut self, a: &mut App, i: usize, at: (i32, i32)) {
        let Some(e) = self.entries.get(i) else { return };
        let call = |what: &'static str| ("mulai", what, i as i64);
        let pin = a.set.start_pins.iter().position(|p| p.target.eq_ignore_ascii_case(&e.app.target));
        let mut items = vec![Item::title(&e.app.name), Item::new("\u{E8A7}", t("Buka"), call("pilih"))];
        match pin {
            Some(n) => {
                items.push(Item::new("\u{E77A}", t("Lepas sematan"), call("lepas")));
                if n > 0 {
                    items.push(Item::new("\u{E72B}", t("Pindah ke depan"), call("depan")));
                }
            }
            None => items.push(Item::new("\u{E718}", t("Sematkan"), call("sematkan"))),
        }
        if a.set.dock_items.iter().all(|d| d.target != e.app.target) {
            items.push(Item::new("\u{E90E}", t("Sematkan di Dock"), call("dock")));
        }
        if !e.app.path.is_empty() {
            items.push(Item::new("\u{E838}", t("Buka lokasi berkas"), call("lokasi")));
        }
        items.push(Item::new("\u{E74D}", t("Copot aplikasi"), call("copot")));
        a.open_menu(items, at, false);
    }
    fn launch(&mut self, a: &mut App, target: &str, arguments: &str, now: f64) {
        self.dismiss(a, false, now);
        apps::open(target, arguments);
    }
}

/// Aplikasi untuk sebuah sematan Windows; None bila sudah tidak terpasang.
fn resolve(pin: &start::StartPin, known: &AppMatch, all: &[KnownApp]) -> Option<DockItem> {
    if !pin.id.is_empty() {
        let target = format!("{FOLDER}{}", pin.id);
        return all.iter().find(|x| x.target.eq_ignore_ascii_case(&target)).map(|x| DockItem::app(&x.name, &x.target));
    }
    let file = start::expand(&pin.link);
    if !std::path::Path::new(&file).exists() {
        return None;
    }
    let link = shortcuts::read(&file);
    Some(known.pin(&link.name, &link.path, &link.id, &link.target, &link.arguments))
}

/// Semua aplikasi menurut hurufnya; angka dan simbol lebih dulu.
fn sorted(all: impl Iterator<Item = KnownApp>) -> Vec<KnownApp> {
    let mut seen = HashSet::new();
    let mut list: Vec<KnownApp> = all.filter(|x| !start::is_noise(&x.name) && seen.insert((x.name.clone(), x.target.clone()))).collect();
    list.sort_by_cached_key(|x| {
        let letter = start::letter(&x.name);
        (letter != "#", letter, x.name.to_lowercase())
    });
    list
}

impl Part for Start {
    fn name(&self) -> &'static str {
        "mulai"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let i = n.max(0) as usize;
        match what {
            "buka" => return self.toggle(a, None, now),
            "tutup" => return self.dismiss(a, true, now),
            "pilih" => {
                if let Some(e) = self.entries.get(i).cloned() {
                    self.launch(a, &e.app.target, &e.arguments, now);
                }
            }
            "menu" => self.menu(a, i, window::cursor()),
            "lepas" | "depan" => {
                let Some(target) = self.entries.get(i).map(|e| e.app.target.clone()) else { return };
                let front = what == "depan";
                a.change(|s| {
                    if let Some(at) = s.start_pins.iter().position(|p| p.target.eq_ignore_ascii_case(&target)) {
                        let pin = s.start_pins.remove(at);
                        if front {
                            s.start_pins.insert(0, pin);
                        }
                    }
                });
            }
            "sematkan" => {
                if let Some(app) = self.entries.get(i).map(|e| e.app.clone()) {
                    a.change(|s| s.start_pins.push(DockItem { program: app.path, ..DockItem::app(&app.name, &app.target) }));
                }
            }
            "dock" => {
                if let Some(app) = self.entries.get(i).map(|e| e.app.clone()) {
                    super::dock::pin_to_dock(a, &app.name, &app.target, &app.path);
                }
            }
            "tambah" => a.pick_app(|a, item| a.change(|s| s.start_pins.push(DockItem::app(&item.name, &item.target)))),
            "lokasi" => {
                if let Some(path) = self.entries.get(i).map(|e| e.app.path.clone()) {
                    self.launch(a, "explorer.exe", &format!("/select,\"{path}\""), now);
                }
            }
            "copot" => self.launch(a, "ms-settings:appsfeatures", "", now),
            "ulang" => {
                a.change(|s| (s.start_pins, s.start_seeded) = (vec![], false));
                a.say(t("Sematannya diambil saat menu ini dibuka lagi."), None);
            }
            "gambar" => {
                if let Some(p) = shell::pick_file(a.options_hwnd(), &t("Pilih gambar"), (&t("Gambar"), "*.svg;*.png;*.ico;*.webp;*.jpg")) {
                    a.change(|s| s.start_image = p);
                }
            }
            "akun" => self.launch(a, "ms-settings:yourinfo", "", now),
            "atur" => self.launch(a, "ms-settings:", "", now),
            "unduhan" => self.launch(a, &places::downloads(), "", now),
            "dokumen" => self.launch(a, &places::documents(), "", now),
            "daya" => {
                let mut items = vec![Item::title(t("Daya"))];
                items.extend(super::menu::power_items());
                a.open_menu(items, window::cursor(), true);
            }
            _ => {}
        }
        self.stale = true;
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(layer) = self.layer.take() else { return false };
        if layer.id() != id {
            self.layer = Some(layer);
            return false;
        }
        let searching = a.part::<Search>().is_some_and(|s| !s.empty());
        let ran = a.part::<Search>().map_or(0, |s| s.ran);
        match pane {
            Pane::Close => self.dismiss(a, true, now),
            Pane::Key(_) if !self.open => {}
            Pane::Key(k) if !searching && (VIRTUAL_KEY(k) == VK_ESCAPE) => self.dismiss(a, true, now),
            Pane::Key(k) if !searching && (matches!(VIRTUAL_KEY(k), VK_UP | VK_DOWN) || self.at.is_some() && matches!(VIRTUAL_KEY(k), VK_LEFT | VK_RIGHT)) => self.step_to(VIRTUAL_KEY(k)),
            Pane::Key(k) if !searching && self.at.is_some() && matches!(VIRTUAL_KEY(k), VK_RETURN | VK_APPS) => {
                let i = self.at.unwrap_or(0);
                if VIRTUAL_KEY(k) == VK_RETURN {
                    a.order(("mulai", "pilih", i as i64));
                } else {
                    let r = self.spots.borrow().iter().find(|s| s.0 == i).map_or(rect(0.0, 0.0, 0.0, 0.0), |s| s.1);
                    let (k, y) = (self.monitor.dpi, 64.0 + r.bottom() - self.board.scrolled_to(SCROLL));
                    self.menu(a, i, (self.place.0 + ((16.0 + r.x + 20.0) * k) as i32, self.place.1 + (y * k) as i32));
                }
            }
            pane => {
                let (mut board, view) = (std::mem::take(&mut self.board), self.view());
                let empty = matches!(pane, Pane::Up(x, y) if !board.hits_at(view, x, y));
                match pane {
                    Pane::Down(x, y) => {
                        let on = board.act_at(view, x, y);
                        self.press = if let Some(Act::Part("mulai", "pilih", n)) = on { Some((n as usize, x, y)) } else { None };
                    }
                    // Aplikasinya bisa diseret ke Dock untuk disematkan.
                    Pane::Move(x, y) => {
                        let far = |p: &(usize, i32, i32)| ((x - p.1) as f32).hypot((y - p.2) as f32) >= 8.0 * view.0;
                        if let Some(e) = self.press.take_if(|p| far(p)).and_then(|p| self.entries.get(p.0)) {
                            board.let_go();
                            a.carry_app(&e.app.name, &e.app.target);
                        }
                    }
                    Pane::Up(..) => self.press = None,
                    _ => {}
                }
                // Klik di tempat kosong tidak melepas kolom ketiknya: mengetik selalu mencari.
                a.board_input(&mut board, view, &layer, pane);
                board.set_focus(Some(search::FIELD));
                self.board = board;
                if Start::drawer(a) && empty && !searching {
                    self.dismiss(a, true, now);
                }
                if matches!(pane, Pane::Char(_)) {
                    self.at = None;
                }
            }
        }
        self.layer = Some(layer);
        // Hasil pencarian baru saja dibuka.
        if a.part::<Search>().is_some_and(|s| s.ran != ran) {
            self.dismiss(a, false, now);
        }
        self.stale = true;
        true
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.layer.is_none() {
            return;
        }
        let fading = self.fade.is_some_and(|x| x.moving(now)) || self.slide.is_some_and(|x| x.moving(now));
        if !self.open && !fading {
            self.layer = None;
            (self.entries, self.rows, self.glass) = (vec![], vec![], None);
            return;
        }
        if self.open && !cfg!(test) {
            let mine = self.layer.as_ref().map_or(0, |l| l.id());
            let front = window::foreground().0 as isize;
            if self.tries.0 > 0 && now >= self.tries.1 {
                // Windows menolak memindahkan fokus selama aplikasi lain sedang membuka menunya; dicoba lagi setelah menunya tertutup.
                if front == mine || front == 0 {
                    self.tries.0 = 0;
                } else {
                    self.tries = (self.tries.0 - 1, now + 30.0);
                    shell::press(&[VIRTUAL_KEY(0xE8)]);
                    if let Some(l) = &self.layer {
                        l.focus();
                    }
                    if self.tries.0 == 0 {
                        return self.dismiss(a, false, now);
                    }
                }
            }
            // Klik di Dock, bar, atau notch tidak mengambil fokus dari menu ini. Menunya baru ditutup setelah kliknya selesai:
            // bila yang diklik tombol Menu Mulai, tombol itu sendiri yang menutupnya.
            let down = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| window::held_now(*k));
            if down {
                let (x, y) = window::cursor();
                let k = self.monitor.dpi;
                let inside = x >= self.place.0 && y >= self.place.1 && x < self.place.0 + (self.size.0 * k) as i32 && y < self.place.1 + (self.size.1 * k) as i32;
                self.outside |= !inside && !a.menu_open();
            } else if std::mem::take(&mut self.outside) {
                return self.dismiss(a, false, now);
            }
        }
        if self.stale {
            self.paint(a, now);
        } else if fading
            && let Some(mut l) = self.layer.take()
        {
            let k = self.monitor.dpi;
            if let Some(s) = l.take((self.size.0 * k).round() as i32, (self.size.1 * k).round() as i32) {
                self.send(&mut l, s, now);
            }
            self.layer = Some(l);
        }
    }
    fn moving(&self, now: f64) -> bool {
        self.layer.is_some() && (self.stale || self.fade.is_some_and(|x| x.moving(now)) || self.slide.is_some_and(|x| x.moving(now)))
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        self.layer.is_some().then_some(now + 40.0)
    }
    fn second(&mut self, _a: &mut App, _now: f64) {
        // Kursor ketiknya berkedip.
        self.stale |= self.open;
    }
    fn foreground(&mut self, a: &mut App, hwnd: isize, now: f64) {
        let mine = self.layer.as_ref().map_or(0, |l| l.id());
        if self.open && self.tries.0 == 0 && hwnd != mine && !a.menu_open() {
            self.dismiss(a, false, now);
        }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let news = match news.downcast::<Seen>() {
            Ok(seen) => {
                match *seen {
                    Seen::Apps(all) => {
                        if all != self.apps {
                            self.apps = all;
                            self.fill(a);
                        }
                    }
                    Seen::Pins(pins) => {
                        self.seeding = false;
                        a.change(|s| {
                            s.start_seeded = true;
                            if s.start_pins.is_empty() {
                                s.start_pins = pins;
                            }
                        });
                    }
                    Seen::User(name, picture) => self.user = Some((name, picture)),
                }
                self.stale = true;
                return;
            }
            Err(news) => news,
        };
        if news.is::<apps::Changed>() {
            if let Some(all) = apps::latest(&a.link(), "mulai") {
                let all = sorted(all.iter().map(|x| KnownApp { name: x.name.clone(), target: x.target.clone(), path: x.path.clone() }));
                self.heard(a, Box::new(Seen::Apps(all)), now);
            }
        } else if news.is::<icons::Ready>() {
            self.stale = true;
        }
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, _now: f64) {
        let look = |s: &Settings| (s.start_style, s.start_place, s.start_size, s.dock_theme, s.dock_material, s.start_pins.clone());
        if self.open && look(before) != look(&a.set) {
            self.fill(a);
            self.locate(a);
        }
    }
    /// Menu Mulai Windows hanya terbuka bila tidak ada tombol lain selama tombol Windows ditahan. Satu tombol kosong cukup untuk
    /// mencegahnya, tanpa memblokir apa pun: Win+E, Win+D, dan pintasan lain tetap bekerja.
    fn raw_key(&mut self, a: &mut App, key: u16, down: bool, now: f64) {
        const NONE: u16 = 0xE8;
        if !a.set.start_windows_key {
            return;
        }
        if key == VK_LWIN.0 || key == VK_RWIN.0 {
            if down && self.held.is_none() {
                // Ctrl, Shift, atau Alt yang sudah ditahan berarti kombinasi untuk aplikasi lain.
                let alone = ![VK_CONTROL, VK_SHIFT, VK_MENU].iter().any(|k| window::held_now(*k)) && !a.fullscreen();
                self.held = Some(alone);
                if alone && !cfg!(test) {
                    shell::press(&[VIRTUAL_KEY(NONE)]);
                }
            } else if !down && self.held.take() == Some(true) {
                self.toggle(a, None, now);
            }
        } else if down && key != NONE && self.held.is_some() {
            self.held = Some(false);
        }
    }
    fn sections(&self) -> &'static [&'static str] {
        &["Menu Mulai"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        rows(a, r);
    }
}

fn rows(a: &App, r: &mut Rows) {
    let s = &a.set;
    r.head("Menu Mulai");
    r.call("Aplikasi tersemat, semua aplikasi, dan pencarian", "Buka", ("mulai", "buka", 0));
    r.toggle("Tombol Windows membuka menu ini", s.start_windows_key, |s, v| s.start_windows_key = v);
    r.note("Pintasan lain seperti Win+E dan Win+D tetap bekerja. Di aplikasi layar penuh, tombol Windows dibiarkan membuka menu bawaan.");
    r.choice("Gaya", &[("Klasik", StartStyle::Classic), ("Laci selebar layar", StartStyle::Drawer)], s.start_style, |s, v| s.start_style = v);
    r.choice("Letak", &[("Di dekat tombolnya", StartPlace::Auto), ("Kiri", StartPlace::Left), ("Tengah", StartPlace::Center), ("Kanan", StartPlace::Right)], s.start_place, |s, v| s.start_place = v);
    r.choice("Ukuran", &[("Kecil", StartSize::Small), ("Sedang", StartSize::Medium), ("Besar", StartSize::Large)], s.start_size, |s, v| s.start_size = v);
    r.note("Letak dan ukuran hanya berlaku untuk gaya klasik.");
    r.choice("Logo tombol", &[("HanzDeck", StartLogo::Lekuk), ("Windows", StartLogo::Windows), ("Kisi titik", StartLogo::Grid), ("Gambar sendiri", StartLogo::Image)], s.start_logo, |s, v| s.start_logo = v);
    if s.start_logo == StartLogo::Image {
        let name = s.start_image.rsplit(['\\', '/']).next().unwrap_or_default();
        r.call(if name.is_empty() { t("Gambar logo") } else { name.to_owned() }, if name.is_empty() { "Pilih gambar" } else { "Ganti gambar" }, ("mulai", "gambar", 0));
    }
    r.head("Sematan");
    for (i, p) in s.start_pins.iter().enumerate() {
        r.listed(&p.name, List::Pins, i, |s, i| drop(s.start_pins.remove(i)));
    }
    r.call("Aplikasi, berkas, folder, atau alamat web", "Tambah sematan", ("mulai", "tambah", 0));
    r.call("Samakan dengan Menu Mulai Windows", "Ambil ulang", ("mulai", "ulang", 0));
}

impl App {
    /// Tombol Menu Mulai di layar ini: di Dock, atau di bar atas.
    fn start_button(&self, device: &str) -> Option<Anchor> {
        if let Some(center) = self.dock_start(device) {
            return Some(Anchor { device: device.into(), center, from_top: false });
        }
        (self.set.bar_on && self.set.bar_left.contains(&BarItem::Logo)).then(|| Anchor { device: device.into(), center: 0.0, from_top: true })
    }
}

#[cfg(test)]
impl Start {
    /// Gambar menunya dengan isi karangan.
    pub fn photo(&mut self, a: &mut App, text: &str) -> Option<crate::gfx::Surface> {
        self.monitor = Monitor { device: "uji".into(), w: 1920, h: 1080, work: (0, 48, 1920, 1000), dpi: 1.5, ..Default::default() };
        self.user = Some(("Pengguna".into(), None));
        // Gambar buatan, bukan wallpaper pemilik komputernya.
        self.glass = Some(Arc::new(icons::picture(160, 90, (0..160 * 90u32).flat_map(|i| [(i / 160 * 2 + 60) as u8, (i % 160 / 2 + 30) as u8, (160 - i / 160) as u8, 255]).collect())));
        self.fill(a);
        self.locate(a);
        a.with::<Search>(|s, a| s.sample(a, text));
        let s = crate::gfx::Surface::new((self.size.0 * 1.5) as i32, (self.size.1 * 1.5) as i32).ok()?;
        let (th, light) = Start::theme(a);
        let mut board = std::mem::take(&mut self.board);
        a.draw_board(&mut board, self.view(), &s, th, |a, ui| self.draw(a, ui, light));
        self.board = board;
        Some(s)
    }
    pub fn sample(&mut self, a: &mut App) {
        let names = ["7-Zip", "Ableton", "Blender", "Brave", "Catatan", "Chrome", "Discord", "Excel", "Figma", "Firefox", "GIMP", "Kalender", "Kalkulator", "Kamera", "Mail", "Musik", "Obsidian", "Paint", "Peta", "Spotify", "Steam", "Terminal", "VLC", "Word", "Zoom"];
        let app = |n: &str| KnownApp { name: n.into(), target: format!("{FOLDER}{n}"), path: String::new() };
        self.apps = sorted(names.iter().map(|n| app(n)));
        for n in names {
            for size in [36, 54, 84] {
                icons::sample(&app(n).target, size);
            }
        }
        a.set.start_pins = names.iter().skip(4).step_by(2).map(|n| DockItem::app(n, &app(n).target)).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let folder = std::env::temp_dir().join(format!("hanzdeck-mulai-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::create_dir_all(&folder);
        App::quiet(folder).unwrap()
    }

    #[test]
    fn daftar_dikelompokkan_dan_bisa_ditelusuri_dengan_panah() {
        let mut a = app();
        a.with::<Start>(|s, a| {
            s.sample(a);
            s.photo(a, "").unwrap();
            let letters: Vec<&str> = s.rows.iter().filter_map(|r| if let Row::Letter(l) = &r.2 { Some(l.as_str()) } else { None }).collect();
            assert_eq!(&letters[..5], ["#", "A", "B", "C", "D"]);
            assert_eq!(s.entries.len(), a.set.start_pins.len() + 25);
            s.step_to(VK_DOWN);
            assert_eq!(s.at, Some(0));
            s.step_to(VK_RIGHT);
            s.step_to(VK_DOWN);
            assert_eq!(s.at, Some(7), "tepat di bawahnya, di baris sematan kedua");
            s.step_to(VK_UP);
            s.step_to(VK_UP);
            assert_eq!(s.at, None, "kembali ke pencarian");
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn sematan_dari_menu_klik_kanan() {
        let mut a = app();
        a.with::<Start>(|s, a| {
            s.sample(a);
            s.fill(a);
        });
        let pins = a.set.start_pins.clone();
        a.order(("mulai", "depan", 3));
        assert_eq!(a.set.start_pins[0].name, pins[3].name);
        a.with::<Start>(|s, a| s.fill(a));
        a.order(("mulai", "lepas", 0));
        assert_eq!(a.set.start_pins.len(), pins.len() - 1);
        a.with::<Start>(|s, a| s.fill(a));
        // Aplikasi biasa disematkan, dan di Dock menyusul aplikasi terakhir sebelum pemisah.
        let first = a.set.start_pins.len() as i64;
        a.order(("mulai", "sematkan", first));
        assert_eq!(a.set.start_pins.last().unwrap().name, "7-Zip");
        a.order(("mulai", "dock", first));
        assert_eq!(a.set.dock_items[2].name, "7-Zip");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn letak_menurut_tombol_dan_pilihan() {
        let mut a = app();
        a.with::<Start>(|s, a| {
            s.monitor = Monitor { device: "uji".into(), left: 1920, w: 1920, h: 1080, work: (1920, 0, 3840, 1020), dpi: 1.25, ..Default::default() };
            s.anchor = Some(Anchor { device: "uji".into(), center: 0.25, from_top: false });
            s.locate(a);
            let (w, h) = s.size;
            assert_eq!((w, h), (620.0, 660.0));
            assert!(((s.place.0 - 1920) as f32 / 1.25 + w / 2.0 - 384.0).abs() < 1.0, "di atas tombolnya");
            assert!((s.place.1 as f32 / 1.25 + h + EDGE - 816.0).abs() < 1.0, "menempel di atas Dock");
            s.anchor = Some(Anchor { device: "uji".into(), center: 0.0, from_top: true });
            s.locate(a);
            assert_eq!((s.place.0, s.place.1), (1920 + 13, 53), "di bawah bar yang tidak memesan ruang");
            a.set.start_place = StartPlace::Right;
            s.anchor = None;
            s.locate(a);
            assert!(((3840 - s.place.0) as f32 / 1.25 - w - EDGE).abs() < 1.0);
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
