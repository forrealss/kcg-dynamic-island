//! Panel kecil di sebelah Dock, bar atas, atau ikon sistem: menu klik kanan, isi grup, volume, dan lainnya.
//!
//! Dibuka lewat `App::open_flyout`, dan menutup sendiri saat pengguna mengeklik di luarnya atau menekan Esc.
//! Isinya disusun ulang oleh `Fill` setiap kali digambar, jadi selalu memakai keadaan terbaru.
//! Jendela seperti Dock dan bar tidak mengambil fokus; panel ini mengambilnya sebentar, lalu mengembalikannya.
use super::Part;
use crate::{
    Field,
    FieldId,
    app::App,
    field::Go,
    geom::{Rect, rect},
    gfx::{Align, Gfx, Surface, Txt},
    lang::{f, inline, t},
    motion::{Anim, Ease},
    theme::{Color, DEEP_RED, Theme, WHITE},
    ui::{BAR, Ui},
    win::{
        appwindows,
        layer::{Layer, Level},
        shell,
        window::{self, Handle, Monitor, Pane},
    },
};
use std::{collections::HashMap, rc::Rc};
use crate::win::keys::*;

/// Yang terjadi saat sebuah bagian diklik.
pub type Run = Rc<dyn Fn(&mut App)>;
/// Yang terjadi saat sebuah penggeser digerakkan; nilainya 0 sampai 1.
pub type Slide = Rc<dyn Fn(&mut App, f32)>;
/// Menyusun isi panelnya.
pub type Fill = Rc<dyn Fn(&App, &mut Sheet)>;

/// Pemilik menu klik kanan di kolom teks.
pub const EDIT: &str = "kolom";

/// Tempat panelnya dibuka.
#[derive(Clone)]
pub struct Beside {
    /// Fitur pemiliknya; menerima perintah "panel-tutup" setelah panelnya ditutup.
    pub part: &'static str,
    pub monitor: Monitor,
    /// Daerah di layar yang ditempelinya, dalam piksel: kiri, atas, lebar, tinggi.
    pub area: (i32, i32, i32, i32),
    /// Muncul ke atas, misalnya dari Dock.
    pub above: bool,
    /// Pojoknya tepat di titik `area`, untuk menu klik kanan.
    pub corner: bool,
    pub theme: Theme,
}
impl Beside {
    /// Tepat di letak mouse.
    pub fn mouse(part: &'static str, theme: Theme) -> Beside {
        let (x, y) = window::cursor();
        Beside { part, monitor: window::monitor_at((x, y)), area: (x, y, 0, 0), above: false, corner: true, theme }
    }
}

/// Bagian panel yang bisa ditekan.
#[derive(Clone, Default)]
pub struct Spot {
    area: Rect,
    click: Option<Run>,
    /// Panelnya tetap terbuka setelah diklik.
    keep: bool,
    /// Butuh klik kedua dalam tiga detik.
    twice: bool,
    right: Option<Run>,
    /// Dijalankan saat bagian ini ditekan lalu ditarik.
    pull: Option<Run>,
    slide: Option<Slide>,
    field: bool,
    /// Petunjuknya saat ditunjuk.
    name: String,
}

impl Spot {
    /// Menutup panelnya lalu menjalankan `run`.
    pub fn run(run: impl Fn(&mut App) + 'static) -> Spot {
        Spot { click: Some(Rc::new(run)), ..Default::default() }
    }
    /// Menjalankan `run` dengan panel tetap terbuka.
    pub fn keep(run: impl Fn(&mut App) + 'static) -> Spot {
        Spot { keep: true, ..Spot::run(run) }
    }
    pub fn named(self, name: impl Into<String>) -> Spot {
        Spot { name: name.into(), ..self }
    }
    pub fn right(self, run: impl Fn(&mut App) + 'static) -> Spot {
        Spot { right: Some(Rc::new(run)), ..self }
    }
    pub fn pull(self, run: impl Fn(&mut App) + 'static) -> Spot {
        Spot { pull: Some(Rc::new(run)), ..self }
    }
}

/// Papan gambar isi panel. `spot` mencatat yang bisa ditekan dan menggambar sorotannya.
pub struct Canvas<'u, 'g> {
    pub ui: &'u mut Ui<'g>,
    spots: Vec<Spot>,
    /// Nomor bagian yang ditunjuk, ditekan, dan yang menunggu klik kedua.
    over: Option<usize>,
    down: Option<usize>,
    armed: Option<usize>,
    /// Yang di luar daerah ini tergulir keluar.
    clip: Option<Rect>,
}

impl Canvas<'_, '_> {
    /// Mengembalikan kepekatan isinya: sedikit memudar selagi ditekan.
    pub fn spot(&mut self, r: Rect, radius: f32, s: Spot) -> f32 {
        let me = self.spots.len();
        let area = self.clip.map_or(r, |c| c.cross(&r));
        if self.over == Some(me) && !s.name.is_empty() {
            self.ui.tip = Some((area, s.name.clone(), TIP_WAIT));
        }
        self.spots.push(Spot { area, ..s });
        let share = if self.down == Some(me) { 0.7 } else { 1.0 };
        if self.over == Some(me) {
            self.ui.g.fill(r, radius, self.ui.th.hover.fade(share));
        }
        share
    }
}

/// Satu baris yang bisa diklik.
pub struct Item {
    icon: String,
    label: String,
    hint: String,
    on: bool,
    off: bool,
    spot: Spot,
    /// Tombol silang kecil di ujung kanan; ikon barisnya ikut lebih kecil.
    close: Option<Spot>,
}
impl Item {
    /// Keterangan redup di ujung kanan, misalnya pintasan keyboard.
    pub fn hint(&mut self, text: impl Into<String>) -> &mut Item {
        self.hint = text.into();
        self
    }
    /// Sedang dipakai; barisnya diberi latar.
    pub fn on(&mut self, on: bool) -> &mut Item {
        self.on = on;
        self
    }
    pub fn enabled(&mut self, on: bool) -> &mut Item {
        self.off = !on;
        self
    }
    /// Baru berjalan setelah klik kedua, untuk yang menutup pekerjaan pengguna.
    pub fn twice(&mut self, on: bool) -> &mut Item {
        self.spot.twice = on;
        self
    }
    /// Tombol silang di ujung kanan, misalnya untuk menutup satu jendela.
    pub fn close(&mut self, run: impl Fn(&mut App) + 'static) -> &mut Item {
        self.close = Some(Spot::keep(run).named(t("Tutup jendela ini")));
        self
    }
}

