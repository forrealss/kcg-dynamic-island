//! Widget di desktop: kartu kecil yang bisa digeser, diklik, dan diatur lewat klik kanan. Isinya digambar `widget_art`.
use super::{
    Call, Part,
    calendar::Calendar,
    flyout::{Beside, Spot},
    sensor::Sensors,
    today::Today,
    water::Drink,
    widget_art::{self, extent, name, page_of, sizes},
};
use crate::{
    Field, FieldId,
    app::{App, Board, View},
    clock,
    core::widgets::{self as grid, Area},
    geom::{Rect, rect},
    gfx::{Face, Surface, Txt},
    lang::{f, t},
    motion::{Anim, Ease},
    options::{Action, Editor, Paper, Rows, SMALL, TALL, TRASH, word},
    settings::{Settings, Widget, WidgetKind, WidgetSize},
    theme::{Color, Theme, WHITE, hex, rgb, rgba},
    ui::{Drawn, Ui},
    win::{
        appwindows, icons,
        layer::{Layer, Level},
        shell,
        window::{self, Monitor, Pane},
    },
};
use std::{
    any::Any,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;

const NOTE: FieldId = FieldId::Part("widget.catatan");
/// Catatan disimpan setelah ketikannya berhenti selama ini.
const SAVE: f64 = 600.0;
/// Setelah berpindah jendela, urutannya baru tenang sesaat kemudian.
const SETTLE: f64 = 250.0;
const RADIUS: f32 = 22.0;

pub fn size_name(s: WidgetSize) -> &'static str {
    match s {
        WidgetSize::Small => "Kecil",
        WidgetSize::Wide => "Lebar",
        WidgetSize::Tall => "Tinggi",
        WidgetSize::Large => "Besar",
    }
}
fn takes_color(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::Note | WidgetKind::Date | WidgetKind::Tasks)
}
/// Isinya bisa dipilih pengguna, misalnya kota atau folder foto.
fn can_configure(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::WorldClock | WidgetKind::Gallery | WidgetKind::Shortcuts)
}

/// Area kerja sebuah layar dalam satuan tampilan.
fn room(m: &Monitor) -> Area {
    let (left, top, right, bottom) = m.work;
    ((right - left) as f64 / m.dpi as f64, (bottom - top) as f64 / m.dpi as f64)
}
fn main_screen(all: &[Monitor]) -> Option<&Monitor> {
    all.iter().find(|m| m.primary).or(all.first())
}
/// Layar tempat widget ini; yang layarnya dilepas tampil sementara di layar utama.
fn screen<'a>(all: &'a [Monitor], w: &Widget) -> Option<&'a Monitor> {
    all.iter().find(|m| m.device == w.monitor).or(main_screen(all))
}
fn main_room() -> Area {
    main_screen(&window::monitors()).map_or((1280.0, 720.0), room)
}

#[derive(Clone, Copy)]
struct Drag {
    /// Letak mouse dan kartunya saat mulai ditarik, dalam piksel layar.
    from: (i32, i32),
    start: (i32, i32),
}

struct Card {
    w: Widget,
    layer: Layer,
    board: Board,
    monitor: Monitor,
    at: (i32, i32),
    grow: Anim,
    fade: Anim,
    leaving: bool,
    shown: bool,
    /// Ringkasan isi yang terakhir digambar.
    seen: u64,
    dirty: bool,
    drag: Option<Drag>,
}

impl Card {
    fn new(a: &App, w: Widget, monitors: &[Monitor], now: f64) -> Option<Card> {
        let layer = Layer::new(&f("Widget {0}", &[&t(name(w.kind))]), Level::Bottom, false).ok()?;
        let lively = a.ms(100.0) > 0.0;
        let mut c = Card {
            monitor: screen(monitors, &w)?.clone(),
            w,
            layer,
            board: Board::default(),
            at: (0, 0),
            grow: Anim::still(if lively { 0.92 } else { 1.0 }),
            fade: Anim::still(if lively { 0.0 } else { 1.0 }),
            leaving: false,
            shown: false,
            seen: 0,
            dirty: true,
            drag: None,
        };
        c.grow.go(now, 1.0, a.ms(340.0), Ease::Springy);
        c.fade.go(now, 1.0, a.ms(220.0), Ease::Smooth);
        c.place(monitors);
        Some(c)
    }
    fn k(&self) -> f32 {
        self.monitor.dpi
    }
    /// Kartunya tumbuh dari tengahnya.
    fn view(&self, now: f64) -> View {
        let (k, grow, (w, h)) = (self.k(), self.grow.at(now), extent(self.w.size));
        (k * grow, w * k * (1.0 - grow) / 2.0, h * k * (1.0 - grow) / 2.0)
    }
    fn moving(&self, now: f64) -> bool {
        self.grow.moving(now) || self.fade.moving(now)
    }
    fn place(&mut self, monitors: &[Monitor]) {
        let Some(m) = screen(monitors, &self.w) else { return };
        let (x, y) = grid::place((self.w.x, self.w.y), self.w.size, room(m), 0.0, false);
        let at = (m.work.0 + (x * m.dpi as f64).round() as i32, m.work.1 + (y * m.dpi as f64).round() as i32);
        if (at, m) != (self.at, &self.monitor) {
            (self.at, self.monitor, self.dirty) = (at, m.clone(), true);
        }
    }
    fn leave(&mut self, a: &App, now: f64) {
        self.leaving = true;
        self.grow.go(now, 0.92, a.ms(170.0), Ease::Both);
        self.fade.go(now, 0.0, a.ms(170.0), Ease::Both);
    }
    fn paint(&mut self, a: &mut App, editing: bool, now: f64) {
        let ((w, h), k, view) = (extent(self.w.size), self.k(), self.view(now));
        let Some(s) = self.layer.take((w * k).round() as i32, (h * k).round() as i32) else { return };
        draw(a, &mut self.board, view, &s, &self.w, editing, k);
        self.layer.present(s, self.at.0, self.at.1, self.fade.at(now));
        self.dirty = false;
    }
}

