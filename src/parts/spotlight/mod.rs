//! Spotlight: kolom cari di tengah layar. Awalnya hanya kolomnya; hasil dan semua aplikasi baru turun saat diminta.
mod drawer;
mod results;
mod shadow;
#[cfg(test)]
pub mod tests;

use super::{Part, find, flyout::Beside, glass};
use crate::{
    Act, FieldId, ScrollId,
    app::{App, Board, View},
    core::{docking::KnownApp, quick, search::groups::Kind},
    geom::{Rect, rect},
    gfx::{Align, Picture, Surface, Txt},
    lang::t,
    motion::{Anim, Ease},
    options::Rows,
    settings::{DockItem, DockMaterial, Settings},
    theme::Theme,
    ui::Ui,
    win::{
        apps::{self, Installed},
        appwindows, files, icons,
        keys::*,
        layer::{Layer, Level},
        shell,
        window::{self, Monitor, Pane},
    },
};
use drawer::Drawer;
use results::{Do, Results, Reveal};
use shadow::Shadow;
use std::{any::Any, sync::Arc};

const NAME: &str = "spotlight";
const FIELD: FieldId = FieldId::Part("spotlight.teks");
const LIST: ScrollId = ScrollId::Part("spotlight.hasil");
const GRID: ScrollId = ScrollId::Part("spotlight.aplikasi");
/// Lebar panelnya, tinggi kolom ketiknya, lengkung sudutnya, dan ruang untuk bayangannya.
const WIDE: f32 = 740.0;
const BAR: f32 = 62.0;
const CORNER: f32 = 28.0;
const ROOM: f32 = 44.0;
/// Tinggi isinya saat semua aplikasi tampil.
const MOST: f32 = 436.0;
/// Ukuran huruf di kolom ketiknya, tepi kirinya, dan paling banyak hurufnya.
const SIZE: f32 = 22.0;
const LEFT: f32 = 56.0;
const LETTERS: usize = 200;
/// Disiapkan saat KCG Notch sudah tenang, supaya tekanan tombol yang pertama pun langsung memunculkannya.
const WARM: f64 = 4000.0;

fn act(what: &'static str, n: usize) -> Act {
    Act::Part(NAME, what, n as i64)
}
/// Ikon huruf di tepi kiri tempatnya, `y` tepi atasnya.
fn glyph(ui: &Ui, icon: &str, x: f32, y: f32, size: f32, share: f32) {
    let g = ui.g;
    g.text(icon, rect(g.snap(x), g.snap(y), size, size), Txt { align: Align::Left, ..Txt::icon(size, ui.th.fg.fade(share)) }.top());
}
/// Bingkai untuk yang sedang dipilih dengan papan ketik.
fn ring(ui: &Ui, b: Rect) {
    ui.g.frame(b.inset(-1.0, -1.0), 10.0, ui.th.accent, 2.0);
}
/// Aplikasi ini bisa disematkan: Dock-nya menyala dan belum memuatnya.
fn free_in_dock(a: &App, app: &KnownApp) -> bool {
    a.set.dock_on && a.set.dock_items.iter().all(|i| i.target != app.target)
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Mode {
    /// Kolom ketiknya saja.
    #[default]
    Bar,
    Results,
    Apps,
}

/// Yang menerima tombol papan ketik.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Focus {
    #[default]
    Field,
    /// Tombol di ujung kanan kolomnya.
    Side,
    Action(usize),
    Cell(usize),
}

pub struct Spotlight {
    layer: Option<Layer>,
    board: Board,
    open: bool,
    mode: Mode,
    focus: Focus,
    fade: Anim,
    zoom: Anim,
    /// Tinggi panelnya sekarang, dan tinggi isinya di bawah kolom ketik.
    tall: Anim,
    body: f32,
    most: f32,
    monitor: Monitor,
    /// Letak jendelanya dalam piksel.
    place: (i32, i32),
    before: isize,
    /// Berapa kali lagi mencoba mengambil fokus, dan kapan.
    tries: (u8, f64),
    glass: Option<Arc<Picture>>,
    shadow: Option<Shadow>,
    results: Results,
    drawer: Drawer,
    apps: Option<Arc<Vec<Installed>>>,
    stale: bool,
    /// Kursor ketiknya sedang terlihat di gambar terakhir.
    caret: bool,
    /// Mouse ditekan di luar panel, lalu sudah dilepas.
    outside: (bool, bool),
    /// Klik yang sedang berlangsung hanya menutup panel kecil di atasnya.
    spent: bool,
    pointer: Option<(i32, i32)>,
    /// Sel yang sedang ditekan, atau baris jenisnya, dan tempat tekanannya.
    press: Option<(Option<usize>, i32, i32)>,
    sliding: bool,
    /// Aplikasi yang menu klik kanannya dibuka. Isi daftarnya bisa bergeser selama menunya terbuka, misalnya karena sematannya baru diambil.
    chosen: Option<KnownApp>,
    /// Tombol Windows sedang ditahan, dan belum ada tombol lain yang ikut ditekan.
    held: Option<bool>,
    warm: f64,
}
impl Default for Spotlight {
    fn default() -> Spotlight {
        let still = Anim::still;
        Spotlight {
            layer: None, board: Board::default(), open: false, mode: Mode::Bar, focus: Focus::Field, fade: still(0.0), zoom: still(1.0), tall: still(BAR), body: 0.0, most: MOST, monitor: Monitor::default(), place: (0, 0), before: 0, tries: (0, 0.0),
            glass: None, shadow: None, results: Results::default(), drawer: Drawer::default(), apps: None, stale: false, caret: false, outside: (false, false), spent: false, pointer: None, press: None, sliding: false, chosen: None, held: None, warm: WARM,
        }
    }
}