type Paint = Rc<dyn Fn(&App, &mut Canvas, Rect)>;

enum Row {
    Title(String),
    Note(String),
    Line,
    Item(Item),
    Slider(f32, Slide),
    /// Bagian yang terisi dan warnanya.
    Meter(f32, Color),
    /// Isi awal, batas panjangnya, dan yang dijalankan Enter.
    Field(String, usize, Run),
    Button(String, Run),
    Free(f32, Paint),
    /// Baris di dalam daerah bergulir setinggi paling banyak sekian.
    List(f32, Vec<Row>),
}

/// Penyusun isi panel, seperti `Rows` di Pengaturan.
#[derive(Default)]
pub struct Sheet(Vec<Row>);

impl Sheet {
    pub fn title(&mut self, text: impl Into<String>) {
        self.0.push(Row::Title(text.into()));
    }
    pub fn note(&mut self, text: impl Into<String>) {
        self.0.push(Row::Note(text.into()));
    }
    pub fn line(&mut self) {
        self.0.push(Row::Line);
    }
    fn row(&mut self, icon: impl Into<String>, label: impl Into<String>, spot: Spot) -> &mut Item {
        self.0.push(Row::Item(Item { icon: icon.into(), label: label.into(), hint: String::new(), on: false, off: false, spot, close: None }));
        match self.0.last_mut() {
            Some(Row::Item(i)) => i,
            _ => unreachable!(),
        }
    }
    /// Panelnya ditutup, lalu `run` dijalankan.
    pub fn item(&mut self, icon: impl Into<String>, label: impl Into<String>, run: impl Fn(&mut App) + 'static) -> &mut Item {
        self.row(icon, label, Spot::run(run))
    }
    /// Seperti `item`, tetapi panelnya tetap terbuka.
    pub fn keep(&mut self, icon: impl Into<String>, label: impl Into<String>, run: impl Fn(&mut App) + 'static) -> &mut Item {
        self.row(icon, label, Spot::keep(run))
    }
    /// Membuka isi lain di panel yang sama.
    pub fn sub(&mut self, icon: impl Into<String>, label: impl Into<String>, fill: impl Fn(&App, &mut Sheet) + 'static) -> &mut Item {
        let fill: Fill = Rc::new(fill);
        self.keep(icon, label, move |a| a.refill_flyout(fill.clone()))
    }
    /// Penggeser; nilainya 0 sampai 1.
    pub fn slider(&mut self, value: f32, set: impl Fn(&mut App, f32) + 'static) {
        self.0.push(Row::Slider(value, Rc::new(set)));
    }
    pub fn meter(&mut self, share: f32, c: Color) {
        self.0.push(Row::Meter(share, c));
    }
    /// Kolom ketik; isinya dibaca dengan `App::flyout_text`. Enter menutup panelnya dan menjalankan `done`.
    pub fn field(&mut self, first: impl Into<String>, most: usize, done: impl Fn(&mut App) + 'static) {
        self.0.push(Row::Field(first.into(), most, Rc::new(done)));
    }
    pub fn button(&mut self, label: impl Into<String>, run: impl Fn(&mut App) + 'static) {
        self.0.push(Row::Button(label.into(), Rc::new(run)));
    }
    /// Bagian setinggi ini yang digambar sendiri.
    pub fn free(&mut self, height: f32, paint: impl Fn(&App, &mut Canvas, Rect) + 'static) {
        self.0.push(Row::Free(height, Rc::new(paint)));
    }
    /// Daftar yang bergulir bila lebih tinggi dari `most`; paling banyak satu di tiap panel.
    pub fn list(&mut self, most: f32, fill: impl FnOnce(&mut Sheet)) {
        let mut inside = Sheet::default();
        fill(&mut inside);
        self.0.push(Row::List(most, inside.0));
    }
    /// Kunci, tidur, keluar akun, mulai ulang, dan matikan.
    pub fn power(&mut self) {
        self.title(crate::lang::t("Daya"));
        for i in super::menu::power_items() {
            let call = i.call;
            self.item(i.icon, i.label, move |a| {
                if let Some(c) = call {
                    a.order(c);
                }
            })
            .twice(i.confirm);
        }
    }
}

/// Jarak kartu dari tepi jendelanya, dan jarak isi dari tepi kartu beserta garisnya.
const EDGE: f32 = 6.0;
const PAD: f32 = 9.0;
const TYPED: FieldId = FieldId::Part("panel.isi");
/// Klik ganda bukan persetujuan: klik keduanya diabaikan.
const SETTLE: f64 = 500.0;

fn title_style(th: &Theme) -> Txt {
    Txt::new(15.0, th.fg).bold().top()
}
fn note_style(th: &Theme) -> Txt {
    Txt::new(12.5, th.dim).wrap().top()
}
fn button_style(th: &Theme) -> Txt {
    Txt::new(13.0, th.on_accent).bold().center()
}
/// Tinggi kolom ketik: sebaris huruf 14, jarak 11, dan bingkainya.
const FIELD: f32 = 43.62;
fn tall(g: &Gfx, row: &Row, w: f32, th: &Theme) -> f32 {
    match row {
        Row::Title(_) => title_style(th).tall() + 12.0,
        Row::Item(_) | Row::Slider(..) => 32.0,
        Row::Note(text) => g.measure(text, note_style(th), w - 16.0).1 + 10.0,
        Row::Line => 11.0,
        Row::Meter(..) => 18.0,
        Row::Field(..) => FIELD + 8.0,
        Row::Button(..) => button_style(th).tall() + 20.0,
        Row::Free(h, _) => *h,
        Row::List(most, rows) => rows.iter().map(|r| tall(g, r, w, th)).sum::<f32>().min(*most),
    }
}

/// Yang sedang diketik: isinya, batas hurufnya, dan kapan terakhir berubah.
type Typed = (Field, usize, f64);