/// Tema isi kartunya dan warna latarnya.
fn look(a: &App, w: &Widget) -> (Theme, Color) {
    let alpha = (a.set.widget_opacity as f32 / 100.0 * 255.0).round().max(1.0) / 255.0;
    if w.kind == WidgetKind::Clock {
        // Hampir tembus pandang, tetapi masih bisa dipegang.
        return (a.th, rgba(0, 1));
    }
    if w.color.is_empty() || !takes_color(w.kind) {
        return (a.th, Color { a: alpha, ..if a.th.light { rgb(0xF7F7F9) } else { rgb(0x101013) } });
    }
    let (ink, soft) = (rgb(0x1C1C1E), rgba(0, 0x1C));
    let th = Theme { light: true, fg: ink, dim: rgba(0, 0xB4), faint: rgba(0, 0x8C), soft, hover: soft, track: rgba(0, 0x2C), accent: ink, accent_text: ink, on_accent: WHITE, ..a.th };
    (th, Color { a: alpha, ..hex(&w.color) })
}
/// Letak isinya dibulatkan ke piksel di layar berskala `grid`, juga selama kartunya masih tumbuh.
fn draw(a: &mut App, board: &mut Board, view: View, s: &Surface, w: &Widget, editing: bool, grid: f32) {
    let ((th, back), (wide, tall)) = (look(a, w), extent(w.size));
    if w.kind == WidgetKind::Clock {
        widget_art::prepare(a, w.size, s.w as f32 / wide, grid);
    }
    a.draw_board(board, view, s, th, |a, ui| {
        ui.g.grid.set(grid);
        let r = rect(0.0, 0.0, wide, tall);
        ui.g.fill(r, RADIUS, back);
        if editing {
            write(a, ui, rect(14.0, 12.0, wide - 26.0, tall - 24.0));
        } else {
            widget_art::paint(a, ui, w.kind, w.size, Some(w), r);
        }
    });
}
/// Catatan yang sedang disunting: kolom ketik biasa, tetapi tanpa latar.
fn write(a: &App, ui: &mut Ui, r: Rect) {
    let (empty, soft) = (Field::default(), ui.th.soft);
    let fld = a.fields.get(&NOTE).unwrap_or(&empty);
    ui.hit(rect(0.0, 0.0, r.x + r.w + 12.0, r.y + r.h + 12.0), crate::Act::Focus(NOTE));
    ui.th.soft = soft.fade(0.0);
    ui.field_at(Drawn { id: NOTE, area: r, lines: true, size: 14.5, pad: 3.5, rise: 1.5, tail: 0.0, face: Face::Display }, fld, &t("Klik untuk menulis"), true, a.caret_on());
    ui.th.soft = soft;
}

/// Ringkasan keadaan yang ditampilkan widget ini; kartunya hanya dilukis ulang saat ini berubah.
fn digest(a: &App, w: &Widget) -> u64 {
    let mut h = DefaultHasher::new();
    let (local, s) = (clock::local(), &a.stats);
    (local / 60).hash(&mut h);
    let agenda = a.part::<Calendar>().map(Calendar::stamp);
    match w.kind {
        WidgetKind::Overview => (s.battery, s.plugged, s.low()).hash(&mut h),
        WidgetKind::Battery => (s.battery, s.plugged, s.low(), a.part::<Today>().map(|t| t.power().len())).hash(&mut h),
        WidgetKind::Date | WidgetKind::Tasks | WidgetKind::Calendar => (agenda, format!("{:?}", a.tasks.items)).hash(&mut h),
        WidgetKind::Weather => a.weather.as_ref().map(|w| w.at).hash(&mut h),
        WidgetKind::Water => a.part::<Drink>().map(Drink::total).hash(&mut h),
        WidgetKind::Prayer => a.worship().map(|x| (x.next, x.before)).hash(&mut h),
        WidgetKind::Music => (a.track.as_ref().map(|t| (t.key(), t.playing, t.can_previous, t.can_next)), a.cover.as_ref().map(|c| c.0.id)).hash(&mut h),
        WidgetKind::Note => a.notes.find(w.note).map(|n| &n.text).hash(&mut h),
        WidgetKind::Timer => {
            let t = &a.timers;
            if t.timer.running() || t.pomodoro.clock.running() || t.stopwatch.running() {
                (clock::unix_ms() / 1000).hash(&mut h);
            }
            format!("{t:?}").hash(&mut h);
        }
        WidgetKind::System => (s.cpu, s.ram, s.ram_used.to_bits(), a.part::<Sensors>().map(|s| s.version)).hash(&mut h),
        WidgetKind::Gallery => widget_art::photo_now(&w.id).hash(&mut h),
        WidgetKind::Clock | WidgetKind::WorldClock | WidgetKind::Moon | WidgetKind::Shortcuts => {}
    }
    h.finish()
}

#[derive(Default)]
pub struct Desk {
    cards: Vec<Card>,
    started: bool,
    /// Win+D menaikkan desktop ke depan semua jendela; selama itu widget ikut dinaikkan supaya tetap terlihat.
    raised: bool,
    settle: Option<f64>,
    /// Widget catatan yang sedang disunting, dan kapan isinya disimpan.
    editing: Option<String>,
    save: Option<f64>,
    looked: f64,
    hidden: bool,
}