impl App {
    /// Membuka Spotlight, atau menutupnya bila sudah terbuka.
    pub fn toggle_spotlight(&mut self) {
        self.order((NAME, "buka", 0));
    }
}

impl Spotlight {
    fn theme(a: &App) -> (Theme, bool) {
        let light = glass::is_light(a, a.set.dock_theme);
        (if light == a.th.light { a.th } else { glass::theme(&a.set, light) }, light)
    }
    fn view(&self) -> View {
        (self.monitor.dpi, 0.0, 0.0)
    }

    // ---------------------------------------------------------------- membuka dan menutup

    fn toggle(&mut self, a: &mut App, now: f64) {
        if self.open {
            return self.dismiss(a, true, now);
        }
        (self.monitor, self.before) = (window::monitor_at(window::cursor()), window::foreground().0 as isize);
        if self.layer.is_none() {
            self.layer = Layer::new("Spotlight", Level::Top, true).ok();
        }
        self.start(a, now);
        self.paint(a, now);
        if let Some(l) = &self.layer {
            l.show(true);
            l.focus();
        }
        // Sematan Windows dibaca sekali saat Spotlight pertama dibuka.
        a.order(("mulai", "ambil", 0));
    }
    /// Keadaan saat baru terbuka: kolomnya saja, tanpa ketikan.
    fn start(&mut self, a: &mut App, now: f64) {
        self.board = Board::default();
        a.set_field(FIELD, "");
        (self.open, self.outside, self.spent, self.pointer, self.press, self.sliding) = (true, (false, false), false, None, None, false);
        self.tries = (8, now);
        self.results = Results::default();
        self.turn(Mode::Bar);
        self.locate();
        self.glass = None;
        self.dress(a);
        self.tall = Anim::still(BAR);
        (self.fade, self.zoom) = (Anim::still(0.0), Anim::from_to(now, 0.965, 1.0, a.ms(190.0)));
        self.fade.go(now, 1.0, a.ms(120.0), Ease::Steady);
        self.load(a);
    }
    /// `back` berarti fokus kembali ke jendela yang tadi dipakai.
    fn dismiss(&mut self, a: &mut App, back: bool, now: f64) {
        if !std::mem::take(&mut self.open) {
            return;
        }
        a.hide_tip();
        if back && !cfg!(test) {
            appwindows::hand_back(self.before);
        }
        self.results.due = None;
        self.fade.go(now, 0.0, a.ms(110.0), Ease::Steady);
    }
    /// Jendelanya sudah memudar; semua yang hanya dipakai selama terbuka dilepas.
    fn rest(&mut self, a: &mut App) {
        icons::release(&results::large(self.monitor.dpi));
        let (held, apps) = (self.held, self.apps.take());
        *self = Spotlight { held, apps, warm: f64::MAX, ..Default::default() };
        a.set_field(FIELD, "");
        quick::forget();
        a.renew_gfx();
    }
    /// Kacanya mungkin baru jadi, atau wallpaper-nya berganti.
    fn dress(&mut self, a: &mut App) {
        let next = if a.set.dock_material == DockMaterial::Glass { a.glass(&self.monitor.clone(), 100) } else { None };
        if next.as_ref().map(|p| p.id) != self.glass.as_ref().map(|p| p.id) {
            (self.glass, self.stale) = (next, true);
        }
    }
    fn load(&mut self, a: &App) {
        self.apps = apps::latest(&a.link(), NAME).or(self.apps.take());
    }
    /// Daftar aplikasi atau kursnya baru tiba.
    pub fn again(&mut self, a: &mut App, now: f64) {
        if self.open && self.mode == Mode::Results {
            self.search(a, now);
        }
    }
    pub fn learn(&mut self, path: &str, facts: Option<results::Facts>) {
        self.results.learn(path, facts);
        self.stale = true;
    }

    /// Letak jendelanya di layar ini, dan tinggi isinya paling banyak.
    fn locate(&mut self) {
        let (m, k) = (&self.monitor, self.monitor.dpi.max(0.1));
        let (l, t, r, b) = m.work;
        let (wide, tall) = ((r - l) as f32 / k, (b - t) as f32 / k);
        // Di layar pendek kolomnya naik dulu, baru hasilnya memendek.
        let top = (tall * 0.19).max(24.0).min(tall - BAR - MOST - 24.0).max(16.0);
        self.most = (tall - top - BAR - 24.0).clamp(160.0, MOST);
        self.place = (l + (((wide - WIDE) / 2.0 - ROOM) * k).round() as i32, t + ((top - ROOM) * k).round() as i32);
    }
    /// Menyesuaikan tinggi panelnya dengan isinya.
    fn fit(&mut self, a: &App, now: f64) {
        let body = match self.mode {
            Mode::Bar => 0.0,
            Mode::Apps => self.most,
            Mode::Results => self.results.wanted().clamp(self.most.min(self.results.least()), self.most),
        };
        if body > 0.0 {
            self.body = body;
        }
        self.tall.go(now, BAR + body, a.ms(190.0), Ease::Smooth);
        self.stale = true;
    }
    fn turn(&mut self, mode: Mode) {
        self.mode = mode;
        self.aim(Focus::Field);
    }
    fn aim(&mut self, focus: Focus) {
        (self.focus, self.stale) = (focus, true);
        self.board.set_focus((focus == Focus::Field).then_some(FIELD));
    }