pub struct Flyout {
    layer: Layer,
    place: Beside,
    /// Lebar kartunya, tanpa skala.
    wide: f32,
    fill: Fill,
    /// Letak jendelanya di layar beserta ukurannya, dalam piksel.
    at: (i32, i32, i32, i32),
    spots: Vec<Spot>,
    mouse: Option<(f32, f32)>,
    over: Option<usize>,
    down: Option<(usize, (f32, f32))>,
    chosen: Option<usize>,
    armed: Option<(usize, f64)>,
    clicked: f64,
    typed: Option<Typed>,
    scroll: f32,
    most: f32,
    stale: bool,
    drawn: f64,
    opened: f64,
    closed: Option<f64>,
    before: isize,
    asked: Asked,
}

impl Flyout {
    fn k(&self) -> f32 {
        self.place.monitor.dpi
    }
    /// Kepekatan dan geserannya saat ini.
    fn look(&self, a: &App, now: f64) -> (f32, f32) {
        if let Some(c) = self.closed {
            return (1.0 - ((now - c) / a.ms(150.0)).clamp(0.0, 1.0) as f32, 0.0);
        }
        let mut slide = Anim::still(if self.place.corner { 0.0 } else if self.place.above { 9.0 } else { -9.0 });
        slide.go(self.opened, 0.0, a.ms(210.0), Ease::Springy);
        (((now - self.opened) / a.ms(150.0)).clamp(0.0, 1.0) as f32, slide.at(now))
    }

    /// Menggambar baris-baris ini dan mengembalikan tingginya.
    fn rows(c: &mut Canvas, a: &App, rows: &[Row], r: Rect, typed: &mut Option<Typed>) -> f32 {
        let mut y = r.y;
        for row in rows {
            let (g, th) = (c.ui.g, c.ui.th);
            let b = rect(r.x, y, r.w, tall(g, row, r.w, &th));
            y += b.h;
            match row {
                Row::Title(text) => g.text(text, rect(b.x + 8.0, b.y + 4.0, b.w - 16.0, 20.0), title_style(&th)),
                Row::Note(text) => g.text(text, rect(b.x + 8.0, b.y + 2.0, b.w - 16.0, b.h - 10.0), note_style(&th)),
                Row::Line => g.fill(rect(b.x + 8.0, b.y + 5.0, b.w - 16.0, 1.0), 0.0, th.track),
                Row::Item(i) => Flyout::item(c, i, b),
                Row::Slider(value, set) => {
                    let area = rect(b.x + 8.0, b.y + 2.0, b.w - 16.0, 22.0);
                    c.spots.push(Spot { area, slide: Some(set.clone()), ..Default::default() });
                    // Garisnya selebar kolomnya; kenopnya berhenti di kedua ujungnya.
                    let at = (area.w - 12.0) * value.clamp(0.0, 1.0);
                    g.fill(rect(area.x, area.cy() - 2.0, area.w, 4.0), 2.0, th.track);
                    g.fill(rect(area.x, area.cy() - 2.0, at, 4.0), 2.0, th.accent);
                    g.dot(area.x + at + 6.0, area.cy(), 6.0, th.fg);
                }
                Row::Meter(share, color) => {
                    let m = rect(b.x + 8.0, b.y + 1.0, b.w - 16.0, 7.0);
                    g.fill(m, 4.0, th.track);
                    g.fill(rect(m.x, m.y, m.w * share.clamp(0.0, 1.0), 7.0), 4.0, *color);
                }
                Row::Field(first, most, done) => {
                    let (field, _, at) = typed.get_or_insert_with(|| {
                        let mut f = Field::default();
                        f.set(first);
                        f.all();
                        (f, *most, a.now())
                    });
                    let area = rect(b.x + 6.0, b.y, b.w - 12.0, FIELD);
                    c.spots.push(Spot { area, field: true, click: Some(done.clone()), ..Default::default() });
                    c.ui.field(area, TYPED, field, "", true, ((a.now() - *at) / 530.0) as i64 % 2 == 0, false);
                }
                Row::Button(label, run) => {
                    let style = button_style(&th);
                    let w = g.measure(label, style, 10_000.0).0 + 32.0;
                    let area = rect(b.right() - 6.0 - w, b.y, w, b.h - 6.0);
                    g.fill(area, 10.0, th.accent);
                    let share = c.spot(area, 10.0, Spot { click: Some(run.clone()), ..Default::default() });
                    g.text(label, area.inset(-2.0, 0.0), Txt { color: th.on_accent.fade(share), ..style });
                }
                Row::Free(_, paint) => paint(a, c, b),
                Row::List(..) => {}
            }
        }
        y - r.y
    }

    fn item(c: &mut Canvas, i: &Item, b: Rect) {
        let (g, th) = (c.ui.g, c.ui.th);
        let armed = i.spot.twice && c.armed == Some(c.spots.len());
        if armed || i.on {
            g.fill(b, 10.0, if armed { DEEP_RED } else { th.soft });
        }
        let share = if i.off { 0.35 } else { c.spot(b, 10.0, i.spot.clone()) };
        let ink = if armed { WHITE } else { th.fg }.fade(share);
        g.text(&i.icon, rect(b.x + 4.0, b.y, 26.0, b.h), Txt { align: Align::Left, ..Txt::icon(if i.close.is_some() { 12.0 } else { 14.0 }, ink) });
        let lead = if i.icon.is_empty() { 12.0 } else { 36.0 };
        let mut text = rect(b.x + lead, b.y, b.w - lead - 8.0, b.h);
        if !i.hint.is_empty() {
            let w = g.width(&i.hint, Txt::new(12.0, th.dim)).min(text.w * 0.6);
            g.text(&i.hint, rect(b.right() - 5.0 - w, b.y, w + 1.0, b.h), Txt::new(12.0, th.dim.fade(share)).right());
            text.w -= w;
        }
        if let Some(close) = &i.close {
            text.w -= 30.0;
            let x = rect(b.right() - 30.0, b.cy() - 13.0, 26.0, 26.0);
            let share = c.spot(x, 10.0, close.clone());
            g.text("\u{E8BB}", x, Txt::icon(11.0, th.fg.fade(share)));
        }
        let label = if armed { f("Klik lagi untuk {0}", &[&inline(&i.label)]) } else { i.label.clone() };
        g.text(&label, text, Txt::new(13.5, ink));
    }

