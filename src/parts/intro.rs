//! Pengenalan: pilihan awal dalam empat langkah. Notch di bagian atasnya hidup, jadi setiap pilihan langsung terlihat.
//! Muncul sendiri hanya setelah HanzDeck baru dipasang; selain itu dibuka dari Pengaturan, bagian Umum.
use super::{Part, coding::{Coding, Connection}};
use crate::{
    Act,
    app::{App, Board, View},
    core::wallpaper::{self, Recipe},
    geom::{Rect, rect},
    gfx::{Picture, Surface, Txt},
    lang::{self, f, t},
    motion::{Anim, Ease},
    notch::{Controller, PANEL_WIDTH},
    options::Rows,
    pages,
    settings::{ACCENTS, AppLanguage, ClockStyle, NotchBackdrop, NotchStyle, NotchTheme, NotchTrigger, PRESETS, Settings, WallpaperKind},
    theme::{Color, hex, rgb, rgba},
    ui::Ui,
    win::{
        plain::Plain,
        shell,
        window::{Pane, held},
    },
};
use std::{any::Any, cell::RefCell};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const NAME: &str = "perkenalan";
/// Ukuran isi jendelanya, panggung di atasnya, dan kolom pilihan di kanan bawah.
const SIZE: (f32, f32) = (864.0, 625.0);
const STAGE: Rect = rect(20.0, 12.0, 824.0, 292.0);
const CHOICES: Rect = rect(328.0, 332.0, 516.0, 233.0);
/// Tinggi terbesar notch contoh, dan jarak isinya dari tepi atasnya.
const DEMO: f32 = 284.0;
const INSIDE: f32 = 36.0;
/// Lebar label di kiri pilihannya, serta ukuran ubin dan jaraknya.
const LABEL: f32 = 150.0;
const TILE: f32 = 42.0;
const PAD: f32 = 14.0;
const GAP: f32 = 8.0;
const LINE: f32 = 46.0;
/// Sapaan dalam semua bahasa, bergantian di langkah pertama.
const GREETINGS: [&str; 8] = ["Halo", "Hello", "Hola", "Olá", "Привет", "Merhaba", "Cześć", "مرحبًا"];
const GREET: f64 = 2200.0;
const WRITE: f64 = 900.0;
/// Selama ini mouse harus diam sebelum nama warnanya muncul.
const TIP: f64 = 400.0;
const STEPS: [(&str, &str); 4] = [
    ("Selamat datang di HanzDeck", "Notch di tepi atas layar, berisi jam, musik, tugas, dan alat lain yang sering dipakai. Mulai dengan memilih bahasa."),
    ("Pilih titik awalnya", "Setiap susunan bisa diubah lagi kapan saja di Pengaturan."),
    ("Sesuaikan tampilannya", "Contoh di atas langsung berubah mengikuti pilihan Anda."),
    ("Terakhir", "Hanya cara membuka yang perlu dipilih. Yang lain boleh dilewati dan bisa diatur nanti."),
];
const CLOCKS: [(&str, ClockStyle); 3] = [("Ikuti Windows", ClockStyle::Auto), ("24 jam", ClockStyle::Hours24), ("12 jam", ClockStyle::Hours12)];
const THEMES: [(&str, NotchTheme); 3] = [("Gelap", NotchTheme::Dark), ("Terang", NotchTheme::Light), ("Ikuti Windows", NotchTheme::Windows)];
const STYLES: [(&str, NotchStyle, NotchBackdrop); 3] = [("Klasik", NotchStyle::Attached, NotchBackdrop::Plain), ("Kaca buram", NotchStyle::Attached, NotchBackdrop::Glass), ("Melayang", NotchStyle::Floating, NotchBackdrop::Plain)];
const TRIGGERS: [(&str, NotchTrigger); 2] = [("Arahkan mouse", NotchTrigger::Hover), ("Klik", NotchTrigger::Click)];

/// Baris di Pengaturan, bagian Umum.
pub fn rows(r: &mut Rows) {
    r.head("Pengenalan");
    r.call("Pilihan awal, langkah demi langkah", "Ulangi", (NAME, "ulangi", 0));
    r.call("Tur singkat di notch", "Mulai", (NAME, "tur", 0));
}

/// Warna jendela biasa Windows 11.
#[derive(Clone, Copy)]
struct Look {
    back: Color,
    ink: Color,
    fill: Color,
    over: Color,
    edge: Color,
    accent: Color,
    on_accent: Color,
}
impl Look {
    fn of(light: bool) -> Look {
        let accent = shell::accent(light);
        if light {
            Look { back: rgb(0xF3F3F3), ink: rgba(0, 0xE4), fill: rgba(0xFFFFFF, 0xB3), over: rgba(0xF9F9F9, 0x80), edge: rgba(0, 0x1A), accent, on_accent: rgb(0xFFFFFF) }
        } else {
            Look { back: rgb(0x202020), ink: rgb(0xFFFFFF), fill: rgba(0xFFFFFF, 0x0F), over: rgba(0xFFFFFF, 0x15), edge: rgba(0xFFFFFF, 0x17), accent, on_accent: rgb(0) }
        }
    }
}