    // ---------------------------------------------------------------- isi

    /// Kembali ke kolomnya saja, dari hasil maupun dari semua aplikasi.
    fn back(&mut self, a: &mut App, now: f64) {
        self.turn(Mode::Bar);
        a.set_field(FIELD, "");
        self.results.search(a, "", &[], now);
        self.fit(a, now);
    }
    fn show_apps(&mut self, a: &mut App, now: f64) {
        self.turn(Mode::Apps);
        a.set_field(FIELD, "");
        self.results.search(a, "", &[], now);
        self.drawer.load(self.apps.as_deref().map_or(&[], |x| x));
        self.drawer.open(a);
        self.board.scroll_to(GRID, 0.0);
        self.fit(a, now);
    }
    /// Ketikannya berubah.
    fn typed(&mut self, a: &mut App, now: f64) {
        if let Some((end, _)) = a.field(FIELD).char_indices().nth(LETTERS) {
            let text = a.field(FIELD)[..end].to_owned();
            a.set_field(FIELD, &text);
        }
        if self.mode == Mode::Apps {
            self.drawer.fill(a, a.field(FIELD));
            return self.board.scroll_to(GRID, 0.0);
        }
        let searching = !a.field(FIELD).trim().is_empty();
        if searching != (self.mode == Mode::Results) {
            self.turn(if searching { Mode::Results } else { Mode::Bar });
        }
        self.search(a, now);
    }
    fn search(&mut self, a: &mut App, now: f64) {
        let (text, apps) = (a.field(FIELD).to_owned(), self.apps.clone());
        self.results.search(a, &text, apps.as_deref().map_or(&[], |x| x), now);
        self.settle(a, now);
    }
    /// Isi atau pilihan hasilnya berubah.
    fn settle(&mut self, a: &App, now: f64) {
        self.fit(a, now);
        let seen = self.body - 1.0;
        match self.results.reveal.take() {
            Some(Reveal::Start) => self.board.scroll_to(LIST, 0.0),
            Some(Reveal::Chosen) => {
                if let Some((top, bottom)) = self.results.place() {
                    self.reveal(LIST, top, bottom, seen);
                }
            }
            None => {}
        }
    }
    /// Menggulir secukupnya supaya bagian ini terlihat di daftar setinggi `seen`.
    fn reveal(&mut self, list: ScrollId, top: f32, bottom: f32, seen: f32) {
        let now = self.board.scrolled_to(list);
        if top < now {
            self.board.scroll_to(list, top);
        } else if bottom > now + seen {
            self.board.scroll_to(list, bottom - seen);
        }
    }

    /// Nama hasil terbaik, bila yang diketik baru awalnya.
    fn completion(&self, a: &App) -> Option<String> {
        let typed = a.field(FIELD);
        let x = self.results.selected().filter(|x| self.mode == Mode::Results && !typed.is_empty() && !matches!(x.kind, Kind::Web | Kind::Answer | Kind::Command))?;
        let count = typed.chars().count();
        let starts = x.title.chars().count() > count && x.title.chars().take(count).flat_map(char::to_lowercase).eq(typed.chars().flat_map(char::to_lowercase));
        starts.then(|| x.title.clone())
    }
    /// Lanjutan nama hasil terbaik, tampil redup di belakang ketikan; panah kanan melengkapinya.
    fn ghost(&self, a: &App) -> String {
        let (typed, Some(x)) = (a.field(FIELD), self.results.selected().filter(|_| self.mode == Mode::Results)) else { return String::new() };
        if let Some(whole) = self.completion(a) {
            let rest: String = whole.chars().skip(typed.chars().count()).collect();
            return if !x.file.is_empty() && x.app.is_none() { rest } else { format!("{rest}  —  {}", x.detail) };
        }
        if matches!(x.kind, Kind::App | Kind::Setting | Kind::Page) && !typed.trim().is_empty() {
            let same = x.title.to_lowercase() == typed.trim().to_lowercase();
            return format!("  —  {}", if same { &x.detail } else { &x.title });
        }
        String::new()
    }

    fn run(&mut self, a: &mut App, found: &find::Found, now: f64) {
        if found.waits() {
            return;
        }
        // Yang hanya menyalin atau mencatat mengembalikan pengguna ke pekerjaannya; selain itu sesuatu yang lain dibuka.
        self.dismiss(a, found.kind == Kind::Command || found.copies(), now);
        a.carry_out(found, now);
    }
    fn perform(&mut self, a: &mut App, what: Do, now: f64) {
        let Some(x) = self.results.selected().filter(|x| !x.waits()).cloned() else { return };
        match what {
            Do::Run => self.run(a, &x, now),
            Do::Reveal if x.file.is_empty() => {}
            Do::Reveal => {
                self.dismiss(a, false, now);
                find::open("explorer.exe", &format!("/select,\"{}\"", x.file));
            }
            Do::CopyPath => {
                self.dismiss(a, true, now);
                a.copy(&x.file);
            }
            Do::Pin => {
                if let Some(app) = x.app {
                    self.dismiss(a, true, now);
                    super::dock::pin_to_dock(a, &app.name, &app.target, &app.path);
                }
            }
        }
    }
    fn launch(&mut self, a: &mut App, app: &KnownApp, now: f64) {
        let arguments = drawer::pin_of(a, app).map_or(String::new(), |p| p.arguments.clone());
        self.dismiss(a, false, now);
        find::open(&app.target, &arguments);
    }