    fn height(&self, g: &Gfx, rows: &[Row]) -> f32 {
        rows.iter().map(|r| tall(g, r, self.wide - 2.0 * PAD, &self.place.theme)).sum::<f32>() + 2.0 * PAD
    }
    fn size(&self, height: f32) -> (i32, i32) {
        (((self.wide + 2.0 * EDGE) * self.k()).ceil() as i32, ((height + 2.0 * EDGE) * self.k()).ceil() as i32)
    }
    fn draw(&mut self, a: &App, now: f64) {
        let mut sheet = Sheet::default();
        (self.fill)(a, &mut sheet);
        let height = self.height(a.gfx(), &sheet.0);
        let (w, h) = self.size(height);
        // Di tengah daerahnya, menempel ke atas atau ke bawahnya, dan tidak keluar dari layar.
        let (m, r) = (&self.place.monitor, self.place.area);
        // Menu klik kanan yang tidak muat terbuka ke arah sebaliknya.
        let turned = |at: i32, size: i32, from: i32, to: i32| if at + size <= to { at } else if at - size >= from { at - size } else { to - size };
        let (x, y) = if self.place.corner {
            (turned(r.0, w, m.left, m.left + m.w), turned(r.1, h, m.top, m.top + m.h))
        } else {
            ((r.0 + (r.2 - w) / 2).min(m.left + m.w - w).max(m.left), if self.place.above { r.1 - h } else { r.1 + r.3 }.min(m.top + m.h - h).max(m.top))
        };
        self.at = (x, y, w, h);
        let Some(s) = self.layer.take(w, h) else { return };
        // Nomor yang disorot bisa berubah setelah isinya berganti, jadi digambar sekali lagi bila perlu.
        for _ in 0..2 {
            if self.paint(a, &s, &sheet.0, height).is_err() {
                break;
            }
            let over = self.find(self.mouse);
            if over == self.over {
                break;
            }
            self.over = over;
        }
        let (opacity, slide) = self.look(a, now);
        self.layer.present(s, x, y + (slide * self.k()) as i32, opacity);
        (self.stale, self.drawn) = (false, now);
    }

    fn paint(&mut self, a: &App, s: &Surface, rows: &[Row], height: f32) -> crate::gfx::Result<()> {
        let (g, k, th) = (a.gfx(), self.k(), self.place.theme);
        g.begin(s)?;
        g.place(k, 0.0, 0.0);
        let card = rect(EDGE, EDGE, self.wide, height);
        g.framed(card, 14.0, th.panel, th.track);
        let none = HashMap::new();
        let mut ui = Ui::new(g, th, self.mouse, None, &none);
        let down = self.down.map(|d| d.0);
        let mut c = Canvas { ui: &mut ui, spots: vec![], over: self.over.filter(|o| down.is_none_or(|d| d == *o)), down: down.filter(|d| Some(*d) == self.over), armed: self.armed.map(|x| x.0), clip: None };
        let mut r = card.inset(PAD, PAD);
        let mut from = 0;
        for (i, row) in rows.iter().enumerate() {
            // Daftar bergulir digambar sendiri, di antara baris biasa sebelum dan sesudahnya.
            if let Row::List(_, inside) = row {
                let above = Flyout::rows(&mut c, a, &rows[from..i], r, &mut self.typed);
                r.cut_top(above);
                from = i + 1;
                let view = r.cut_top(tall(g, row, r.w, &th));
                let whole: f32 = inside.iter().map(|x| tall(g, x, view.w, &th)).sum();
                self.most = (whole - view.h).max(0.0);
                self.scroll = self.scroll.clamp(0.0, self.most);
                let room = view.w - if self.most > 0.0 { BAR } else { 0.0 };
                g.clip(view);
                c.clip = Some(view);
                Flyout::rows(&mut c, a, inside, rect(view.x, view.y - self.scroll, room, view.h), &mut self.typed);
                c.clip = None;
                g.unclip();
                if self.most > 0.0 {
                    scroll_bar(g, &th, rect(view.right() - BAR, view.y, BAR, view.h), self.scroll, whole);
                }
            }
        }
        Flyout::rows(&mut c, a, &rows[from..], r, &mut self.typed);
        let spots = c.spots;
        if let Some(s) = self.chosen.and_then(|i| spots.get(i)) {
            g.frame(s.area.inset(-1.0, -1.0), 10.0, th.accent, 2.0);
        }
        self.asked.tell(a, ui.tip.take(), th);
        g.end()?;
        self.spots = spots;
        Ok(())
    }
    fn find(&self, at: Option<(f32, f32)>) -> Option<usize> {
        let at = at?;
        self.spots.iter().rposition(|s| s.area.has(at))
    }
    fn slide(&self, i: usize, x: f32) -> Option<(Slide, f32)> {
        let s = self.spots.get(i)?;
        Some((s.slide.clone()?, Ui::slide_at(s.area, x)))
    }
    fn layout(&self, a: &App) -> Option<crate::gfx::Layout> {
        a.gfx().layout(&self.typed.as_ref()?.0.text, &Txt::new(14.0, self.place.theme.fg).wrap().top(), 100_000.0, 100_000.0).ok()
    }
    /// Menaruh kursor di titik yang ditekan pada kolom ketiknya.
    fn point(&mut self, a: &App, at: (f32, f32), extend: bool) {
        let (Some(area), Some(l)) = (self.spots.iter().find(|s| s.field).map(|s| s.area), self.layout(a)) else { return };
        if let Some((f, _, typed)) = &mut self.typed {
            f.point(&l, at.0 - area.x - 13.0 + f.shift, 5.0, extend);
            *typed = a.now();
        }
    }
    fn type_in(&mut self, a: &App, edit: impl FnOnce(&mut Field)) {
        if let Some((f, most, typed)) = &mut self.typed {
            edit(f);
            // Batasnya dihitung dalam huruf, bukan byte.
            if f.text.chars().count() > *most {
                let text: String = f.text.chars().take(*most).collect();
                f.set(&text);
            }
            *typed = a.now();
        }
        let wide = self.wide - 2.0 * PAD - 38.0;
        if let (Some(l), Some((f, ..))) = (self.layout(a), &mut self.typed) {
            f.follow(&l, wide, 19.0, false);
        }
        self.stale = true;
    }
    fn step_choice(&mut self, by: i32) {
        let all: Vec<usize> = (0..self.spots.len()).filter(|i| self.spots[*i].click.is_some() && !self.spots[*i].field).collect();
        if all.is_empty() {
            return;
        }
        let next = match self.chosen.and_then(|c| all.iter().position(|i| *i == c)) {
            Some(at) => (at as i32 + by).rem_euclid(all.len() as i32) as usize,
            None if by > 0 => 0,
            None => all.len() - 1,
        };
        (self.chosen, self.stale) = (Some(all[next]), true);
    }
}