impl Desk {
    fn sync(&mut self, a: &mut App, now: f64) {
        let wanted = if a.set.widgets_on { a.set.widgets.clone() } else { vec![] };
        if wanted.is_empty() && self.cards.is_empty() {
            return;
        }
        let monitors = window::monitors();
        for c in self.cards.iter_mut().filter(|c| !c.leaving && !wanted.iter().any(|w| w.id == c.w.id)) {
            widget_art::forget_photos(&c.w.id);
            c.leave(a, now);
        }
        for w in wanted {
            match self.cards.iter_mut().find(|c| c.w.id == w.id && !c.leaving) {
                Some(c) => {
                    c.dirty = true;
                    c.w = w;
                    c.place(&monitors);
                }
                None => self.cards.extend(Card::new(a, w, &monitors, now)),
            }
        }
        self.show(a);
        self.level(a);
    }
    /// Di atas jendela lain, widget tidak boleh menutupi yang sedang layar penuh.
    fn show(&mut self, a: &App) {
        self.hidden = a.set.widgets_on_top && a.fullscreen();
        for c in &mut self.cards {
            if c.shown && self.hidden {
                c.layer.show(false);
                c.shown = false;
            }
        }
    }
    fn level(&self, a: &App) {
        for c in self.cards.iter().filter(|c| c.shown && !self.edits(c)) {
            c.layer.lift(a.set.widgets_on_top || self.raised);
        }
    }
    fn edits(&self, c: &Card) -> bool {
        self.editing.as_ref().is_some_and(|id| *id == c.w.id)
    }
    fn check(&mut self, a: &mut App) {
        let Some(first) = self.cards.iter().find(|c| !c.leaving) else { return };
        let raised = if self.raised { appwindows::on_desktop(window::foreground().0 as isize) && !a.fullscreen() } else { appwindows::behind_desktop(first.layer.id()) };
        if raised != self.raised {
            self.raised = raised;
            self.level(a);
        }
    }

    fn change(a: &mut App, id: &str, change: impl FnOnce(&mut Widget)) {
        a.change(|s| {
            if let Some(w) = s.widgets.iter_mut().find(|w| w.id == id) {
                change(w);
            }
        });
    }
    /// Salah bila jumlahnya sudah mencapai batas.
    fn add(a: &mut App, kind: WidgetKind, size: WidgetSize, adjust: impl FnOnce(&mut Widget)) -> bool {
        if a.set.widgets.len() >= grid::MOST {
            return false;
        }
        let area = main_room();
        a.change(|s| {
            let (x, y) = grid::find_free(s.widgets.iter().filter(|w| w.monitor.is_empty()), size, area, s.widget_margin as f64);
            let mut id = clock::unix_ms() as u32;
            while s.widgets.iter().any(|w| w.id == format!("{id:08x}")) {
                id = id.wrapping_add(1);
            }
            let mut w = Widget { id: format!("{id:08x}"), kind, size, x, y, monitor: String::new(), color: String::new(), note: 0, folder: String::new(), cities: vec![], items: vec![] };
            adjust(&mut w);
            s.widgets.push(w);
            s.widgets_on = true;
        });
        true
    }
    /// Menyalakan widget; yang pertama kali langsung mendapat beberapa contoh.
    fn enable(a: &mut App, on: bool) {
        a.change(|s| s.widgets_on = on);
        if on && a.set.widgets.is_empty() {
            for (kind, size) in [(WidgetKind::Overview, WidgetSize::Wide), (WidgetKind::Weather, WidgetSize::Small), (WidgetKind::Tasks, WidgetSize::Small)] {
                Self::add(a, kind, size, |_| {});
            }
        }
    }

    fn tap(&mut self, a: &mut App, i: usize, now: f64) {
        let c = &self.cards[i];
        let (w, k) = (c.w.clone(), c.k());
        let (wide, tall) = extent(w.size);
        match w.kind {
            WidgetKind::Note => self.edit(a, i),
            WidgetKind::Gallery => {
                if !widget_art::next_photo(&a.link(), &w, (wide.max(tall) * k * 1.35) as u32) {
                    self.configure(a, &w);
                }
            }
            kind => {
                if let Some(page) = page_of(kind) {
                    a.open_page(page, now);
                }
            }
        }
    }
    fn configure(&self, a: &mut App, w: &Widget) {
        let small = w.size == WidgetSize::Small;
        // Pemilihnya dibuka di tengah widget ini.
        let owner = self.cards.iter().find(|c| c.w.id == w.id).map_or_else(Default::default, |c| c.layer.hwnd);
        match w.kind {
            WidgetKind::Gallery => {
                if let Some(folder) = shell::pick_folder(a.hwnd(), &t("Folder foto")) {
                    Self::change(a, &w.id, |w| w.folder = folder);
                }
            }
            WidgetKind::WorldClock => {
                let id = w.id.clone();
                let add = move |a: &mut App, place: crate::settings::Place| {
                    // Kota baru menggantikan yang paling lama bila sudah penuh.
                    Self::change(a, &id, |w| {
                        w.cities.retain(|c| c.name != place.name);
                        w.cities.push(place);
                        last(&mut w.cities, if small { 1 } else { 4 });
                    });
                };
                a.owned_by(owner, |a| a.pick_place(add));
            }
            WidgetKind::Shortcuts => {
                let id = w.id.clone();
                let add = move |a: &mut App, item: crate::settings::Shortcut| {
                    Self::change(a, &id, |w| {
                        w.items.push(item);
                        last(&mut w.items, if small { 4 } else { 8 });
                    });
                };
                a.owned_by(owner, |a| a.pick_app(add));
            }
            _ => {}
        }
    }