    /// Panel kecil dengan pilihan untuk aplikasi ini. `beside` kotak selnya bila dibuka lewat papan ketik.
    fn menu(&mut self, a: &mut App, i: usize, beside: Option<Rect>) {
        let Some(app) = self.drawer.cells.get(i).cloned() else { return };
        self.chosen = Some(app.clone());
        let th = Spotlight::theme(a).0;
        let place = beside.map_or_else(
            || Beside::mouse(NAME, th),
            |r| {
                let k = self.monitor.dpi;
                let area = (self.place.0 + (r.x * k).round() as i32, self.place.1 + (r.y * k).round() as i32, (r.w * k).round() as i32, (r.h * k).round() as i32);
                Beside { part: NAME, monitor: self.monitor.clone(), area, above: false, corner: false, theme: th }
            },
        );
        a.open_flyout(place, 244.0, move |a, s| {
            let call = |what: &'static str| move |a: &mut App| a.order((NAME, what, -1));
            s.title(&app.name);
            s.item("\u{E8A7}", t("Buka"), call("aplikasi"));
            match a.set.start_pins.iter().position(|p| p.target.eq_ignore_ascii_case(&app.target)) {
                Some(n) => {
                    s.item("\u{E77A}", t("Lepas sematan"), call("lepas"));
                    if n > 0 {
                        s.item("\u{E72B}", t("Pindah ke depan"), call("depan"));
                    }
                }
                None => {
                    s.item("\u{E718}", t("Sematkan"), call("sematkan"));
                }
            }
            if free_in_dock(a, &app) {
                s.item("\u{E90E}", t("Sematkan di Dock"), call("dock"));
            }
            if !app.path.is_empty() {
                s.item("\u{E838}", t("Buka lokasi berkas"), call("lokasi"));
            }
            s.item("\u{E74D}", t("Copot aplikasi"), call("copot"));
        });
    }

    // ---------------------------------------------------------------- menggambar

    /// Ukuran jendelanya: seperlunya selama hanya kolomnya yang tampil.
    fn size(&self, now: f64) -> (i32, i32) {
        let tall = if self.mode == Mode::Bar && !self.tall.moving(now) { BAR } else { BAR + self.most };
        let k = self.monitor.dpi;
        (((WIDE + 2.0 * ROOM) * k).ceil() as i32, ((tall + 2.0 * ROOM) * k).ceil() as i32)
    }
    fn paint(&mut self, a: &mut App, now: f64) {
        self.stale = false;
        let Some(mut layer) = self.layer.take() else { return };
        let (w, h) = self.size(now);
        if let Some(s) = layer.take(w, h) {
            self.render(a, &s, now);
            layer.present(s, self.place.0, self.place.1, self.fade.at(now));
        }
        self.layer = Some(layer);
    }
    fn render(&mut self, a: &mut App, s: &Surface, now: f64) {
        let (th, light) = Spotlight::theme(a);
        if self.shadow.as_ref().is_none_or(|x| (x.k, x.light) != (self.monitor.dpi, light)) {
            self.shadow = Some(Shadow::new(self.monitor.dpi, light));
        }
        self.caret = a.caret_on();
        let mut board = std::mem::take(&mut self.board);
        a.draw_board(&mut board, self.view(), s, th, |a, ui| {
            let zoom = self.zoom.at(now);
            if zoom == 1.0 {
                return self.draw(a, ui, light, now);
            }
            // Membesar dari dekat kolom ketiknya.
            let (x, y) = ((WIDE + 2.0 * ROOM) * 0.5, (BAR + self.most + 2.0 * ROOM) * 0.2);
            let g = ui.g;
            g.zoomed(zoom, x * (1.0 - zoom), y * (1.0 - zoom), || self.draw(a, ui, light, now));
        });
        self.board = board;
    }
    fn draw(&self, a: &App, ui: &mut Ui, light: bool, now: f64) {
        let (g, k, m) = (ui.g, self.monitor.dpi, &self.monitor);
        let r = rect(ROOM, ROOM, WIDE, self.tall.at(now));
        if let Some(x) = &self.shadow {
            x.draw(g, r);
        }
        // Warnanya tetap terasa, tetapi cukup pekat supaya teks kecil terbaca di atas wallpaper apa pun.
        let share = if self.glass.is_none() { 0.97 } else if light { 0.7 } else { 0.62 };
        let screen = rect((m.left - self.place.0) as f32 / k, (m.top - self.place.1) as f32 / k, m.w as f32 / k, m.h as f32 / k);
        g.plate(r, CORNER, self.glass.as_deref().map(|p| (p, screen)), glass::base(light).fade(share), light, true);
        g.clip(r);
        self.field(a, ui, rect(r.x, r.y, WIDE, BAR));
        if r.h > BAR {
            g.fill(rect(r.x + 18.0, r.y + BAR, WIDE - 36.0, 1.0), 0.0, ui.th.track);
            let body = rect(r.x, r.y + BAR, WIDE, self.body);
            match self.mode {
                Mode::Bar => {}
                Mode::Results => self.results.paint(a, ui, body, k, if let Focus::Action(i) = self.focus { Some(i) } else { None }),
                Mode::Apps => self.drawer.paint(a, ui, body, k, if let Focus::Cell(i) = self.focus { Some(i) } else { None }, now),
            }
        }
        g.unclip();
    }
    fn field(&self, a: &App, ui: &mut Ui, r: Rect) {
        let (g, dim) = (ui.g, ui.th.dim);
        ui.glyph("\u{E721}", rect(r.x + 22.0, r.y + 2.0, 20.0, r.h - 2.0), 20.0, dim);
        let ghost = self.ghost(a);
        if !ghost.is_empty() {
            // Spasi di ujung ketikannya ikut dihitung.
            let from = g.width(&a.field(FIELD).replace(' ', "\u{A0}"), ui.plain(SIZE));
            let room = WIDE - 130.0 - from;
            if room > 60.0 {
                ui.text(&ghost, rect(r.x + LEFT + 2.0 + from, r.y, room, r.h), Txt::new(SIZE, dim));
            }
        }
        let tall = SIZE * 1.33 + 19.0;
        let hint = if self.mode == Mode::Apps { t("Semua aplikasi") } else { t("Cari aplikasi, berkas, atau pengaturan") };
        a.paint_field_bare(ui, rect(r.x + LEFT, r.cy() - tall / 2.0 - 0.5, WIDE - LEFT - 60.0, tall), FIELD, &hint, SIZE);
        // Satu tombol di ujung kanan: membuka semua aplikasi, lalu menjadi X untuk kembali ke kolomnya saja.
        let (icon, size, name) = if self.mode == Mode::Bar { ("\u{E8A9}", 18.0, "Semua aplikasi") } else { ("\u{E711}", 15.0, "Kembali") };
        let side = rect(r.right() - 52.0, r.cy() - 20.0, 40.0, 40.0);
        let fg = ui.th.fg;
        ui.icon_button(side, icon, size, fg, &t(name), act("samping", 0), true);
        if self.focus == Focus::Side {
            ring(ui, side);
        }
    }