/// Batang gulir di kotak ini; `whole` tinggi seluruh isinya. Mengembalikan letak pegangannya.
pub fn scroll_bar(g: &Gfx, th: &Theme, r: Rect, at: f32, whole: f32) -> Rect {
    let tall = (r.h * r.h / whole).max(8.0);
    let thumb = rect(r.x, r.y + (r.h - tall) * at / (whole - r.h).max(1.0), r.w, tall);
    g.fill(thumb, 3.0, th.faint.fade(0.7));
    thumb
}

/// Lama mouse harus diam sebelum petunjuk sebuah tombol tampil, sama dengan bawaan WPF.
pub const TIP_WAIT: f64 = 1000.0;

/// Rupa petunjuk. `pad` jarak isinya dari sisi, atas, dan bawah; `room` lebar tulisannya sebelum turun baris.
#[derive(Clone, Copy)]
pub struct TipLook {
    pub paper: Color,
    pub edge: Color,
    pub text: Txt,
    pub radius: f32,
    pub pad: [f32; 3],
    pub room: f32,
}
impl TipLook {
    /// Ukurannya di layar berskala `k`, dan tempat tulisannya.
    fn plan(&self, g: &Gfx, text: &str, k: f32) -> ((i32, i32), Rect) {
        let [side, above, below] = self.pad;
        let (wide, tall) = g.measure(text, self.text.wrap().top(), self.room);
        let size = ((wide.ceil() + side * 2.0 + 2.0) * k, (tall + above + below + 2.0) * k);
        ((size.0.ceil() as i32, size.1.ceil() as i32), rect(side + 1.0, above + 1.0, wide.ceil() + 1.0, tall))
    }
    fn draw(&self, g: &Gfx, s: &Surface, text: &str, place: Rect, k: f32) {
        if g.begin(s).is_ok() {
            g.place(k, 0.0, 0.0);
            let r = rect(0.0, 0.0, s.w as f32 / k, s.h as f32 / k);
            g.fill(r.inset(1.0, 1.0), self.radius - 0.5, self.paper);
            g.frame(r.inset(0.5, 0.5), self.radius, self.edge, 1.0);
            g.text(text, place, self.text.wrap().top());
            let _ = g.end();
        }
    }
    #[cfg(test)]
    pub fn photo(&self, g: &Gfx, text: &str, k: f32) -> Option<Surface> {
        let ((w, h), place) = self.plan(g, text, k);
        let s = Surface::new(w, h).ok()?;
        self.draw(g, &s, text, place, k);
        Some(s)
    }
}
impl From<Theme> for TipLook {
    fn from(th: Theme) -> TipLook {
        TipLook { paper: th.panel, edge: th.track, text: Txt::new(12.0, th.fg), radius: 8.0, pad: [10.0, 6.0, 6.0], room: 320.0 }
    }
}

/// Petunjuk yang terakhir diminta sebuah jendela. Dengan ini waktunya tidak diulang setiap kali jendelanya digambar.
#[derive(Default)]
pub struct Asked(Option<(Rect, String)>);

impl Asked {
    /// `tip` petunjuk untuk yang sedang ditunjuk mouse di jendela itu: daerahnya, teksnya, dan berapa lama mouse harus diam.
    pub fn tell(&mut self, a: &App, tip: Option<(Rect, String, f64)>, look: impl Into<TipLook>) {
        let same = match (&self.0, &tip) {
            (None, None) => true,
            (Some((r, text)), Some(t)) => *text == t.1 && r.cross(&t.0).w > 0.0 && r.cross(&t.0).h > 0.0,
            _ => false,
        };
        if same {
            return;
        }
        let (look, before) = (look.into(), std::mem::replace(&mut self.0, tip.as_ref().map(|t| (t.0, t.1.clone()))));
        a.soon(move |a| {
            let now = a.now();
            let Some(p) = a.part_mut::<Flyouts>() else { return };
            match tip {
                Some((_, text, wait)) => p.ask(text, Near::Mouse(look), now, wait),
                // Jendela lain mungkin sudah meminta petunjuknya sendiri.
                None => p.drop_tip(before.map(|b| b.1).as_deref()),
            }
        });
    }
}

/// Letak keterangan kecil: di sebelah ikonnya, atau di bawah mouse.
enum Near {
    Beside(Beside),
    Mouse(TipLook),
}

/// Keterangan kecil untuk yang sedang ditunjuk.
struct Tip {
    layer: Layer,
    text: String,
    /// Jendela di bawah mouse saat keterangannya muncul di sana. Keterangannya hilang begitu mouse meninggalkannya.
    under: Option<isize>,
}

#[derive(Default)]
pub struct Flyouts {
    open: Option<Flyout>,
    /// Yang sedang memudar setelah ditutup.
    leaving: Option<Flyout>,
    tip: Option<Tip>,
    tip_next: Option<(String, Near, f64)>,
}