/// Notch di dalam jendela pengenalan. Bentuk, isi, dan cara membukanya sama dengan yang asli.
struct Demo {
    ctl: Controller,
    inside: bool,
    was_open: bool,
    progress: Anim,
    width: Anim,
    height: Anim,
    /// Sapaan yang menggantikan isinya, dan kapan mulai ditulis.
    hello: Option<(&'static str, f64)>,
}
impl Default for Demo {
    fn default() -> Self {
        Demo { ctl: Controller::default(), inside: false, was_open: false, progress: Anim::still(0.0), width: Anim::still(0.0), height: Anim::still(34.0), hello: None }
    }
}
impl Demo {
    fn top(a: &App) -> f32 {
        STAGE.y + if a.floating() { a.set.top_margin as f32 } else { 0.0 }
    }
    fn tall(a: &App) -> f32 {
        pages::home_height(a).min(DEMO)
    }
    /// Kotaknya di jendela pada saat ini, dan seberapa terbuka.
    fn shape(&self, a: &App, now: f64) -> (Rect, f32) {
        let (p, w, h) = (self.progress.at(now), self.width.at(now), self.height.at(now));
        let grow = if p > 0.0 && p < 1.0 { p.powf(1.3) } else { p };
        let (w, h) = ((w + (PANEL_WIDTH - w) * p).max(0.0), (h + (Demo::tall(a) - h) * grow).max(0.0));
        (rect(STAGE.cx() - w / 2.0, Demo::top(a), w, h), p)
    }
    fn hello_style(a: &App) -> Txt {
        Txt::new(15.0, a.th.fg).bold()
    }
    /// Menyesuaikan diri dengan setelan dan isinya yang terbaru.
    fn refresh(&mut self, a: &mut App, now: f64) {
        let (wide, time) = match self.hello {
            Some((text, _)) => (a.gfx().width(text, Demo::hello_style(a)) + 60.0, a.ms(260.0)),
            None => (a.as_demo(|a| a.idle_width()), a.ms(260.0)),
        };
        let wide = if self.hello.is_some() { wide.max(204.0) } else { wide }.ceil();
        if self.width.to() <= 0.0 { self.width = Anim::still(wide) } else { self.width.go(now, wide, time, Ease::Smooth) }
        self.height.go(now, a.set.closed_height as f32, a.ms(200.0), Ease::Smooth);
        self.ctl.by_click = a.set.trigger == NotchTrigger::Click;
    }
    fn step(&mut self, a: &App, now: f64) {
        self.ctl.tick(now);
        if self.ctl.open != self.was_open {
            self.was_open = self.ctl.open;
            let (to, time, ease) = if self.was_open { (1.0, 420.0, Ease::Springy) } else { (0.0, 280.0, Ease::Smooth) };
            self.progress.go(now, to, a.ms(time), ease);
        }
    }
    fn moving(&self, now: f64) -> bool {
        self.progress.moving(now) || self.width.moving(now) || self.height.moving(now) || self.hello.is_some_and(|h| now - h.1 < WRITE)
    }
    fn draw(&self, a: &App, ui: &mut Ui, now: f64) {
        let (g, (r, p)) = (ui.g, self.shape(a, now));
        g.zoomed(1.0, r.cx(), r.y, || g.notch(rect(-r.w / 2.0, 0.0, r.w, r.h), p, &a.skin(None)));
        let closed = (1.0 - p * 4.0).clamp(0.0, 1.0);
        if closed > 0.0 {
            g.clip(r);
            g.alpha.set(closed);
            match self.hello {
                Some((text, since)) => {
                    // Terbuka dari kiri, seperti sedang ditulis.
                    let (style, share) = (Demo::hello_style(a), if a.ms(1.0) <= 0.0 { 1.0 } else { ((now - since) / WRITE).clamp(0.0, 1.0) as f32 });
                    let (wide, eased) = (g.width(text, style), if share < 0.5 { 4.0 * share.powi(3) } else { 1.0 - (2.0 - 2.0 * share).powi(3) / 2.0 });
                    let at = rect(r.cx() - wide / 2.0, r.y, wide + 4.0, self.height.to());
                    g.clip(rect(at.x, at.y, at.w * eased, at.h));
                    g.text(text, at, style);
                    g.unclip();
                }
                None => a.paint_closed(g, rect(r.cx() - self.width.to() / 2.0, r.y, self.width.to(), self.height.to()), now),
            }
            g.unclip();
        }
        let shown = ((p - 0.55) / 0.45).clamp(0.0, 1.0);
        if shown > 0.0 {
            let first = ui.hits.len();
            g.clip(r);
            g.alpha.set(shown);
            pages::home(a, ui, rect(r.cx() - PANEL_WIDTH / 2.0, r.y + INSIDE, PANEL_WIDTH, Demo::tall(a) - INSIDE));
            g.unclip();
            if !self.ctl.open {
                ui.hits.truncate(first);
            }
        }
        g.alpha.set(1.0);
    }
}

#[derive(Default)]
pub struct Intro {
    window: Option<Plain>,
    board: Board,
    /// HanzDeck baru dipasang, jadi belum ada pilihan yang perlu dipertahankan.
    first: bool,
    /// Setelan sebelum susunan siap pakai dipilih, dan susunan yang dipilih: 0 berarti tanpa susunan.
    base: Option<Settings>,
    preset: Option<usize>,
    step: usize,
    greeting: usize,
    greet: f64,
    demo: Demo,
    /// Pemandangan di panggungnya, dilukis di latar.
    scenery: Option<Picture>,
    starts: bool,
    look: Option<Look>,
    /// Pilihan yang disorot selama memakai keyboard, dan semua pilihan yang terakhir digambar.
    focus: Option<usize>,
    places: RefCell<Vec<(&'static str, i64)>>,
    /// Nama warna yang sedang ditunjuk, dan sejak kapan.
    tip: RefCell<Option<(String, f64)>>,
    glass: u64,
    stale: bool,
    /// Kapan gambarnya terakhir diperbarui, dan kapan terakhir digambar seluruhnya.
    drawn: f64,
    whole: f64,
}

struct Painted(Picture);

/// Gradasi yang sama di semua komputer, dipotong supaya memenuhi panggungnya.
fn scenery() -> Picture {
    const W: usize = 1050;
    const H: usize = 365;
    let wide = (H as f32 * STAGE.w / STAGE.h).round() as usize;
    let all = wallpaper::paint(&Recipe { kind: WallpaperKind::Gradient, palette: 6, seed: 4, grain: 14 }, W, H);
    let cut = (W - wide) / 2 * 4;
    let pixels = all.chunks_exact(W * 4).flat_map(|row| &row[cut..cut + wide * 4]).copied().collect();
    Picture { w: wide as u32, h: H as u32, pixels, id: 0x9E4A_1A01 }
}

fn languages() -> impl Iterator<Item = (AppLanguage, &'static str, &'static str)> {
    lang::AVAILABLE.iter().copied()
}

impl Intro {
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }
    pub fn front(&self) {
        if let Some(w) = &self.window {
            w.front();
        }
    }
    pub fn open(&mut self, a: &mut App, first: bool) {
        if self.window.is_some() {
            return self.front();
        }
        let look = Look::of(a.light);
        let Ok(window) = Plain::new("HanzDeck", SIZE, look.back, !a.light) else { return };
        let now = a.now();
        *self = Intro { window: Some(window), first, look: Some(look), ..Default::default() };
        self.demo.ctl.by_click = a.set.trigger == NotchTrigger::Click;
        a.background(|| Painted(scenery()), |a, p| a.with::<Intro>(|i, _| (i.scenery, i.stale) = (Some(p.0), true)));
        self.go(a, 0, now);
        self.front();
        self.paint(a, now);
    }
    fn close(&mut self, a: &mut App) {
        let first = self.first;
        *self = Intro::default();
        a.renew_gfx();
        // Tersimpan walau tidak ada yang diubah, jadi pengenalannya tidak muncul lagi.
        a.change(|_| {});
        if first {
            a.soon(App::introduced);
        }
    }
    fn go(&mut self, a: &mut App, step: usize, now: f64) {
        (self.step, self.focus, self.stale) = (step.min(STEPS.len() - 1), None, true);
        match self.step {
            0 => {
                let hello = t("Halo");
                self.greeting = GREETINGS.iter().position(|g| *g == hello).unwrap_or(0);
                self.greet(now);
            }
            1 if self.preset.is_none() => self.base = Some(a.set.clone()),
            3 => self.starts = shell::starts(),
            _ => {}
        }
        if self.step != 0 {
            self.demo.hello = None;
        }
        let open = self.step == 2;
        if open != self.demo.ctl.pinned {
            self.demo.ctl.toggle_pin();
        }
        if !open {
            self.demo.ctl.close();
        }
        self.demo.refresh(a, now);
    }
    fn greet(&mut self, now: f64) {
        self.demo.hello = Some((GREETINGS[self.greeting % GREETINGS.len()], now));
        (self.greeting, self.greet) = (self.greeting + 1, now + GREET);
    }