    // ---------------------------------------------------------------- papan ketik dan mouse

    /// Benar bila tombolnya sudah dipakai di sini.
    fn press(&mut self, a: &mut App, key: VIRTUAL_KEY, now: f64) -> bool {
        let (ctrl, shift) = (window::held(VK_CONTROL), window::held(VK_SHIFT));
        let typing = self.focus == Focus::Field;
        match (key, self.focus) {
            (VK_ESCAPE, _) => {
                if !a.field(FIELD).is_empty() {
                    a.set_field(FIELD, "");
                    self.aim(Focus::Field);
                    self.typed(a, now);
                } else if self.mode == Mode::Apps {
                    self.back(a, now);
                } else {
                    self.dismiss(a, true, now);
                }
            }
            (VK_TAB, _) => self.tab(a, shift),
            // Alt+F4 menutupnya saja, bukan KCG Notch.
            (VK_F4, _) if window::held(VK_MENU) => self.dismiss(a, true, now),
            (VK_DOWN, Focus::Field) if self.mode == Mode::Bar => self.show_apps(a, now),
            (VK_DOWN, Focus::Field) if self.mode == Mode::Apps => self.step_to((!self.drawer.cells.is_empty()).then_some(0)),
            (VK_DOWN | VK_UP, Focus::Field) if self.mode == Mode::Results => {
                self.results.go(a, if key == VK_DOWN { 1 } else { -1 });
                self.settle(a, now);
            }
            (VK_RETURN, Focus::Field) if self.mode == Mode::Results => self.perform(a, if ctrl { Do::Reveal } else { Do::Run }, now),
            (VK_RETURN, Focus::Field) => {
                if let Some(app) = self.drawer.first.clone().filter(|_| self.mode == Mode::Apps) {
                    self.dismiss(a, false, now);
                    find::open(&app.target, "");
                }
            }
            (VK_RIGHT, Focus::Field) if !ctrl && !shift => {
                let end = a.field(FIELD).len();
                let Some(whole) = self.completion(a).filter(|_| a.field_of(FIELD).is_some_and(|f| f.marks() == (end, end))) else { return false };
                a.set_field(FIELD, &whole);
                self.typed(a, now);
            }
            (VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN, Focus::Cell(i)) => self.step_to(self.drawer.next(i, key)),
            (VK_RETURN | VK_SPACE, Focus::Cell(i)) => {
                if let Some(app) = self.drawer.cells.get(i).cloned() {
                    self.launch(a, &app, now);
                }
            }
            (VK_APPS, Focus::Cell(i)) => self.menu(a, i, self.cell_at(i)),
            (VK_F10, Focus::Cell(i)) if shift => self.menu(a, i, self.cell_at(i)),
            (VK_UP | VK_DOWN, Focus::Action(i)) => {
                let most = self.results.actions(a).len();
                let to = if key == VK_DOWN { (i + 1).min(most.saturating_sub(1)) } else { i.wrapping_sub(1) };
                self.aim(if to < most { Focus::Action(to) } else { Focus::Field });
            }
            (VK_RETURN | VK_SPACE, Focus::Action(i)) => self.act(a, "tindak", i as i64, now),
            (VK_RETURN | VK_SPACE, Focus::Side) => self.act(a, "samping", 0, now),
            _ => return !typing && !matches!(key, VK_BACK),
        }
        self.stale = true;
        true
    }
    /// Kotak sel ini di jendelanya, menurut guliran daftarnya sekarang.
    fn cell_at(&self, i: usize) -> Option<Rect> {
        let view = Drawer::view(rect(ROOM, ROOM + BAR, WIDE, self.body));
        self.drawer.place(i).map(|r| r.moved(view.x, view.y - self.board.scrolled_to(GRID)))
    }
    fn step_to(&mut self, cell: Option<usize>) {
        let Some(i) = cell else { return self.aim(Focus::Field) };
        self.aim(Focus::Cell(i));
        if let Some(r) = self.drawer.place(i) {
            let seen = Drawer::view(rect(0.0, 0.0, WIDE, self.body)).h;
            // Bingkainya ikut terlihat.
            self.reveal(GRID, r.y - 3.0, r.bottom() + 3.0, seen);
        }
    }
    /// Tombol Tab berpindah dari kolomnya ke isi di bawahnya, lalu ke tombol di ujung kanan, dan kembali.
    fn tab(&mut self, a: &App, back: bool) {
        let count = match self.mode {
            Mode::Bar => 0,
            Mode::Results => self.results.actions(a).len(),
            Mode::Apps => self.drawer.cells.len(),
        };
        let inside = |i: usize| if self.mode == Mode::Apps { Focus::Cell(i) } else { Focus::Action(i) };
        let next = match (self.focus, back) {
            (Focus::Field, false) if count > 0 => inside(0),
            (Focus::Field, _) => Focus::Side,
            (Focus::Side, true) if count > 0 => inside(count - 1),
            (Focus::Side, _) => Focus::Field,
            (Focus::Action(i) | Focus::Cell(i), false) => if i + 1 < count { inside(i + 1) } else { Focus::Side },
            (Focus::Action(i) | Focus::Cell(i), true) => if i > 0 { inside(i - 1) } else { Focus::Field },
        };
        if let Focus::Cell(i) = next { self.step_to(Some(i)) } else { self.aim(next) }
    }
    /// Meneruskan masukannya ke kolom ketik dan yang bisa diklik; lalu memeriksa apakah ketikannya berubah.
    fn pass(&mut self, a: &mut App, layer: &Layer, pane: Pane, now: f64) {
        let (before, view) = (a.field(FIELD).to_owned(), self.view());
        let mut board = std::mem::take(&mut self.board);
        a.board_input(&mut board, view, layer, pane);
        self.board = board;
        if a.field(FIELD) != before {
            self.typed(a, now);
        }
    }
    fn mouse(&mut self, a: &mut App, layer: &Layer, pane: Pane, now: f64) {
        let (view, k) = (self.view(), self.monitor.dpi);
        let body = rect(ROOM, ROOM + BAR, WIDE, self.body);
        let on_kinds = |y: i32| self.mode == Mode::Apps && Drawer::on_kinds(body, y as f32 / k);
        match pane {
            Pane::Down(x, y) | Pane::Double(x, y) => {
                let cell = if let Some(Act::Part(NAME, "aplikasi", n)) = self.board.act_at(view, x, y) { Some(n as usize) } else { None };
                self.press = (cell.is_some() || on_kinds(y)).then_some((cell, x, y));
            }
            Pane::Move(x, y) => {
                let still = self.pointer.replace((x, y)).is_none_or(|p| p == (x, y));
                if let Some((cell, from, down)) = self.press {
                    let far = ((x - from) as f32).hypot((y - down) as f32) / k;
                    match cell.and_then(|i| self.drawer.cells.get(i)) {
                        // Aplikasinya bisa diseret ke Dock untuk disematkan.
                        Some(app) if far >= 8.0 => {
                            a.carry_app(&app.name, &app.target);
                            self.board.let_go();
                            self.press = None;
                        }
                        Some(_) => {}
                        None if self.sliding || self.drawer.slides() && (x - from).abs() as f32 / k >= 5.0 => {
                            self.sliding = true;
                            self.board.let_go();
                            self.drawer.drag((x - from) as f32 / k, now);
                            self.press = Some((None, x, y));
                        }
                        None => {}
                    }
                } else if let (false, Some(Act::Part(NAME, "pilih", n))) = (still, self.board.act_at(view, x, y))
                    && n as usize != self.results.at
                {
                    // Baris yang kebetulan muncul di bawah mouse yang diam tidak ikut terpilih.
                    self.results.select(a, n as usize);
                    self.settle(a, now);
                }
            }
            Pane::Up(..) => {
                self.press = None;
                if std::mem::take(&mut self.sliding) {
                    self.board.let_go();
                }
            }
            Pane::Wheel(by) if self.pointer.is_some_and(|p| on_kinds(p.1)) => {
                self.drawer.wheel(a, by, now);
                return;
            }
            Pane::Right(x, y) if self.board.act_at(view, x, y) == Some(Act::Focus(FIELD)) => {
                self.aim(Focus::Field);
                let (mut board, th) = (std::mem::take(&mut self.board), Spotlight::theme(a).0);
                a.board_edit_menu(&mut board, view, th, (x, y), (NAME, "sunting"));
                self.board = board;
                return;
            }
            Pane::Leave => self.pointer = None,
            _ => {}
        }
        self.pass(a, layer, pane, now);
        // Klik di tempat lain tidak melepas kolom ketiknya: mengetik selalu mencari.
        if matches!(pane, Pane::Down(..) | Pane::Double(..)) {
            self.aim(Focus::Field);
        }
    }
    /// Klik di luar panel, atau pindah ke jendela lain, menutupnya.
    fn watch(&mut self, a: &mut App, now: f64) {
        let mine = self.layer.as_ref().map_or(0, |l| l.id());
        let front = window::foreground().0 as isize;
        if self.tries.0 > 0 {
            if now < self.tries.1 {
                return;
            }
            // Windows menolak memindahkan fokus selama aplikasi lain sedang membuka menunya; dicoba lagi setelah menunya tertutup.
            if front == mine || front == 0 {
                self.tries.0 = 0;
                // Klik yang membukanya tidak dihitung sebagai klik di luarnya.
                window::pressed();
            } else {
                self.tries = (self.tries.0 - 1, now + 30.0);
                shell::press(&[VIRTUAL_KEY(0xE8)]);
                if let Some(l) = &self.layer {
                    l.focus();
                }
                if self.tries.0 == 0 {
                    self.dismiss(a, false, now);
                }
            }
            return;
        }
        if front != mine && front != 0 && !a.flyout_open() {
            return self.dismiss(a, false, now);
        }
        // Klik di Dock, bar, atau notch tidak mengambil fokus dari jendela ini. Baru ditutup seputaran setelah kliknya selesai: bila yang
        // diklik tombol pembukanya, tombol itu sendiri yang menutupnya.
        if window::pressed() {
            let ((x, y), (w, h)) = (window::cursor(), self.size(now));
            let inside = x >= self.place.0 && y >= self.place.1 && x < self.place.0 + w && y < self.place.1 + h;
            self.outside.0 |= !inside && !a.flyout_open() && self.press.is_none();
        } else if self.outside.1 {
            self.dismiss(a, false, now);
        } else if self.outside.0 {
            self.outside.1 = true;
        }
    }
}