impl Flyouts {
    fn close(&mut self, a: &mut App, back: bool) {
        let Some(mut f) = self.open.take() else { return };
        // Fokus kembali saat itu juga: sebelum perintah barisnya berjalan, dan sebelum panel lain dibuka.
        if back && !cfg!(test) && window::foreground() == f.layer.hwnd {
            appwindows::hand_back(f.before);
        }
        let part = f.place.part;
        f.closed = Some(a.now());
        self.leaving = Some(f);
        a.order((part, "panel-tutup", 0));
    }
    fn click(&mut self, a: &mut App, i: usize, right: bool, now: f64) {
        let Some(f) = &mut self.open else { return };
        let Some(s) = f.spots.get(i).cloned() else { return };
        let Some(run) = (if right { s.right } else { s.click }) else { return };
        if s.twice && !right {
            let waited = now - std::mem::replace(&mut f.clicked, now) > SETTLE;
            if !waited || f.armed.is_none_or(|x| x.0 != i) {
                if waited {
                    f.armed = Some((i, now));
                }
                f.stale = true;
                return;
            }
        }
        if !right && !s.keep {
            self.close(a, true);
        }
        a.soon(move |a| {
            run(a);
            a.touch_flyout();
        });
    }
    /// Meminta keterangan ini tampil setelah `wait`. Setelah satu keterangan tampil, tetangganya langsung menyusul.
    fn ask(&mut self, text: String, near: Near, now: f64, wait: f64) {
        let wait = if self.tip.is_some() { 60.0 } else { wait };
        if matches!(near, Near::Mouse(_)) {
            self.tip = None;
        }
        self.tip_next = Some((text, near, now + wait));
    }
    /// Keterangan yang sedang ditunggu tampil.
    #[cfg(test)]
    pub fn tip_waiting(&self) -> Option<&str> {
        self.tip_next.as_ref().map(|t| t.0.as_str())
    }
    /// Menghilangkan keterangan ini; None menghilangkan apa pun yang tampil.
    fn drop_tip(&mut self, text: Option<&str>) {
        let mine = |t: &str| text.is_none_or(|x| x == t);
        if self.tip.as_ref().is_some_and(|t| mine(&t.text)) {
            self.tip = None;
        }
        if self.tip_next.as_ref().is_some_and(|t| mine(&t.0)) {
            self.tip_next = None;
        }
    }
    fn draw_tip(&mut self, a: &App, text: String, near: Near) {
        let (monitor, look) = match &near {
            Near::Beside(b) => (b.monitor.clone(), b.theme.into()),
            Near::Mouse(look) => (window::monitor_at(window::cursor()), *look),
        };
        let (g, k) = (a.gfx(), monitor.dpi);
        let ((w, h), place) = look.plan(g, &text, k);
        let first = self.tip.is_none();
        if first {
            self.tip = Layer::new("Keterangan KCG Notch", Level::Top, false).ok().map(|layer| {
                layer.click_through(true);
                Tip { layer, text: String::new(), under: None }
            });
        }
        let Some(tip) = &mut self.tip else { return };
        let Some(s) = tip.layer.take(w, h) else { return };
        look.draw(g, &s, &text, place, k);
        let (x, y) = match &near {
            Near::Beside(b) => (b.area.0, if b.above { b.area.1 - h } else { b.area.1 + b.area.3 }),
            Near::Mouse(_) => {
                let ((x, y), tall) = (window::cursor(), (20.0 * k) as i32);
                (x, if y + tall + h > monitor.top + monitor.h { y - h } else { y + tall })
            }
        };
        tip.layer.present(s, x.min(monitor.left + monitor.w - w).max(monitor.left), y, 1.0);
        tip.under = matches!(near, Near::Mouse(_)).then(window::at_mouse);
        tip.text = text;
        if first {
            tip.layer.show(true);
        }
    }
    fn pane(&mut self, a: &mut App, pane: Pane, now: f64) {
        let Some(f) = &mut self.open else { return };
        let k = f.k();
        let at = |x: i32, y: i32| (x as f32 / k, y as f32 / k);
        let slid = |a: &App, (set, v): (Slide, f32)| {
            a.soon(move |a| {
                set(a, v);
                a.touch_flyout();
            });
        };
        match pane {
            Pane::Move(x, y) => {
                f.layer.track();
                let m = at(x, y);
                f.mouse = Some(m);
                if let Some((i, from)) = f.down {
                    if let Some(s) = f.slide(i, m.0) {
                        slid(a, s);
                    } else if f.spots.get(i).is_some_and(|s| s.field) {
                        f.point(a, m, true);
                        f.stale = true;
                    } else if (m.0 - from.0).hypot(m.1 - from.1) >= 8.0
                        && let Some(pull) = f.spots.get(i).and_then(|s| s.pull.clone())
                    {
                        (f.down, f.stale) = (None, true);
                        a.soon(move |a| pull(a));
                    }
                }
                // Daerah yang tidak bisa ditekan pun bisa berubah saat ditunjuk, misalnya tombol di dalam kartu.
                let over = f.find(f.mouse);
                f.stale |= over != f.over || over.is_some();
                f.over = over;
            }
            Pane::Leave => (f.mouse, f.over, f.stale) = (None, None, true),
            Pane::Down(x, y) | Pane::Double(x, y) => {
                let m = at(x, y);
                f.mouse = Some(m);
                f.over = f.find(f.mouse);
                (f.chosen, f.stale, f.down) = (None, true, f.over.map(|i| (i, m)));
                if let Some(i) = f.over {
                    if f.spots[i].field {
                        f.point(a, m, window::held(VK_SHIFT));
                    } else if let Some(s) = f.slide(i, m.0) {
                        slid(a, s);
                    }
                }
            }
            Pane::Up(x, y) => {
                let over = f.find(Some(at(x, y)));
                let down = f.down.take().map(|d| d.0);
                f.stale = true;
                if let Some(i) = down.filter(|d| Some(*d) == over && !f.spots[*d].field) {
                    self.click(a, i, false, now);
                }
            }
            Pane::Right(x, y) => {
                if let Some(i) = f.find(Some(at(x, y))) {
                    self.click(a, i, true, now);
                }
            }
            Pane::Wheel(by) => (f.scroll, f.stale) = ((f.scroll - by * 48.0).clamp(0.0, f.most), true),
            Pane::Key(key) => self.key(a, VIRTUAL_KEY(key), now),
            Pane::Char(c) if c >= 32 && c != 127 && !window::held(VK_CONTROL) => f.type_in(a, |f| f.insert(&String::from_utf16_lossy(&[c]), 4000)),
            Pane::Blur => self.close(a, false),
            Pane::Close => self.close(a, true),
            _ => {}
        }
    }
    fn key(&mut self, a: &mut App, k: VIRTUAL_KEY, now: f64) {
        let Some(f) = &mut self.open else { return };
        let (ctrl, shift) = (window::held(VK_CONTROL), window::held(VK_SHIFT));
        if k == VK_ESCAPE {
            return self.close(a, true);
        }
        if f.typed.is_some() && !matches!(k, VK_UP | VK_DOWN | VK_TAB) {
            let hwnd = f.layer.hwnd;
            match k {
                VK_RETURN => {
                    if let Some(i) = f.spots.iter().position(|s| s.field) {
                        self.click(a, i, false, now);
                    }
                }
                VK_A if ctrl => f.type_in(a, Field::all),
                VK_C | VK_X if ctrl => {
                    if let Some((t, ..)) = f.typed.as_ref().filter(|t| !t.0.chosen().is_empty()) {
                        shell::copy(hwnd, t.chosen());
                        if k == VK_X {
                            f.type_in(a, |f| f.insert("", usize::MAX));
                        }
                    }
                }
                VK_V if ctrl => {
                    let text = shell::paste(hwnd).replace('\n', " ");
                    f.type_in(a, |f| f.insert(&text, 4000));
                }
                VK_BACK => f.type_in(a, |f| f.erase(if ctrl { Go::WordLeft } else { Go::Left })),
                VK_DELETE => f.type_in(a, |f| f.erase(if ctrl { Go::WordRight } else { Go::Right })),
                VK_LEFT => f.type_in(a, |f| f.go(if ctrl { Go::WordLeft } else { Go::Left }, shift)),
                VK_RIGHT => f.type_in(a, |f| f.go(if ctrl { Go::WordRight } else { Go::Right }, shift)),
                VK_HOME => f.type_in(a, |f| f.go(Go::Start, shift)),
                VK_END => f.type_in(a, |f| f.go(Go::Finish, shift)),
                _ => {}
            }
            return;
        }
        match k {
            VK_DOWN => f.step_choice(1),
            VK_UP => f.step_choice(-1),
            VK_TAB => f.step_choice(if shift { -1 } else { 1 }),
            VK_RETURN | VK_SPACE => {
                if let Some(i) = f.chosen {
                    self.click(a, i, false, now);
                }
            }
            _ => {}
        }
    }
}