    /// Terbuka dan tidak sedang diperkecil.
    fn awake(&self) -> bool {
        self.window.as_ref().is_some_and(|w| w.size().0 > 0)
    }
    fn view(window: &Plain) -> View {
        (window.size().0 as f32 / SIZE.0, 0.0, 0.0)
    }
    fn paint(&mut self, a: &mut App, now: f64) {
        (self.stale, self.drawn, self.whole) = (false, now, now);
        let Some(mut window) = self.window.take() else { return };
        if let Some(s) = window.take() {
            self.render(a, &s, Intro::view(&window), now);
            window.present(s, None);
        }
        self.window = Some(window);
    }
    fn paint_stage(&mut self, a: &mut App, now: f64) {
        let Some(mut window) = self.window.take() else { return };
        if let (true, Some(s)) = (window.holds(), window.take()) {
            let part = self.render_stage(a, &s, Intro::view(&window), now);
            window.present(s, Some(part));
            self.drawn = now;
        } else {
            self.stale = true;
        }
        self.window = Some(window);
    }
    fn render(&mut self, a: &mut App, s: &Surface, view: View, now: f64) {
        let (mut board, th) = (std::mem::take(&mut self.board), a.th);
        a.as_demo(|a| a.draw_board(&mut board, view, s, th, |a, ui| self.draw(a, ui, now)));
        self.board = board;
    }
    /// Selama notch contohnya bergerak, cukup bagian atas panggungnya yang digambar ulang; yang lain tidak berubah.
    /// Mengembalikan daerahnya dalam piksel.
    fn render_stage(&mut self, a: &mut App, s: &Surface, view: View, now: f64) -> Rect {
        let tall = if self.demo.progress.at(now) > 0.0 || self.demo.ctl.open { STAGE.h } else { 92.0 };
        let (k, (mut board, th)) = (view.0, (std::mem::take(&mut self.board), a.th));
        let part = rect((STAGE.x * k).floor(), (STAGE.y * k).floor(), (STAGE.w * k).ceil(), (tall * k).ceil());
        a.as_demo(|a| a.draw_board_part(&mut board, view, s, part, th, |a, ui| self.draw_stage(a, ui, now)));
        self.board = board;
        part
    }

    // ---------------------------------------------------------------- menggambar

    /// Panggung di bagian atas: pemandangan, notch contoh, dan yang ada di sekelilingnya.
    fn draw_stage(&self, a: &App, ui: &mut Ui, now: f64) {
        let (g, look, s) = (ui.g, self.look.unwrap_or_else(|| Look::of(a.light)), &a.set);
        g.fill(rect(-1.0, -1.0, SIZE.0 + 2.0, SIZE.1 + 2.0), 0.0, look.back);
        g.clip(STAGE);
        match &self.scenery {
            Some(p) => g.picture(p, STAGE, 14.0),
            None => g.fill(STAGE, 14.0, hex("#11153A")),
        }
        // Dock dan bar atas kecil, serta ajakan mencoba, sesuai langkahnya.
        if s.bar_on {
            g.fill(rect(STAGE.x, STAGE.y, STAGE.w, 24.0), 0.0, rgba(0x101016, 0x73));
            for (x, d) in [(STAGE.x, "M0,0 H14 A14,14 0 0 0 0,14 Z"), (STAGE.right() - 14.0, "M14,0 H0 A14,14 0 0 1 14,14 Z")] {
                g.shape(d, x, STAGE.y, 1.0, look.back);
            }
        }
        if s.dock_on && matches!(self.step, 1 | 2) {
            let dock = rect(STAGE.cx() - 110.0, STAGE.bottom() - 52.0, 220.0, 42.0);
            g.fill(dock, 16.0, rgba(0x202028, 0x80));
            g.frame(dock.inset(0.5, 0.5), 15.5, rgba(0xFFFFFF, 0x30), 1.0);
            for (i, c) in ["#0A84FF", "#34C759", "#FF9F0A", "#FF6482", "#BF5AF2", "#64D2FF"].iter().enumerate() {
                g.fill(rect(dock.x + 12.0 + i as f32 * 34.0, dock.y + 8.0, 26.0, 26.0), 7.0, hex(c));
            }
        }
        self.demo.draw(a, ui, now);
        if self.step == 3 {
            let text = t(if s.trigger == NotchTrigger::Hover { "Coba arahkan mouse ke notch di atas" } else { "Coba klik notch di atas" });
            let style = Txt::new(13.0, rgb(0xF5F5F7)).center();
            let wide = g.width(&text, style) + 28.0;
            let tip = rect(STAGE.cx() - wide / 2.0, STAGE.bottom() - 49.0, wide, 31.0);
            g.fill(tip, 15.5, rgba(0x101016, 0xB3));
            ui.text(&text, tip, style);
        }
        g.unclip();
    }
    fn draw(&self, a: &App, ui: &mut Ui, now: f64) {
        self.draw_stage(a, ui, now);
        let (g, look) = (ui.g, self.look.unwrap_or_else(|| Look::of(a.light)));
        self.places.borrow_mut().clear();
        let (title, body) = STEPS[self.step];
        let head = Txt::new(26.0, look.ink).bold().wrap().top();
        let tall = g.measure(&t(title), head, 268.0).1;
        ui.text(&t(title), rect(28.0, 328.0, 268.0, tall + 2.0), head);
        lines(ui, &t(body), rect(28.0, 328.0 + tall + 10.0, 268.0, 200.0), Txt::new(14.0, look.ink.fade(0.78)), 21.0);
        match self.step {
            0 => self.draw_language(a, ui, &look),
            1 => self.draw_presets(ui, &look),
            2 => self.draw_look(a, ui, &look),
            _ => self.draw_rest(a, ui, &look),
        }
        let y = SIZE.1 - 52.0;
        ui.text(&f("Langkah {0} dari {1}", &[&(self.step + 1), &STEPS.len()]), rect(28.0, y, 300.0, 32.0), Txt::new(14.0, look.ink.fade(0.72)));
        let next = t(if self.step + 1 == STEPS.len() { "Mulai pakai HanzDeck" } else { "Lanjut" });
        let b = rect(844.0 - self.button_width(ui, &next).max(120.0), y, self.button_width(ui, &next).max(120.0), 32.0);
        if self.step > 0 {
            let back = t("Kembali");
            let w = self.button_width(ui, &back).max(96.0);
            self.button(ui, &look, rect(b.x - GAP - w, y, w, 32.0), &back, ("kembali", 0), true, false);
        }
        self.button(ui, &look, b, &next, ("lanjut", 0), true, true);

        let mut tip = self.tip.borrow_mut();
        *tip = ui.tip.take().map(|(_, text, _)| {
            let since = tip.as_ref().filter(|t| t.0 == text).map_or(now, |t| t.1);
            (text, since)
        });
        if let (Some((text, _)), Some(m)) = (tip.as_ref().filter(|t| now - t.1 >= TIP), ui.mouse) {
            pages::tip(ui, text, m, rect(0.0, 0.0, SIZE.0, SIZE.1));
        }
    }