    fn edit(&mut self, a: &mut App, i: usize) {
        let c = &mut self.cards[i];
        let text = a.notes.find(c.w.note).map_or(String::new(), |n| n.text.clone());
        a.set_field(NOTE, &text);
        c.board.set_focus(Some(NOTE));
        c.layer.accept_focus(true);
        c.dirty = true;
        (self.editing, self.save) = (Some(c.w.id.clone()), None);
    }
    fn end_edit(&mut self, a: &mut App) {
        self.keep(a);
        let Some(id) = self.editing.take() else { return };
        if let Some(c) = self.cards.iter_mut().find(|c| c.w.id == id) {
            c.board.set_focus(None);
            c.layer.accept_focus(false);
            c.dirty = true;
        }
        self.level(a);
    }
    /// Menyimpan catatan yang sedang disunting. Yang baru ditulis mendapat nomornya di sini.
    fn keep(&mut self, a: &mut App) {
        self.save = None;
        let Some(c) = self.editing.as_ref().and_then(|id| self.cards.iter_mut().find(|c| c.w.id == *id)) else { return };
        let text = a.field(NOTE).to_owned();
        let note = a.keep_note(c.w.note, &text);
        if note != c.w.note {
            c.w.note = note;
            let id = c.w.id.clone();
            Self::change(a, &id, |w| w.note = note);
        }
    }

    /// Menyimpan tempat baru setelah digeser.
    fn put_down(&mut self, a: &mut App, i: usize) {
        let monitors = window::monitors();
        let c = &mut self.cards[i];
        let ((w, h), k) = (extent(c.w.size), c.k());
        let center = (c.at.0 as f32 + w * k / 2.0, c.at.1 as f32 + h * k / 2.0);
        let away = |at: f32, from: i32, to: i32| (from as f32 - at).max(at - to as f32).max(0.0);
        let far = |m: &Monitor| away(center.0, m.work.0, m.work.2) + away(center.1, m.work.1, m.work.3);
        let Some(m) = monitors.iter().min_by(|a, b| far(a).total_cmp(&far(b))) else { return };
        let at = ((c.at.0 - m.work.0) as f64 / m.dpi as f64, (c.at.1 - m.work.1) as f64 / m.dpi as f64);
        let (x, y) = grid::place(at, c.w.size, room(m), a.set.widget_margin as f64, a.set.widgets_snap);
        (c.w.x, c.w.y, c.w.monitor) = (x, y, if m.primary { String::new() } else { m.device.clone() });
        c.place(&monitors);
        c.dirty = true;
        let new = c.w.clone();
        Self::change(a, &new.id.clone(), |w| *w = new);
    }

    /// Panel kecil saat widget diklik kanan: ukuran, warna, isi, dan hapus.
    fn menu(&self, a: &mut App, i: usize) {
        let w = self.cards[i].w.clone();
        a.open_flyout(Beside::mouse("widget", a.th), 252.0, move |a, s| {
            s.title(t(name(w.kind)));
            let all = sizes(w.kind);
            if all.len() > 1 {
                // Tinggi satu pilihan: sebaris huruf 13 dengan jarak 5 di atas dan di bawahnya.
                const CHIP: f32 = 27.29;
                let (now, id) = (w.size, w.id.clone());
                let style = move |size: WidgetSize| if now == size { Txt::new(13.0, WHITE).bold() } else { Txt::new(13.0, WHITE) };
                let wide: Vec<f32> = all.iter().map(|x| a.gfx().measure(&t(size_name(*x)), style(*x), 1000.0).0 + 20.0).collect();
                let lines = lay(&wide, 0.0, 226.0);
                let tall = lines.last().map_or(0.0, |l| l.1 + 1.0) * CHIP + 6.0;
                s.free(tall, move |_, c, r| {
                    for ((size, w), (x, line)) in all.iter().zip(&wide).zip(&lines) {
                        let b = rect(r.x + 4.0 + x, r.y + line * CHIP, *w, CHIP);
                        let (id, size, th) = (id.clone(), *size, c.ui.th);
                        if now == size {
                            c.ui.g.fill(b, 10.0, th.soft);
                        }
                        let share = c.spot(b, 10.0, Spot::run(move |a| Self::change(a, &id, |w| w.size = size)));
                        let color = if now == size { th.fg } else { th.dim }.fade(share);
                        c.ui.text(&t(size_name(size)), b.inset(-2.0, 0.0), Txt { color, ..style(size) }.center());
                    }
                });
            }
            if takes_color(w.kind) {
                let (now, id) = (w.color.clone(), w.id.clone());
                s.free(38.0, move |_, c, r| {
                    for (i, color) in grid::COLORS.into_iter().enumerate() {
                        let b = rect(r.x + 4.0 + i as f32 * 28.0, r.y + 2.0, 28.0, 28.0);
                        let id = id.clone();
                        let share = c.spot(b, 10.0, Spot::run(move |a| Self::change(a, &id, |w| w.color = color.into())));
                        c.ui.g.dot(b.cx(), b.cy(), if color == now { 9.0 } else { 10.0 }, if color.is_empty() { c.ui.th.soft } else { hex(color) }.fade(share));
                        if color == now {
                            c.ui.g.circle(b.cx(), b.cy(), 9.0, c.ui.th.fg.fade(share), 2.0);
                        }
                    }
                });
            }
            let id = w.id.clone();
            if can_configure(w.kind) {
                let id = id.clone();
                s.item("\u{E70F}", t("Pilih isinya"), move |a| {
                    let id = id.clone();
                    a.soon(move |a| {
                        if let Some(w) = a.set.widgets.iter().find(|w| w.id == id).cloned() {
                            a.with::<Desk>(|d, a| d.configure(a, &w));
                        }
                    });
                });
            }
            s.item("\u{E713}", t("Pengaturan widget"), |a| a.open_options(Some("Widget")));
            s.item("\u{E74D}", t("Hapus widget"), move |a| a.change(|s| s.widgets.retain(|w| w.id != id)));
        });
    }
}