impl Part for Flyouts {
    fn name(&self) -> &'static str {
        "panel"
    }
    fn second(&mut self, _a: &mut App, _now: f64) {
        if let Some(f) = &mut self.open {
            f.stale = true;
        }
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.tip_next.as_ref().is_some_and(|t| now >= t.2)
            && let Some((text, near, _)) = self.tip_next.take()
        {
            self.draw_tip(a, text, near);
        }
        if self.tip.as_ref().is_some_and(|t| t.under.is_some_and(|w| w != window::at_mouse())) {
            self.tip = None;
        }
        if let Some(f) = &mut self.leaving {
            let ((opacity, _), (x, y, w, h)) = (f.look(a, now), f.at);
            if opacity <= 0.0 {
                self.leaving = None;
            } else if let Some(s) = f.layer.take(w, h) {
                f.layer.present(s, x, y, opacity);
            }
        }
        let Some(f) = &mut self.open else { return };
        let ((x, y), at) = (window::cursor(), f.at);
        let inside = x >= at.0 && y >= at.1 && x < at.0 + at.2 && y < at.1 + at.3;
        let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| window::held_now(*k));
        // Jendela KCG Notch yang lain tidak mengambil fokus, jadi klik di sana harus dilihat sendiri, dan fokusnya dikembalikan.
        if pressed && !inside && f.down.is_none() && now - f.opened > 120.0 && !cfg!(test) {
            return self.close(a, true);
        }
        if f.armed.is_some_and(|x| now - x.1 > 3000.0) {
            (f.armed, f.stale) = (None, true);
        }
        if f.stale || f.typed.is_some() && now - f.drawn > 265.0 {
            f.draw(a, now);
        } else if now - f.opened < 230.0 {
            let ((opacity, slide), (x, y, w, h)) = (f.look(a, now), f.at);
            if let Some(s) = f.layer.take(w, h) {
                f.layer.present(s, x, y + (slide * f.k()) as i32, opacity);
            }
        }
    }
    fn moving(&self, now: f64) -> bool {
        self.leaving.is_some() || self.open.as_ref().is_some_and(|f| f.stale || now - f.opened < 230.0)
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        let tip = self.tip_next.as_ref().map(|t| t.2);
        let watch = self.tip.as_ref().filter(|t| t.under.is_some()).map(|_| now + 150.0);
        self.open.as_ref().map(|_| now + 30.0).into_iter().chain(tip).chain(watch).reduce(f64::min)
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        if self.open.as_ref().is_some_and(|f| f.layer.id() == id) {
            self.pane(a, pane, now);
            return true;
        }
        self.leaving.as_ref().is_some_and(|f| f.layer.id() == id) || self.tip.as_ref().is_some_and(|t| t.layer.id() == id)
    }
    fn quit(&mut self, _a: &mut App) {
        *self = Flyouts::default();
    }
}