    fn act(what: &'static str, n: i64) -> Act {
        Act::Part(NAME, what, n)
    }
    /// Mencatat tempat yang bisa dipilih, juga dengan keyboard; yang sedang disorot diberi garis tepi.
    fn place(&self, ui: &mut Ui, look: &Look, r: Rect, radius: f32, call: (&'static str, i64)) {
        ui.hit(r, Intro::act(call.0, call.1));
        let mut all = self.places.borrow_mut();
        if self.focus == Some(all.len()) {
            ui.g.frame(r.inset(-2.0, -2.0), radius + 2.0, look.ink, 2.0);
        }
        all.push(call);
    }
    fn button_width(&self, ui: &Ui, label: &str) -> f32 {
        ui.g.width(label, Txt::new(14.0, rgb(0))) + 24.0
    }
    #[allow(clippy::too_many_arguments)]
    fn button(&self, ui: &mut Ui, look: &Look, r: Rect, label: &str, call: (&'static str, i64), on: bool, main: bool) {
        let down = ui.pressed == Some(Intro::act(call.0, call.1)) && ui.over(r);
        let ink = if main {
            ui.g.fill(r, 4.0, look.accent.fade(if down { 0.8 } else if ui.over(r) { 0.9 } else { 1.0 }));
            look.on_accent
        } else {
            ui.g.fill(r, 4.0, if on && ui.over(r) { look.over } else { look.fill });
            ui.g.frame(r.inset(0.5, 0.5), 3.5, look.edge, 1.0);
            look.ink
        };
        ui.text(label, r, Txt::new(14.0, ink.fade(if !on { 0.36 } else if down { 0.72 } else { 1.0 })).center());
        if on {
            self.place(ui, look, r, 4.0, call);
        }
    }
    /// Pilihan berbentuk ubin dengan tulisan sejauh `pad` dari tepinya; garis tepi aksen menandai yang dipakai.
    #[allow(clippy::too_many_arguments)]
    fn tile(&self, ui: &mut Ui, look: &Look, r: Rect, label: &str, pad: f32, chosen: bool, call: (&'static str, i64)) {
        ui.g.fill(r, 8.0, if ui.over(r) { look.over } else { look.fill });
        ui.g.frame(r.inset(0.5, 0.5), 7.5, look.edge, 1.0);
        if chosen {
            ui.g.frame(r.inset(1.0, 1.0), 7.0, look.accent, 2.0);
        }
        let style = Txt { weight: if chosen { 600 } else { 400 }, ..Txt::new(14.0, look.ink) };
        ui.text(label, r.inset(pad, 4.0), style.wrap().center());
        self.place(ui, look, r, 8.0, call);
    }
    /// Ubin dalam tiga kolom yang sama lebar; mengembalikan tepi bawahnya.
    fn grid(&self, ui: &mut Ui, look: &Look, all: &[(String, bool)], what: &'static str) -> f32 {
        let cell = CHOICES.w / 3.0;
        let style = Txt::new(14.0, look.ink).bold().wrap();
        let tall = all.iter().map(|x| ui.g.measure(&x.0, style, cell - GAP - 2.0 * PAD).1 + 16.0).fold(TILE, f32::max).ceil();
        for (i, (label, chosen)) in all.iter().enumerate() {
            let r = rect(CHOICES.x + (i % 3) as f32 * cell, CHOICES.y + (i / 3) as f32 * (tall + GAP), cell - GAP, tall);
            self.tile(ui, look, r, label, PAD, *chosen, (what, i as i64));
        }
        CHOICES.y + all.len().div_ceil(3) as f32 * (tall + GAP)
    }
    /// Label di kiri, pilihannya di kanan. Mengembalikan tepi bawahnya dan letak pilihannya, yang setinggi `tall`.
    fn line(&self, ui: &Ui, look: &Look, y: f32, label: &str, tall: f32) -> (f32, Rect) {
        let style = Txt::new(14.0, look.ink).wrap();
        let words = t(label);
        let text = if label.is_empty() { 0.0 } else { ui.g.measure(&words, style, LABEL - 12.0).1 };
        let high = (text + GAP).max(tall + GAP).max(LINE).ceil();
        ui.text(&words, rect(CHOICES.x, y, LABEL - 12.0, high - GAP), style);
        (y + high, rect(CHOICES.x + LABEL, y + (high - GAP - tall) / 2.0, CHOICES.w - LABEL, tall))
    }
    /// Satu baris ubin selebar tulisannya. Bila barisnya tidak muat, jarak di dalam ubinnya yang dirapatkan, bukan tulisannya.
    fn tiles(&self, ui: &mut Ui, look: &Look, y: f32, label: &str, all: &[(&str, bool)], what: &'static str) -> f32 {
        let (next, r) = self.line(ui, look, y, label, TILE);
        let style = Txt::new(14.0, look.ink).bold();
        let wide: Vec<(String, f32)> = all.iter().map(|x| (t(x.0), ui.g.width(&t(x.0), style) + 2.0 * PAD)).collect();
        let whole = wide.iter().map(|w| w.1 + GAP).sum::<f32>() - GAP;
        let less = ((whole - r.w) / all.len() as f32).clamp(0.0, 2.0 * PAD - 6.0);
        let mut x = r.x;
        for (i, (label, w)) in wide.iter().enumerate() {
            self.tile(ui, look, rect(x, r.y, w - less, TILE), label, PAD - less / 2.0 - 0.5, all[i].1, (what, i as i64));
            x += w - less + GAP;
        }
        next
    }

    fn draw_language(&self, a: &App, ui: &mut Ui, look: &Look) {
        let all: Vec<(String, bool)> = languages().map(|l| (l.2.to_owned(), l.1 == lang::code())).collect();
        let y = self.grid(ui, look, &all, "bahasa");
        self.tiles(ui, look, y, "Format jam", &CLOCKS.map(|c| (c.0, c.1 == a.set.clock)), "jam");
    }
    fn draw_presets(&self, ui: &mut Ui, look: &Look) {
        let keep = if self.first { ("Biasa", "Notch lengkap saja. Dock dan bar atas bisa dinyalakan kapan saja.") } else { ("Seperti sekarang", "Semua pengaturan tetap seperti sekarang.") };
        let (now, names): (usize, Vec<(&str, &str)>) = (self.preset.unwrap_or(0), [keep].into_iter().chain(PRESETS.iter().map(|p| (p.name, p.note))).collect());
        let all: Vec<(String, bool)> = names.iter().enumerate().map(|(i, n)| (t(n.0), i == now)).collect();
        let y = self.grid(ui, look, &all, "susunan");
        ui.text(&t(names[now].1), rect(CHOICES.x + 2.0, y + 6.0, CHOICES.w - 10.0, 60.0), Txt::new(13.0, look.ink.fade(0.78)).wrap().top());
    }
    fn draw_look(&self, a: &App, ui: &mut Ui, look: &Look) {
        let s = &a.set;
        let y = self.tiles(ui, look, CHOICES.y, "Tema", &THEMES.map(|c| (c.0, c.1 == s.theme)), "tema");
        let (y, r) = self.line(ui, look, y, "Warna aksen", 34.0);
        for (i, (color, name)) in ACCENTS.iter().enumerate() {
            let b = rect(r.x + i as f32 * 48.0, r.y, 42.0, 34.0);
            let chosen = s.accent.eq_ignore_ascii_case(color);
            if chosen || ui.over(b) {
                ui.g.frame(b.inset(1.0, 1.0), 10.0, if chosen { look.accent } else { look.ink.fade(0.55) }, 2.0);
            }
            ui.g.fill(b.inset(4.0, 4.0), 7.0, hex(color));
            ui.g.frame(b.inset(4.5, 4.5), 6.5, rgba(0x808080, 0x60), 1.0);
            ui.tip(b, t(name), false);
            self.place(ui, look, b, 11.0, ("aksen", i as i64));
        }
        self.tiles(ui, look, y, "Gaya", &STYLES.map(|c| (c.0, (c.1, c.2) == (s.style, s.backdrop))), "gaya");
    }
    fn draw_rest(&self, a: &App, ui: &mut Ui, look: &Look) {
        let s = &a.set;
        let y = self.tiles(ui, look, CHOICES.y, "Buka dengan", &TRIGGERS.map(|c| (c.0, c.1 == s.trigger)), "buka");
        let (y, r) = self.line(ui, look, y, "", 32.0);
        let (on, label) = (own_data(a), t("Mulai saat masuk Windows"));
        let (b, share) = (rect(r.x, r.cy() - 10.0, 20.0, 20.0), if on { 1.0 } else { 0.36 });
        if self.starts {
            ui.g.fill(b, 4.0, look.accent.fade(share));
            ui.glyph("\u{E73E}", b, 12.0, look.on_accent);
        } else {
            ui.g.fill(b, 4.0, if on && ui.over(r) { look.over } else { look.fill });
            ui.g.frame(b.inset(0.5, 0.5), 3.5, look.ink.fade(0.55 * share), 1.0);
        }
        let whole = rect(r.x, r.y, 28.0 + ui.g.width(&label, Txt::new(14.0, look.ink)) + 4.0, 32.0);
        ui.text(&label, rect(r.x + 28.0, r.y, whole.w, 32.0), Txt::new(14.0, look.ink.fade(share)));
        if on {
            self.place(ui, look, whole, 4.0, ("mulai", 0));
        }

        let (y, r) = self.line(ui, look, y, "Kota untuk cuaca dan jadwal salat", 32.0);
        let city = s.place.as_ref().map_or_else(|| t("Pilih kota"), |p| p.name.clone());
        let w = self.button_width(ui, &city).min(r.w);
        self.button(ui, look, Rect { w, ..r }, &city, ("kota", 0), true, false);

        let (_, r) = self.line(ui, look, y, "Status Claude Code di notch", 32.0);
        let off = a.part::<Coding>().is_none_or(|c| c.connection() == Connection::Off);
        let label = t(if off { "Hubungkan" } else { "Terhubung" });
        let w = self.button_width(ui, &label);
        self.button(ui, look, Rect { w, ..r }, &label, ("ai", 0), off, false);
    }
}

/// Salinan uji dengan folder data sendiri tidak boleh ikut berjalan saat Windows dimulai.
fn own_data(a: &App) -> bool {
    a.store().0 == crate::default_folder()
}
/// Paragraf dengan jarak baris sendiri.
fn lines(ui: &Ui, text: &str, r: Rect, style: Txt, tall: f32) {
    use windows::Win32::Graphics::DirectWrite::DWRITE_LINE_SPACING_METHOD_UNIFORM;
    if let Ok(l) = ui.g.layout(text, &style.wrap().top(), r.w, r.h) {
        let _ = unsafe { l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, tall, tall * 0.76) };
        ui.g.draw(&l, r.x, r.y, style.color);
    }
}

impl Part for Intro {
    fn name(&self) -> &'static str {
        NAME
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        match what {
            // Dari Pengaturan: pengenalan dibuka di atasnya, sedangkan tur membutuhkan notch yang tidak tertutup.
            "ulangi" => self.open(a, false),
            "tur" => a.soon(|a| {
                a.options_input(Pane::Close);
                a.show_tour();
            }),
            _ if self.window.is_none() => {}
            "kembali" => self.go(a, self.step.saturating_sub(1), now),
            "lanjut" if self.step + 1 == STEPS.len() => self.close(a),
            "lanjut" => self.go(a, self.step + 1, now),
            "bahasa" => {
                let Some(l) = languages().nth(n as usize).filter(|l| l.1 != lang::code()) else { return };
                a.change(|s| s.language = l.0);
                self.go(a, 0, now);
            }
            "jam" => a.change(|s| s.clock = CLOCKS[n as usize % 3].1),
            "susunan" => {
                let mut next = self.base.clone().unwrap_or_else(|| a.set.clone());
                // Bahasa dan format jam dari langkah pertama bisa saja diganti lagi sesudah susunannya dipilih.
                (next.language, next.clock) = (a.set.language, a.set.clock);
                self.preset = Some(n as usize);
                if let Some(p) = (n as usize).checked_sub(1).and_then(|i| PRESETS.get(i)) {
                    p.apply(&mut next);
                }
                a.change(|s| *s = next);
            }
            "tema" => a.change(|s| s.theme = THEMES[n as usize % 3].1),
            "aksen" => a.change(|s| s.accent = ACCENTS[n as usize % ACCENTS.len()].0.into()),
            "gaya" => a.change(|s| (s.style, s.backdrop) = (STYLES[n as usize % 3].1, STYLES[n as usize % 3].2)),
            "buka" => a.change(|s| s.trigger = TRIGGERS[n as usize % 2].1),
            "mulai" if own_data(a) && shell::set_starts(!self.starts) => self.starts = !self.starts,
            "kota" | "ai" => {
                let Some(hwnd) = self.window.as_ref().map(|w| w.hwnd) else { return };
                a.owned_by(hwnd, |a| if what == "kota" { a.pick_place(|a, p| a.change(|s| s.place = Some(p))) } else { a.order(("aicoding", "hubungkan", 1)) });
            }
            _ => {}
        }
        self.stale = true;
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(window) = self.window.take_if(|w| w.id() == id) else { return false };
        let (mut call, view) = (None, Intro::view(&window));
        let all = self.places.borrow().clone();
        let inside = |demo: &Demo, a: &App, x: i32, y: i32| demo.shape(a, now).0.has((x as f32 / view.0, y as f32 / view.0));
        match pane {
            Pane::Close => {
                self.close(a);
                return true;
            }
            Pane::Key(k) => match VIRTUAL_KEY(k) {
                // Enter menjalankan tombol yang disorot, atau tombol utamanya.
                VK_RETURN => call = self.focus.and_then(|i| all.get(i)).filter(|c| matches!(c.0, "kembali" | "kota" | "ai")).copied().or(Some(("lanjut", 0))),
                VK_SPACE => call = self.focus.and_then(|i| all.get(i)).copied(),
                VK_TAB | VK_RIGHT | VK_DOWN | VK_LEFT | VK_UP if !all.is_empty() => {
                    let back = matches!(VIRTUAL_KEY(k), VK_LEFT | VK_UP) || VIRTUAL_KEY(k) == VK_TAB && held(VK_SHIFT);
                    let last = all.len() - 1;
                    self.focus = Some(match self.focus {
                        None => if back { last } else { 0 },
                        Some(i) if back => i.checked_sub(1).unwrap_or(last),
                        Some(i) => if i >= last { 0 } else { i + 1 },
                    });
                }
                _ => {}
            },
            Pane::Paint | Pane::Char(_) | Pane::Blur => {}
            pane => {
                let mut free = false;
                match pane {
                    Pane::Move(x, y) => {
                        window.track();
                        let here = inside(&self.demo, a, x, y);
                        if here != std::mem::replace(&mut self.demo.inside, here) {
                            if here { self.demo.ctl.entered(now) } else { self.demo.ctl.left(now) }
                        }
                    }
                    Pane::Leave if std::mem::take(&mut self.demo.inside) => self.demo.ctl.left(now),
                    Pane::Down(..) => self.focus = None,
                    Pane::Up(x, y) => free = inside(&self.demo, a, x, y) && !self.board.hits_at(view, x, y),
                    _ => {}
                }
                let mut board = std::mem::take(&mut self.board);
                a.board_pane(&mut board, view, pane);
                self.board = board;
                if let Pane::Move(x, y) = pane {
                    // Ubin dan warna memakai kursor tangan, tombol tidak.
                    let over = self.board.act_at(view, x, y);
                    window.hand(matches!(over, Some(Act::Part(NAME, what, _)) if !["kembali", "lanjut", "kota", "ai", "mulai"].contains(&what)));
                }
                if free {
                    self.demo.ctl.clicked(now);
                }
            }
        }
        (self.window, self.stale) = (Some(window), true);
        if let Some((what, n)) = call {
            Part::act(self, a, what, n, now);
        }
        true
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if !self.awake() {
            self.stale = false; // digambar lagi begitu jendelanya kembali
            return;
        }
        if self.step == 0 && now >= self.greet {
            self.greet(now);
            self.demo.refresh(a, now);
        }
        self.demo.step(a, now);
        if self.glass != a.glass_id() {
            (self.glass, self.stale) = (a.glass_id(), true);
        }
        self.stale |= self.tip.borrow().as_ref().is_some_and(|t| now - t.1 >= TIP && self.whole - t.1 < TIP);
        if now - self.whole >= 1000.0 {
            // Jam dan statusnya berganti tiap detik.
            self.demo.refresh(a, now);
            self.stale = true;
        }
        let moving = self.demo.moving(now);
        if moving && !self.stale {
            self.paint_stage(a, now);
        }
        // Gambar terakhirnya utuh, supaya isi notch contohnya juga bisa diklik.
        if self.stale || !moving && self.demo.moving(self.drawn) {
            self.paint(a, now);
        }
    }
    fn moving(&self, now: f64) -> bool {
        self.demo.moving(now) && self.awake()
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        self.window.as_ref().filter(|_| self.awake())?;
        let greet = (self.step == 0).then_some(self.greet);
        let tip = self.tip.borrow().as_ref().map(|t| t.1 + TIP).filter(|t| *t > self.whole);
        [Some(if self.stale { now } else { self.whole + 1000.0 }), greet, tip, self.demo.ctl.due()].into_iter().flatten().reduce(f64::min)
    }
    fn settings_changed(&mut self, a: &mut App, _before: &Settings, now: f64) {
        if self.window.is_some() {
            self.demo.refresh(a, now);
            self.stale = true;
        }
    }
    fn display(&mut self, a: &mut App, _now: f64) {
        if let Some(w) = &self.window {
            let look = Look::of(a.light);
            w.dress(look.back, !a.light);
            (self.look, self.stale) = (Some(look), true);
        }
    }
    fn heard(&mut self, _a: &mut App, _news: Box<dyn Any + Send>, _now: f64) {
        self.stale = true;
    }
    fn quit(&mut self, _a: &mut App) {
        self.window = None;
    }
}

#[cfg(test)]
pub fn photos(a: &mut App, save: &dyn Fn(&Surface, &str)) {
    let (set, light, stats, song) = (a.set.clone(), a.light, a.stats, (a.track.take(), a.cover.take()));
    for (dark, suffix) in [(true, ""), (false, "-terang")] {
        (a.set, a.light, a.stats) = (Settings { place: None, theme: if dark { NotchTheme::Dark } else { NotchTheme::Light }, ..Default::default() }, !dark, crate::app::sample_stats());
        a.th = crate::theme::Theme::of(&a.set, !dark);
        a.with::<Intro>(|i, a| i.open(a, true));
        let shot = |a: &mut App, step: usize, name: &str| {
            a.with::<Intro>(|i, a| {
                i.scenery.get_or_insert_with(scenery);
                if i.step != step {
                    i.go(a, step, 0.0);
                }
                // Semua gerakannya sudah selesai.
                i.demo.step(a, 0.0);
                i.demo.hello = i.demo.hello.map(|h| (h.0, -1e9));
                for x in [&mut i.demo.progress, &mut i.demo.width, &mut i.demo.height] {
                    *x = Anim::still(x.to());
                }
                // Mengubah setelan membaca ulang tema Windows di komputer ini.
                (a.light, i.look) = (!dark, None);
                let s = Surface::new((SIZE.0 * 1.5) as i32, (SIZE.1 * 1.5) as i32).unwrap();
                i.render(a, &s, (1.5, 0.0, 0.0), 9e9);
                save(&s, &format!("{name}{suffix}"));
            });
            a.stats = crate::app::sample_stats();
        };
        shot(a, 0, "kenalan-1");
        shot(a, 1, "kenalan-2");
        a.order((NAME, "susunan", 1));
        a.part_mut::<Intro>().unwrap().focus = Some(2);
        shot(a, 1, "kenalan-2-macos");
        a.order((NAME, "susunan", 0));
        shot(a, 2, "kenalan-3");
        a.order((NAME, "gaya", 2));
        a.order((NAME, "aksen", 3));
        shot(a, 2, "kenalan-3-melayang");
        shot(a, 3, "kenalan-4");
        a.with::<Intro>(|i, _| *i = Intro::default());
        a.soon(|_| {});
        a.run_soon();
    }
    (a.set, a.light, a.stats, a.track, a.cover) = (set, light, stats, song.0, song.1);
    a.th = crate::theme::Theme::of(&a.set, light);
}

#[cfg(test)]
mod tests {
    use super::{super::{places::Places, trial}, *};
    use crate::{Page, settings::{DockItem, DockKind}};