/// Menjajarkan benda selebar ini dengan jarak `gap`; yang tidak muat pindah baris. Hasilnya letak kiri dan nomor barisnya.
fn lay(wide: &[f32], gap: f32, room: f32) -> Vec<(f32, f32)> {
    let (mut x, mut line) = (0.0, 0.0);
    wide.iter()
        .map(|w| {
            if x > 0.0 && x + w > room {
                (x, line) = (0.0, line + 1.0);
            }
            let at = (x, line);
            x += w + gap;
            at
        })
        .collect()
}
fn last<T>(all: &mut Vec<T>, most: usize) {
    all.drain(..all.len().saturating_sub(most));
}

impl App {
    /// Catatan ini sedang ditempel di desktop.
    pub fn note_on_desk(&self, id: u64) -> bool {
        self.set.widgets_on && self.set.widgets.iter().any(|w| w.kind == WidgetKind::Note && w.note == id)
    }
}

impl Part for Desk {
    fn name(&self) -> &'static str {
        "widget"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        match what {
            "nyala" => Self::enable(a, n != 0),
            "ganti" => Self::enable(a, !a.set.widgets_on),
            "tambah" => {
                let (Some(kind), Some(size)) = (WidgetKind::ALL.get(n as usize / 8).copied(), WidgetSize::ALL.get(n as usize % 8).copied()) else { return };
                let name = t(name(kind));
                let text = if Self::add(a, kind, size, |_| {}) { f("{0} ditambahkan di desktop.", &[&name]) } else { f("Sudah {0} widget. Hapus salah satu dulu.", &[&grid::MOST]) };
                a.say(text, None);
            }
            "hapus" => a.change(|s| {
                if (n as usize) < s.widgets.len() {
                    s.widgets.remove(n as usize);
                }
            }),
            "susun" => {
                let area = main_room();
                a.change(|s| s.widgets = grid::arrange(&s.widgets, area, s.widget_margin as f64));
            }
            // Dari halaman Catatan: menempelkan catatannya di desktop, atau melepasnya lagi.
            "catatan" => {
                let id = n as u64;
                if a.note_on_desk(id) {
                    a.change(|s| s.widgets.retain(|w| w.kind != WidgetKind::Note || w.note != id));
                } else {
                    Self::add(a, WidgetKind::Note, WidgetSize::Small, |w| w.note = id);
                }
            }
            _ => return,
        }
        self.sync(a, now);
    }
    fn settings_changed(&mut self, a: &mut App, _before: &Settings, now: f64) {
        self.sync(a, now);
    }
    fn heard(&mut self, _a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if news.is::<icons::Ready>() {
            for c in self.cards.iter_mut().filter(|c| matches!(c.w.kind, WidgetKind::Shortcuts | WidgetKind::Gallery)) {
                c.dirty = true;
            }
        }
    }
    fn display(&mut self, a: &mut App, _now: f64) {
        let monitors = window::monitors();
        for c in &mut self.cards {
            c.place(&monitors);
            c.dirty = true;
        }
        self.level(a);
    }
    fn foreground(&mut self, a: &mut App, _hwnd: isize, now: f64) {
        if !self.cards.is_empty() {
            self.check(a);
            self.settle = Some(now + SETTLE);
        }
    }

    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(i) = self.cards.iter().position(|c| c.layer.id() == id) else { return false };
        let (view, editing) = (self.cards[i].view(now), self.edits(&self.cards[i]));
        let c = &mut self.cards[i];
        match pane {
            _ if c.leaving => {}
            Pane::Move(..) if c.drag.is_some() => {
                let (Some(d), p) = (c.drag, window::cursor()) else { return true };
                c.at = (d.start.0 + p.0 - d.from.0, d.start.1 + p.1 - d.from.1);
                c.layer.move_to(c.at.0, c.at.1);
            }
            Pane::Up(..) if c.drag.is_some() => {
                let Some(d) = c.drag.take() else { return true };
                if (c.at.0 - d.start.0).abs() + (c.at.1 - d.start.1).abs() < 5 {
                    c.at = d.start;
                    c.layer.move_to(c.at.0, c.at.1);
                    self.tap(a, i, now);
                } else {
                    self.put_down(a, i);
                }
            }
            Pane::Down(x, y) | Pane::Double(x, y) if !editing && !c.board.hits_at(view, x, y) => {
                // Klik pertama di luar panel yang terbuka hanya menutupnya.
                if a.flyout_open() {
                    a.close_flyout(true);
                } else if a.set.widgets_locked {
                    self.tap(a, i, now);
                } else {
                    c.drag = Some(Drag { from: window::cursor(), start: c.at });
                }
            }
            Pane::Right(..) => self.menu(a, i),
            Pane::Blur if editing => self.end_edit(a),
            Pane::Key(k) if editing && k == VK_ESCAPE.0 => self.end_edit(a),
            _ => {
                let before = if editing { a.field(NOTE).to_owned() } else { String::new() };
                a.board_input(&mut c.board, view, &c.layer, pane);
                // Yang tidak punya tombol tidak berubah saat ditunjuk.
                c.dirty |= editing || c.board.has_hits();
                if editing && a.field(NOTE) != before {
                    self.save = Some(now + SAVE);
                }
            }
        }
        true
    }

    fn second(&mut self, a: &mut App, _now: f64) {
        if self.cards.is_empty() || a.fullscreen() {
            return;
        }
        let has = |k: WidgetKind| self.cards.iter().any(|c| c.w.kind == k);
        if has(WidgetKind::Weather) {
            a.ensure_weather(false);
        }
        if let (true, Some(s)) = (has(WidgetKind::System), a.part::<Sensors>()) {
            s.want();
            s.want_details();
        }
        if has(WidgetKind::Calendar) || has(WidgetKind::Date) {
            let today = clock::day_of(clock::local());
            // Kalender sebulan memperlihatkan paling banyak enam pekan.
            a.with::<Calendar>(|c, a| c.ensure(a, today - 38, today + 45));
        }
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if !std::mem::replace(&mut self.started, true) {
            self.sync(a, now);
        }
        if self.cards.is_empty() {
            return;
        }
        if self.settle.take_if(|t| now >= *t).is_some() {
            self.check(a);
        }
        if self.save.is_some_and(|t| now >= t) {
            self.keep(a);
        }
        if self.hidden != (a.set.widgets_on_top && a.fullscreen()) {
            self.show(a);
        }
        if self.hidden {
            return;
        }
        // Selama ada yang layar penuh, yang di belakangnya tidak perlu diperbarui.
        if now - self.looked >= 100.0 && !a.fullscreen() {
            self.looked = now;
            for c in self.cards.iter_mut().filter(|c| !c.leaving) {
                let seen = digest(a, &c.w);
                c.dirty |= c.seen != seen || widget_art::fading(&c.w.id);
                c.seen = seen;
            }
        }
        let editing = self.editing.clone();
        let mut appeared = false;
        for c in &mut self.cards {
            let edits = editing.as_ref().is_some_and(|id| *id == c.w.id);
            if c.dirty || c.moving(now) || edits {
                c.paint(a, edits, now);
            }
            if !std::mem::replace(&mut c.shown, true) {
                c.layer.show(true);
                appeared = true;
            }
        }
        self.cards.retain(|c| !c.leaving || c.moving(now));
        if appeared {
            self.level(a);
        }
    }
    fn moving(&self, now: f64) -> bool {
        self.cards.iter().any(|c| c.moving(now) || c.leaving || widget_art::fading(&c.w.id))
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        let caret = self.editing.as_ref().map(|_| now + 120.0);
        [self.settle, self.save, caret].into_iter().flatten().reduce(f64::min)
    }
    fn quit(&mut self, a: &mut App) {
        self.end_edit(a);
        self.cards.clear();
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Widget"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Widget");
        r.item("Tampilkan widget di desktop", Editor::Turn { on: s.widgets_on, enabled: true, call: ("widget", "nyala", i64::from(!s.widgets_on)) });
        r.note("Geser untuk memindahkan, klik untuk membuka halamannya, klik kanan untuk ukuran dan warna.");
        r.range("Kepekatan latar", (0, 100, 5), s.widget_opacity, |v| format!("{v}%"), |s, v| s.widget_opacity = v);
        r.toggle("Selalu di atas jendela lain", s.widgets_on_top, |s, v| s.widgets_on_top = v);
        r.toggle("Kunci posisi", s.widgets_locked, |s, v| s.widgets_locked = v);
        r.toggle("Rapikan ke grid setelah digeser", s.widgets_snap, |s, v| s.widgets_snap = v);
        let monitors = window::monitors();
        let margin = move |s: &mut Settings, v: i32| {
            s.widgets = grid::shift(&s.widgets, s.widget_margin as f64, v as f64, |w| screen(&monitors, w).map_or((1280.0, 720.0), room));
            s.widget_margin = v;
        };
        r.item("Jarak dari tepi layar", Editor::Range { min: 0, max: 80, step: 4, value: s.widget_margin, show: |v| format!("{v} px"), set: Rc::new(margin), enabled: true, least: 0.0, stride: 4 });
        r.call("Kembalikan semua widget ke kanan atas", "Susun ulang", ("widget", "susun", 0));

        r.head("Galeri");
        r.note("Klik ukurannya untuk menambahkan widget itu ke desktop.");
        r.item("", Editor::Drawn { part: self.name(), what: "galeri", wide: 0.0, tall: gallery_height });
        r.head("Di desktop sekarang");
        if s.widgets.is_empty() {
            r.plain("Belum ada widget.");
        }
        for (i, w) in s.widgets.iter().enumerate() {
            let note = a.notes.find(w.note).filter(|n| w.kind == WidgetKind::Note && !n.title().is_empty()).map_or(String::new(), |n| format!(": {}", n.title()));
            r.item(format!("{}{note}  ·  {}", t(name(w.kind)), t(size_name(w.size))), Editor::Buttons(vec![(TRASH, Action::Part(("widget", "hapus", i as i64)))])).plain = true;
        }
    }
    fn drawn(&self, a: &App, p: &Paper, _what: &str, r: Rect) -> Vec<(Rect, Call)> {
        draw_gallery(a, p, r)
    }
}