impl App {
    /// Membuka panel selebar `wide` di sebelah `beside`, menggantikan yang sedang terbuka.
    pub fn open_flyout(&mut self, beside: Beside, wide: f32, fill: impl Fn(&App, &mut Sheet) + 'static) {
        let fill: Fill = Rc::new(fill);
        self.hide_tip();
        self.with::<Flyouts>(|p, a| {
            p.close(a, true);
            p.leaving = None;
            let Ok(layer) = Layer::new("Panel kecil KCG Notch", Level::Top, true) else { return };
            let (now, before) = (a.now(), window::foreground().0 as isize);
            let mut f = Flyout { layer, place: beside, wide, fill, at: (0, 0, 0, 0), spots: vec![], mouse: None, over: None, down: None, chosen: None, armed: None, clicked: now, typed: None, scroll: 0.0, most: 0.0, stale: true, drawn: now, opened: now, closed: None, before, asked: Asked::default() };
            f.draw(a, now);
            f.layer.show(true);
            if !cfg!(test) {
                f.layer.focus();
            }
            p.open = Some(f);
        });
    }
    /// Menu klik kanan di kolom teks; `copies` berarti ada yang terpilih dan boleh disalin.
    pub fn open_edit_menu(&mut self, theme: Theme, copies: bool, run: impl Fn(&mut App, VIRTUAL_KEY) + 'static) {
        let run = Rc::new(run);
        self.open_flyout(Beside::mouse(EDIT, theme), 190.0, move |_, s| {
            let held = if cfg!(target_os = "macos") { "\u{2318}" } else { "Ctrl+" };
            for (label, letter, key) in [("Potong", 'X', VK_X), ("Salin", 'C', VK_C), ("Tempel", 'V', VK_V)] {
                let run = run.clone();
                s.item("", t(label), move |a| run(a, key)).hint(format!("{held}{letter}")).enabled(copies || key == VK_V);
            }
        });
    }
    /// Selama menunya terbuka, kolom teksnya masih dianggap sedang diketik.
    pub fn edit_menu_open(&self) -> bool {
        self.part::<Flyouts>().is_some_and(|p| p.open.as_ref().is_some_and(|f| f.place.part == EDIT))
    }
    /// Mengganti isi panel yang sedang terbuka.
    pub fn refill_flyout(&mut self, fill: Fill) {
        let now = self.now();
        if let Some(f) = self.part_mut::<Flyouts>().and_then(|p| p.open.as_mut()) {
            (f.fill, f.typed, f.chosen, f.armed, f.clicked, f.scroll, f.stale) = (fill, None, None, None, now, 0.0, true);
        }
    }
    /// Datanya berubah, jadi panel yang terbuka perlu digambar ulang.
    pub fn touch_flyout(&mut self) {
        if let Some(f) = self.part_mut::<Flyouts>().and_then(|p| p.open.as_mut()) {
            f.stale = true;
        }
    }
    /// `back` berarti fokus kembali ke jendela yang tadi dipakai.
    pub fn close_flyout(&mut self, back: bool) {
        self.with::<Flyouts>(|p, a| p.close(a, back));
    }
    pub fn flyout_open(&self) -> bool {
        self.part::<Flyouts>().is_some_and(|p| p.open.is_some())
    }
    /// Ada panel terbuka milik fitur ini di layar ini.
    pub fn flyout_on(&self, part: &str, device: &str) -> bool {
        self.part::<Flyouts>().is_some_and(|p| p.open.as_ref().is_some_and(|f| f.place.part == part && f.place.monitor.device == device))
    }
    /// Isi kolom ketik di panel yang terbuka, atau yang baru saja ditutup.
    pub fn flyout_text(&self) -> String {
        let f = self.part::<Flyouts>().and_then(|p| p.open.as_ref().or(p.leaving.as_ref()));
        f.and_then(|f| f.typed.as_ref()).map_or(String::new(), |t| t.0.text.trim().to_owned())
    }
    /// Jendela panel yang terbuka, misalnya sebagai asal berkas yang diseret.
    pub fn flyout_hwnd(&self) -> Option<Handle> {
        self.part::<Flyouts>().and_then(|p| p.open.as_ref()).map(|f| f.layer.hwnd)
    }

    /// Keterangan kecil di sebelah ikon yang ditunjuk, sesudah mouse berhenti sebentar. Panggil lagi dengan teks lain untuk menggantinya.
    pub fn show_tip(&mut self, text: &str, beside: Beside) {
        if text.is_empty() || self.flyout_open() || self.menu_open() {
            return self.hide_tip();
        }
        let now = self.now();
        let Some(p) = self.part_mut::<Flyouts>() else { return };
        if p.tip.as_ref().is_none_or(|t| t.text != text) {
            p.ask(text.to_owned(), Near::Beside(beside), now, TIP_WAIT);
        }
    }
    pub fn hide_tip(&mut self) {
        if let Some(p) = self.part_mut::<Flyouts>() {
            p.drop_tip(None);
        }
    }

    /// Judul dan semua baris yang bisa diklik di panel yang terbuka.
    #[cfg(test)]
    pub fn flyout_labels(&mut self) -> Vec<String> {
        let mut out = vec![];
        self.with::<Flyouts>(|p, a| {
            let mut sheet = Sheet::default();
            (p.open.as_ref().expect("panelnya terbuka").fill)(a, &mut sheet);
            out = sheet.0.iter().filter_map(|r| if let Row::Title(t) | Row::Button(t, _) | Row::Item(Item { label: t, .. }) = r { Some(t.clone()) } else { None }).collect();
        });
        out
    }
    /// Mengeklik baris atau tombol ini.
    #[cfg(test)]
    pub fn flyout_press(&mut self, label: &str) {
        let mut found: Option<Run> = None;
        self.with::<Flyouts>(|p, a| {
            let mut sheet = Sheet::default();
            (p.open.as_ref().expect("panelnya terbuka").fill)(a, &mut sheet);
            let keep = sheet.0.iter().find_map(|r| match r {
                Row::Item(i) if i.label == label => {
                    found = i.spot.click.clone();
                    Some(i.spot.keep)
                }
                Row::Button(t, run) if t == label => {
                    found = Some(run.clone());
                    Some(false)
                }
                _ => None,
            });
            if keep == Some(false) {
                p.close(a, true);
            }
        });
        let Some(run) = found else { panic!("tidak ada baris {label}") };
        run(self);
        self.run_soon();
    }
    /// Mengganti isi kolom ketiknya.
    #[cfg(test)]
    pub fn flyout_type(&mut self, text: &str) {
        self.flyout_photo();
        if let Some((f, ..)) = self.part_mut::<Flyouts>().and_then(|p| p.open.as_mut()).and_then(|f| f.typed.as_mut()) {
            f.set(text);
        }
    }
    /// Gambar panel yang sedang terbuka, untuk memeriksa tampilannya.
    #[cfg(test)]
    pub fn flyout_photo(&mut self) -> Option<Surface> {
        self.flyout_photo_tall(0.0)
    }
    /// Seperti `flyout_photo`, dengan kartu paling sedikit setinggi ini.
    #[cfg(test)]
    pub fn flyout_photo_tall(&mut self, least: f32) -> Option<Surface> {
        let mut out = None;
        self.with::<Flyouts>(|p, a| {
            let Some(f) = &mut p.open else { return };
            let mut sheet = Sheet::default();
            (f.fill)(a, &mut sheet);
            let height = f.height(a.gfx(), &sheet.0).max(least);
            let (w, h) = f.size(height);
            out = Surface::new(w, h).ok().filter(|s| f.paint(a, s, &sheet.0, height).is_ok());
        });
        out
    }
}