    fn open(a: &mut App, first: bool) {
        a.with::<Intro>(|i, a| i.open(a, first));
    }
    fn press(a: &mut App, what: &'static str, n: i64) {
        a.order((NAME, what, n));
    }
    fn step(a: &App) -> usize {
        a.part::<Intro>().unwrap().step
    }

    #[test]
    fn langkahnya_berurutan_dan_pilihannya_langsung_berlaku() {
        trial("kenalan", |a| {
            let file = a.store().0.join("pengaturan.json");
            open(a, true);
            assert!(a.introducing() && !file.exists());
            press(a, "jam", 1);
            assert_eq!(a.set.clock, ClockStyle::Hours24);
            press(a, "lanjut", 0);
            press(a, "susunan", 1);
            assert!(a.set.dock_on && a.set.dock_hide_taskbar && a.set.bar_on && a.set.clock == ClockStyle::Hours24);
            // Susunan lain mulai dari keadaan semula, bukan dari susunan sebelumnya.
            press(a, "susunan", 2);
            assert!(!a.set.dock_on && a.set.notch_minimal);
            press(a, "susunan", 0);
            assert_eq!(a.set, Settings { clock: ClockStyle::Hours24, ..Settings::default().normalize() });
            press(a, "lanjut", 0);
            for (what, n) in [("tema", 1), ("aksen", 4), ("gaya", 1)] {
                press(a, what, n);
            }
            assert_eq!((a.set.theme, a.set.accent.as_str(), a.set.backdrop), (NotchTheme::Light, "#BF5AF2", NotchBackdrop::Glass));
            assert!(a.part::<Intro>().unwrap().demo.ctl.pinned, "notch contohnya terbuka selama tampilannya dipilih");
            press(a, "lanjut", 0);
            press(a, "buka", 1);
            assert!(a.set.trigger == NotchTrigger::Click && !a.part::<Intro>().unwrap().demo.ctl.open);
            press(a, "kembali", 0);
            assert_eq!(step(a), 2);
            press(a, "lanjut", 0);
            press(a, "lanjut", 0);
            a.run_soon();
            assert!(!a.part::<Intro>().unwrap().is_open() && file.exists());
            assert!(a.introducing(), "sesudahnya tur");
        });
    }