// ---------------------------------------------------------------- galeri di Pengaturan

const STAGE: f32 = 152.0;

/// Jumlah kolomnya, dan lebar tiap benda di dalamnya.
fn columns(w: f32) -> (usize, f32) {
    let n = if w + 12.0 < 535.0 { 1 } else { 2 };
    (n, (w + 12.0) / n as f32 - 12.0)
}
/// Tombol ukuran sebuah widget, dihitung dari kiri atas barisnya; yang tidak muat pindah baris.
fn size_buttons(p: &Paper, kind: WidgetKind, w: f32) -> Vec<Rect> {
    let wide: Vec<f32> = sizes(kind).iter().map(|s| p.wide_as(size_name(*s), SMALL)).collect();
    lay(&wide, 4.0, w - 4.0).into_iter().zip(wide).map(|((x, line), wide)| rect(x + 4.0, line * TALL, wide, TALL)).collect()
}
fn title(p: &Paper, kind: WidgetKind, w: f32) -> f32 {
    p.size(&t(name(kind)), word(14.0, WHITE).bold().wrap(), w - 4.0).1
}
/// Tinggi tiap benda, termasuk sela di bawahnya; semuanya setinggi yang paling tinggi.
fn item_height(p: &Paper, w: f32) -> f32 {
    let foot = |k: &WidgetKind| title(p, *k, w) + 5.0 + size_buttons(p, *k, w).last().map_or(0.0, Rect::bottom);
    STAGE + 7.0 + WidgetKind::ALL.iter().map(foot).fold(0.0, f32::max) + 18.0
}
fn gallery_height(p: &Paper, w: f32) -> f32 {
    let (n, wide) = columns(w);
    4.0 + WidgetKind::ALL.len().div_ceil(n) as f32 * item_height(p, wide)
}
fn draw_gallery(a: &App, p: &Paper, r: Rect) -> Vec<(Rect, Call)> {
    let ((n, wide), mut spots) = (columns(r.w), vec![]);
    let tall = item_height(p, wide);
    for (i, kind) in WidgetKind::ALL.iter().copied().enumerate() {
        let b = rect(r.x + (i % n) as f32 * (wide + 12.0), r.y + 4.0 + (i / n) as f32 * tall, wide, tall - 18.0);
        let call = |s: WidgetSize| ("widget", "tambah", i as i64 * 8 + WidgetSize::ALL.iter().position(|x| *x == s).unwrap_or(0) as i64);
        let (stage, label) = (rect(b.x, b.y, b.w, STAGE), title(p, kind, wide));
        let places: Vec<(Rect, WidgetSize)> = size_buttons(p, kind, wide).iter().map(|x| x.moved(b.x, stage.bottom() + 7.0 + label + 5.0)).zip(sizes(kind).iter().copied()).collect();
        spots.extend(places.iter().map(|(at, s)| (*at, call(*s))));
        if !p.seen(b) {
            continue;
        }
        // Latar menyerupai wallpaper, karena widget selalu dilihat di atasnya.
        p.g.sweep(stage, 12.0, &[rgb(0x6B84A3), rgb(0x475A78)], 60.0);
        let size = sizes(kind)[0];
        let (w, h) = extent(size);
        let k = ((stage.w - 24.0) / w).min((STAGE - 24.0) / h).min(1.0);
        p.g.zoomed(k, stage.cx() - w * k / 2.0, stage.cy() - h * k / 2.0, || {
            let example = Widget { id: format!("galeri-{kind:?}"), kind, size, x: 0.0, y: 0.0, monitor: String::new(), color: String::new(), note: 0, folder: String::new(), cities: vec![], items: vec![] };
            let ((th, back), none, card) = (look(a, &example), HashMap::new(), rect(0.0, 0.0, w, h));
            p.g.fill(card, RADIUS, back);
            widget_art::paint(a, &mut Ui::new(p.g, th, None, None, &none), kind, size, Some(&example), card);
        });
        p.write(&t(name(kind)), b.x + 4.0, stage.bottom() + 7.0, wide - 4.0, word(14.0, p.look.ink).bold().wrap());
        for (at, s) in places {
            p.small_button(at, size_name(s), call(s));
        }
    }
    spots
}