impl Part for Spotlight {
    fn name(&self) -> &'static str {
        NAME
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let i = n.max(0) as usize;
        if what == "buka" {
            return self.toggle(a, now);
        }
        // Nomor negatif berarti aplikasi yang menunya baru saja dibuka.
        let app = if n < 0 { self.chosen.clone() } else { self.drawer.cells.get(i).cloned() };
        match (what, app) {
            ("samping", _) if self.mode == Mode::Bar => self.show_apps(a, now),
            ("samping", _) => self.back(a, now),
            ("pilih", _) => {
                if let Some(x) = self.results.rows.get(i).cloned() {
                    self.run(a, &x, now);
                }
            }
            ("lebih", _) => {
                self.results.more(a, i);
                self.settle(a, now);
            }
            ("tindak", _) => {
                if let Some(x) = self.results.actions(a).get(i) {
                    self.perform(a, x.3, now);
                }
            }
            ("jenis", _) => {
                self.drawer.choose(a, i, a.field(FIELD));
                self.board.scroll_to(GRID, 0.0);
                self.aim(Focus::Field);
            }
            ("sunting", _) => {
                let (view, mut board, before) = (self.view(), std::mem::take(&mut self.board), a.field(FIELD).to_owned());
                a.board_clip(&mut board, view, VIRTUAL_KEY(n as u16));
                self.board = board;
                if a.field(FIELD) != before {
                    self.typed(a, now);
                }
            }
            ("aplikasi", Some(app)) => self.launch(a, &app, now),
            ("menu", _) => self.menu(a, i, None),
            ("lepas" | "depan", Some(app)) => a.change(|s| {
                if let Some(at) = s.start_pins.iter().position(|p| p.target.eq_ignore_ascii_case(&app.target)) {
                    let pin = s.start_pins.remove(at);
                    if what == "depan" {
                        s.start_pins.insert(0, pin);
                    }
                }
            }),
            ("sematkan", Some(app)) => a.change(|s| s.start_pins.push(DockItem { program: app.path, ..DockItem::app(&app.name, &app.target) })),
            ("dock", Some(app)) => super::dock::pin_to_dock(a, &app.name, &app.target, &app.path),
            ("lokasi", Some(app)) => {
                self.dismiss(a, false, now);
                find::open("explorer.exe", &format!("/select,\"{}\"", app.path));
            }
            ("copot", _) => {
                self.dismiss(a, false, now);
                find::open("ms-settings:appsfeatures", "");
            }
            _ => {}
        }
        self.stale = true;
    }

    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(layer) = self.layer.take_if(|l| l.id() == id) else { return false };
        match pane {
            _ if !self.open => {}
            Pane::Close => self.dismiss(a, true, now),
            // Ditinggalkan, juga ke desktop kosong yang tidak dilaporkan sebagai jendela aktif.
            Pane::Blur => {
                if self.tries.0 == 0 && !a.flyout_open() && !cfg!(test) && window::foreground().0 as isize != id {
                    self.dismiss(a, false, now);
                }
            }
            Pane::Key(k) => {
                if !self.press(a, VIRTUAL_KEY(k), now) {
                    self.aim(Focus::Field);
                    self.pass(a, &layer, pane, now);
                }
            }
            Pane::Char(c) => {
                // Mengetik di mana saja langsung mencari; spasi di sebuah tombol menekan tombolnya.
                if self.focus == Focus::Field || c > 32 && c != 127 {
                    if self.focus != Focus::Field {
                        self.aim(Focus::Field);
                    }
                    self.pass(a, &layer, pane, now);
                }
            }
            // Klik pertama di luar panel kecil yang terbuka hanya menutupnya.
            Pane::Down(..) | Pane::Double(..) | Pane::Right(..) if a.flyout_open() => {
                a.close_flyout(true);
                self.spent = true;
            }
            Pane::Up(..) if std::mem::take(&mut self.spent) => {}
            _ => self.mouse(a, &layer, pane, now),
        }
        self.stale = true;
        self.layer = Some(layer);
        true
    }

    fn step(&mut self, a: &mut App, now: f64) {
        if self.layer.is_none() {
            // Kaca dan daftar aplikasinya dibaca lebih dulu bila tombol Windows membukanya.
            if now >= self.warm {
                self.warm = f64::MAX;
                if a.set.start_windows_key && !cfg!(test) {
                    self.load(a);
                    if a.set.dock_material == DockMaterial::Glass {
                        window::monitors().iter().for_each(|m| drop(a.glass(m, 100)));
                    }
                }
            }
            return;
        }
        if !self.open && !self.fade.moving(now) {
            return self.rest(a);
        }
        if self.open {
            if !cfg!(test) {
                self.watch(a, now);
            }
            self.results.step(a, now);
            self.dress(a);
            self.stale |= self.focus == Focus::Field && self.caret != a.caret_on();
        }
        if self.stale || self.busy(now) {
            self.paint(a, now);
        }
    }
    fn moving(&self, now: f64) -> bool {
        self.layer.is_some() && (self.stale || self.busy(now))
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        if self.layer.is_some() { Some(now + 40.0) } else { (self.warm < f64::MAX).then_some(self.warm) }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let news = match news.downcast::<files::Found>() {
            Ok(found) => {
                if self.open && self.mode == Mode::Results {
                    self.results.found(a, *found);
                    self.settle(a, now);
                }
                return;
            }
            Err(news) => news,
        };
        if news.is::<apps::Changed>() {
            self.load(a);
            if self.mode == Mode::Apps && self.drawer.load(self.apps.as_deref().map_or(&[], |x| x)) {
                self.drawer.fill(a, a.field(FIELD));
            }
            self.again(a, now);
        }
        // Selain itu ikonnya sudah siap.
        self.stale |= self.layer.is_some() && (news.is::<icons::Ready>() || news.is::<apps::Changed>());
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, _now: f64) {
        if self.layer.is_none() {
            return;
        }
        // Sematannya berubah selagi jendelanya terbuka.
        if before.start_pins != a.set.start_pins && self.mode == Mode::Apps {
            self.drawer.fill(a, a.field(FIELD));
            self.board.scroll_to(GRID, 0.0);
            if let Focus::Cell(i) = self.focus {
                self.step_to(self.drawer.cells.len().checked_sub(1).map(|last| i.min(last)));
            }
        }
        self.stale = true;
    }
    /// Menu Mulai Windows hanya terbuka bila tidak ada tombol lain selama tombol Windows ditahan. Satu tombol kosong cukup untuk
    /// mencegahnya, tanpa memblokir apa pun: Win+E, Win+D, dan pintasan lain tetap bekerja. Tekanan huruf di pintasan itu diambil
    /// Windows dan tidak pernah dikabarkan ke sini, jadi lepasnya pun dihitung, dan keyboard-nya ditanyai saat tombol Windows dilepas.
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
                window::struck(NONE); // yang diketik sebelumnya tidak ikut dihitung
                if alone && !cfg!(test) {
                    shell::press(&[VIRTUAL_KEY(NONE)]);
                }
            } else if !down && self.held.take() == Some(true) && !window::struck(NONE) {
                self.toggle(a, now);
            }
        } else if key != NONE && self.held.is_some() {
            self.held = Some(false);
        }
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Tangkapan dan pencarian"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        r.head("Spotlight");
        r.call("Kolom cari di tengah layar untuk aplikasi, berkas, pengaturan, dan perintah singkat", "Buka", (NAME, "buka", 0));
        r.toggle("Tombol Windows membuka Spotlight", a.set.start_windows_key, |s, v| s.start_windows_key = v);
        r.note("Pintasan lain seperti Win+E dan Win+D tetap bekerja. Di aplikasi layar penuh, tombol Windows dibiarkan membuka menu bawaan.");
        r.note("Bisa juga menambah sesuatu: ketik misalnya tugas belanja besok, ingatkan minum obat jam 8, timer 10 menit, atau catat ide baru.");
    }
}

impl Spotlight {
    fn busy(&self, now: f64) -> bool {
        [&self.fade, &self.zoom, &self.tall].iter().any(|x| x.moving(now)) || self.drawer.moving(now)
    }
}