    #[test]
    fn bahasa_berganti_di_tengah_jalan() {
        trial("kenalan-bahasa", |a| {
            let _after = lang::only("id");
            open(a, true);
            let at = languages().position(|l| l.1 == "es").unwrap();
            assert_eq!(languages().map(|l| l.1).collect::<Vec<_>>(), ["id", "ms", "en", "ru", "es"]);
            press(a, "bahasa", at as i64);
            assert_eq!((a.set.language, lang::code(), step(a)), (AppLanguage::Spanish, "es", 0));
            assert_eq!(a.part::<Intro>().unwrap().demo.hello.unwrap().0, "Hola");
            a.with::<Intro>(|i, a| i.step(a, a.now() + GREET + 50.0));
            assert_eq!(a.part::<Intro>().unwrap().demo.hello.unwrap().0, "Olá");
        });
    }

    #[test]
    fn dibuka_lagi_tidak_mengubah_apa_apa_sendiri() {
        trial("kenalan-lagi", |a| {
            a.change(|s| (s.accent, s.dock_items) = ("#FF9F0A".into(), vec![DockItem::of(DockKind::Trash)]));
            let before = a.set.clone();
            press(a, "ulangi", 0);
            for _ in 0..3 {
                press(a, "lanjut", 0);
            }
            let id = a.part::<Intro>().unwrap().window.as_ref().unwrap().id();
            a.with::<Intro>(|i, a| assert!(i.layer(a, id, Pane::Close, 0.0)));
            a.run_soon();
            assert!(a.set == before && !a.introducing(), "tanpa tur, karena bukan pemasangan baru");
        });
    }