/// Satu kartu pada skala 1, untuk foto pembanding. Lembar contoh versi C# tidak membulatkan letak isinya, jadi di sini pun tidak.
#[cfg(test)]
pub fn photo_on(a: &mut App, w: &Widget) -> Surface {
    let (wide, tall) = extent(w.size);
    let s = Surface::new(wide as i32, tall as i32).unwrap();
    draw(a, &mut Board::default(), (1.0, 0.0, 0.0), &s, w, false, 0.0);
    s
}
/// Beberapa kartu di atas latar karangan, untuk pemeriksaan tampilan.
#[cfg(test)]
pub fn photo(a: &mut App) -> Option<Surface> {
    let cards = [
        (WidgetKind::Note, WidgetSize::Wide, "#FFD666", true),
        (WidgetKind::Tasks, WidgetSize::Small, "#8FC4FF", false),
        (WidgetKind::Date, WidgetSize::Small, "#FF9BAE", false),
        (WidgetKind::Overview, WidgetSize::Wide, "", false),
        (WidgetKind::Music, WidgetSize::Small, "", false),
        (WidgetKind::Note, WidgetSize::Small, "#8FE0B0", false),
        (WidgetKind::Clock, WidgetSize::Wide, "", false),
    ];
    let note = a.notes.items.first().map_or(0, |n| n.id);
    let (out, mut pixels, mut at) = (Surface::new(1080, 560).ok()?, vec![], (16, 16));
    for (kind, size, color, editing) in cards {
        let (w, h) = extent(size);
        if at.0 + w as i32 > 1064 {
            at = (16, at.1 + 176);
        }
        let s = Surface::new(w as i32, h as i32).ok()?;
        let widget = Widget { id: format!("{kind:?}"), kind, size, x: 0.0, y: 0.0, monitor: String::new(), color: color.into(), note, folder: String::new(), cities: vec![], items: vec![] };
        a.set_field(NOTE, "Belanja\nSusu, telur, kopi");
        draw(a, &mut Board::default(), (1.0, 0.0, 0.0), &s, &widget, editing, 1.0);
        pixels.push((at, s));
        at.0 += w as i32 + 8;
    }
    let g = a.gfx();
    g.begin(&out).ok()?;
    g.place(1.0, 0.0, 0.0);
    g.sweep(rect(0.0, 0.0, 1080.0, 560.0), 0.0, &[rgb(0x1273A8), rgb(0x8A78D6), rgb(0xF58A5B)], 30.0);
    for ((x, y), s) in &pixels {
        let p = crate::gfx::Picture { w: s.w as u32, h: s.h as u32, pixels: s.pixels().to_vec(), id: (*x as u64) << 20 | *y as u64 };
        g.picture(&p, rect(*x as f32, *y as f32, s.w as f32, s.h as f32), 0.0);
    }
    g.end().ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{super::trial, *};

    fn kinds(a: &App) -> Vec<WidgetKind> {
        a.set.widgets.iter().map(|w| w.kind).collect()
    }

    #[test]
    fn menyalakan_pertama_kali_memberi_contoh() {
        trial("widget-nyala", |a| {
            a.order(("widget", "nyala", 1));
            assert!(a.set.widgets_on && kinds(a) == [WidgetKind::Overview, WidgetKind::Weather, WidgetKind::Tasks]);
            assert_eq!(a.part::<Desk>().unwrap().cards.len(), 3);
            a.order(("widget", "hapus", 1));
            assert_eq!(kinds(a), [WidgetKind::Overview, WidgetKind::Tasks]);
            a.order(("widget", "nyala", 0));
            assert!(!a.set.widgets_on && a.set.widgets.len() == 2, "widgetnya tersimpan walau dimatikan");
            a.with::<Desk>(|d, a| {
                assert!(d.cards.iter().all(|c| c.leaving));
                d.step(a, 1e12);
                assert!(d.cards.is_empty());
            });
            for _ in 0..30 {
                a.order(("widget", "tambah", 0));
            }
            assert_eq!(a.set.widgets.len(), grid::MOST);
            let ids: std::collections::HashSet<_> = a.set.widgets.iter().map(|w| w.id.clone()).collect();
            assert_eq!(ids.len(), grid::MOST);
        });
    }

    #[test]
    fn klik_membuka_halaman_dan_geseran_menyimpan_tempat() {
        trial("widget-geser", |a| {
            a.order(("widget", "tambah", WidgetKind::ALL.iter().position(|k| *k == WidgetKind::Date).unwrap() as i64 * 8));
            a.with::<Desk>(|d, a| {
                let (id, start) = (d.cards[0].layer.id(), d.cards[0].at);
                assert!(d.layer(a, id, Pane::Down(20, 20), 0.0) && d.cards[0].drag.is_some());
                d.layer(a, id, Pane::Up(20, 20), 0.0);
                assert!(a.is_open(crate::Page::Calendar) && d.cards[0].at == start, "tanpa bergeser berarti klik");

                // Ditarik sejauh satu setengah petak: merapat ke grid terdekat.
                let (x, k) = (d.cards[0].w.x, d.cards[0].k());
                d.cards[0].drag = Some(Drag { from: (0, 0), start });
                d.cards[0].at = (start.0 - (60.0 * k) as i32, start.1);
                d.layer(a, id, Pane::Up(20, 20), 0.0);
                let now = a.set.widgets[0].x;
                assert!(now < x && now >= x - 60.0 - grid::CELL && d.cards[0].w.x == now);
                a.set.widgets_locked = true;
                d.layer(a, id, Pane::Down(20, 20), 0.0);
                assert!(d.cards[0].drag.is_none(), "yang dikunci tidak bisa digeser");
            });
        });
    }

    #[test]
    fn catatan_ditulis_langsung_di_desktop() {
        trial("widget-catatan", |a| {
            a.order(("widget", "tambah", WidgetKind::ALL.iter().position(|k| *k == WidgetKind::Note).unwrap() as i64 * 8));
            a.with::<Desk>(|d, a| {
                d.tap(a, 0, 0.0);
                let id = d.cards[0].layer.id();
                d.end_edit(a);
                assert!(a.notes.items.is_empty() && a.set.widgets[0].note == 0, "yang kosong tidak disimpan");
                d.tap(a, 0, 0.0);
                for c in "Ide\r".encode_utf16() {
                    d.layer(a, id, Pane::Char(c), 1000.0);
                }
                assert_eq!(d.save, Some(1000.0 + SAVE));
                d.step(a, 1000.0 + SAVE);
                let note = a.set.widgets[0].note;
                assert!(note > 0 && a.notes.find(note).unwrap().text.starts_with("Ide") && d.editing.is_some());
                d.layer(a, id, Pane::Blur, 2000.0);
                assert!(d.editing.is_none());
            });
            let note = a.set.widgets[0].note;
            assert!(a.note_on_desk(note));
            a.order(("widget", "catatan", note as i64));
            assert!(!a.note_on_desk(note) && a.notes.find(note).is_some(), "catatannya sendiri tetap ada");
        });
    }

    #[test]
    fn baris_pilihan_ukuran() {
        assert_eq!(lay(&[50.0, 60.0, 70.0], 2.0, 236.0), [(0.0, 0.0), (52.0, 0.0), (114.0, 0.0)]);
        assert_eq!(lay(&[150.0, 90.0, 20.0], 2.0, 236.0), [(0.0, 0.0), (0.0, 1.0), (92.0, 1.0)]);
        let mut all = vec![1, 2, 3, 4, 5];
        last(&mut all, 4);
        assert_eq!(all, [2, 3, 4, 5]);
    }
}