    #[test]
    fn keyboard_dan_kota() {
        trial("kenalan-keyboard", |a| {
            open(a, false);
            let (k, size) = a.part::<Intro>().unwrap().window.as_ref().map(|w| (w.scale(), w.size())).unwrap();
            assert!((size.0 as f32 - SIZE.0 * k).abs() <= 1.0 && (size.1 as f32 - SIZE.1 * k).abs() <= 1.0, "{size:?}");
            let key = |a: &mut App, k: VIRTUAL_KEY| {
                a.with::<Intro>(|i, a| {
                    let id = i.window.as_ref().unwrap().id();
                    i.layer(a, id, Pane::Key(k.0), 0.0);
                    i.paint(a, 0.0);
                });
            };
            key(a, VK_TAB);
            key(a, VK_RIGHT);
            key(a, VK_RIGHT);
            key(a, VK_RIGHT);
            key(a, VK_RIGHT);
            key(a, VK_RIGHT);
            key(a, VK_RIGHT);
            key(a, VK_SPACE);
            assert_eq!(a.set.clock, CLOCKS[1].1, "lima bahasa, lalu format jam");
            (0..3).for_each(|_| key(a, VK_RETURN));
            assert_eq!(step(a), 3, "Enter menjalankan tombol utamanya");
            press(a, "kota", 0);
            a.with::<Places>(|p, a| p.choose_sample(a));
            a.run_soon();
            assert!(a.set.place.is_some());
            // Sakelar mulai bersama Windows tidak berlaku untuk salinan dengan folder data sendiri.
            press(a, "mulai", 0);
            assert!(!own_data(a) && a.part::<Intro>().unwrap().starts == shell::starts());
        });
    }

    /// Menggambar ulang sebagian harus menghasilkan gambar yang sama dengan menggambar seluruhnya.
    #[test]
    fn panggung_yang_digambar_ulang_sama_dengan_aslinya() {
        trial("kenalan-sebagian", |a| {
            open(a, false);
            press(a, "susunan", 1);
            for step in [0, 2] {
                a.with::<Intro>(|i, a| {
                    i.go(a, step, 1000.0);
                    i.demo.step(a, 1000.0);
                    let (one, two) = (Surface::new(1296, 938).unwrap(), Surface::new(1296, 938).unwrap());
                    i.render(a, &one, (1.5, 0.0, 0.0), 1100.0);
                    let part = i.render_stage(a, &one, (1.5, 0.0, 0.0), 1300.0);
                    i.render(a, &two, (1.5, 0.0, 0.0), 1300.0);
                    assert!(part.h == if step == 0 { 138.0 } else { 438.0 });
                    let wrong = one.pixels().chunks_exact(4).zip(two.pixels().chunks_exact(4)).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 1)).count();
                    assert_eq!(wrong, 0, "langkah {step}");
                });
            }
        });
    }

    #[test]
    fn nama_warna_muncul_setelah_ditunjuk_sebentar() {
        trial("kenalan-warna", |a| {
            open(a, false);
            (0..2).for_each(|_| press(a, "lanjut", 0));
            a.with::<Intro>(|i, a| {
                let (id, k) = i.window.as_ref().map(|w| (w.id(), Intro::view(w).0)).unwrap();
                i.paint(a, 0.0);
                // Warna kedua, di baris kedua.
                let (x, y) = (CHOICES.x + LABEL + 48.0 + 20.0, CHOICES.y + TILE + GAP + 20.0);
                i.layer(a, id, Pane::Move((x * k) as i32, (y * k) as i32), 10.0);
                i.step(a, 20.0);
                assert_eq!(i.tip.borrow().as_ref().map(|t| t.0.clone()).as_deref(), Some("Biru"));
                assert!(i.wake(a, 20.0).unwrap() <= 420.0);
                let before = i.drawn;
                i.step(a, 430.0);
                assert!(i.drawn > before, "digambar lagi bersama namanya");
                i.layer(a, id, Pane::Down((x * k) as i32, (y * k) as i32), 500.0);
                i.layer(a, id, Pane::Up((x * k) as i32, (y * k) as i32), 510.0);
            });
            assert_eq!(a.set.accent, ACCENTS[1].0, "kliknya sampai ke warna yang ditunjuk");
        });
    }

    #[test]
    fn notch_contoh_terbuka_saat_ditunjuk() {
        trial("kenalan-contoh", |a| {
            open(a, false);
            (0..3).for_each(|_| press(a, "lanjut", 0));
            a.with::<Intro>(|i, a| {
                let (id, k) = i.window.as_ref().map(|w| (w.id(), Intro::view(w).0)).unwrap();
                let at = |x: f32, y: f32| Pane::Move((x * k) as i32, (y * k) as i32);
                i.demo.width = Anim::still(i.demo.width.to());
                i.layer(a, id, at(STAGE.cx(), STAGE.y + 10.0), 1000.0);
                i.step(a, 1050.0);
                assert!(!i.demo.ctl.open, "hanya lewat");
                i.step(a, 1100.0);
                assert!(i.demo.ctl.open);
                i.step(a, 2000.0);
                let (r, p) = i.demo.shape(a, 2000.0);
                assert!(p == 1.0 && r.w == PANEL_WIDTH && r.h == Demo::tall(a));
                i.paint(a, 2000.0);
                assert!(i.board.has_hits());
                i.layer(a, id, at(STAGE.x + 5.0, STAGE.bottom() + 60.0), 2100.0);
                i.step(a, 2500.0);
                assert!(!i.demo.ctl.open);
            });
            assert!(!a.notch_open() && a.page == Page::Home, "notch yang asli tidak ikut terbuka");
        });
    }
}
