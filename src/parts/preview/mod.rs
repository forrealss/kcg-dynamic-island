//! Pratinjau berkas dengan Spasi di File Explorer dan desktop, atau dari rak.
mod load;
mod markdown;
mod text;

use super::{Part, flyout::Asked, menu::Item};
use crate::{
    Act,
    app::App,
    core::{media::clock, shelf::name_of},
    field::Go,
    geom::{Rect, rect},
    gfx::{Picture, Surface},
    lang::{f, t},
    options::Rows,
    ui::{self, Hit, Ui},
    win::{
        apps, explorer,
        film::{Event, Film, Told},
        icons,
        sheet::Sheet,
        window::{self, Pane},
    },
};
use load::{Body, Loaded, Page, Room};
use markdown::Document;
use std::{
    any::Any,
    collections::{HashMap, HashSet},
    sync::mpsc::Sender,
};
use text::TextView;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const HEAD: f32 = 50.0;
/// Tinggi bilah pemutar.
const BAR: f32 = 52.0;
/// Jarak antar halaman PDF, dan dari tepi jendelanya.
const GAP: f32 = 12.0;
const EDGE: f32 = 20.0;

/// Berkas yang sedang dipilih di Explorer; `follow` berarti karena panah ditekan selagi pratinjau terbuka.
struct Selected(Option<String>, bool);

/// Tempat isinya bergulir, serta jalur batang gulir tegak dan mendatarnya bila isinya tidak muat.
struct Port {
    view: Rect,
    down: Option<Rect>,
    side: Option<Rect>,
}

enum View {
    Waiting,
    Card(Option<Picture>, Vec<(String, bool)>),
    Photo(Picture),
    Text(TextView),
    Markdown(Document),
    Pdf { ratios: Vec<f32>, pages: HashMap<usize, Picture>, asked: HashSet<usize>, ask: Sender<(usize, u32)> },
    Media { film: Option<Film>, video: bool, icon: Option<Picture>, playing: bool },
    Archive(Vec<(String, String)>, usize),
}

/// Yang sedang dipegang mouse.
#[derive(Clone, Copy, PartialEq)]
enum Hold {
    Nothing,
    /// Kepala jendela, dengan jarak kursor dari sudutnya.
    Head(i32, i32),
    /// Bilah gulir tegak dan mendatar, dengan letak pegangannya.
    Down(f32),
    Side(f32),
    Text,
    Seek(f32),
}

struct Window {
    sheet: Sheet,
    /// Tidak mengambil fokus, supaya panah di Explorer tetap memindahkan pilihan.
    passive: bool,
    path: String,
    detail: String,
    serial: u64,
    view: View,
    room: Room,
    /// Area kerja layarnya: kiri, atas, lebar, tinggi, dalam piksel.
    work: (i32, i32, i32, i32),
    /// Ukuran seluruhnya tanpa skala, dan letaknya dalam piksel.
    size: (f32, f32),
    place: (i32, i32),
    surface: Option<Surface>,
    shown: bool,
    dirty: bool,
    /// Guliran ke bawah dan ke samping.
    at: (f32, f32),
    mouse: Option<(f32, f32)>,
    asked: Asked,
    hits: Vec<Hit>,
    pressed: Option<Act>,
    hold: Hold,
    /// Tulisannya sudah diklik, jadi kolomnya berbingkai seperti kolom ketik yang sedang dipakai.
    focus: bool,
    /// Blok kode yang baru disalin, dan sampai kapan tandanya tampil.
    copied: Option<(usize, f64)>,
}

#[derive(Default)]
pub struct Preview {
    window: Option<Window>,
    serial: u64,
    space: bool,
    /// Kapan terakhir mengetik tombol lain; spasi di tengah ketikan cepat adalah bagian dari pencarian nama berkas di Explorer.
    typed: Option<f64>,
    /// Kapan pilihan di Explorer dibaca lagi setelah panah dilepas.
    follow: Option<f64>,
    checked: f64,
}

fn act(what: &'static str) -> Act {
    Act::Part("pratinjau", what, 0)
}

impl App {
    /// Membuka pratinjau sebagai jendela biasa yang tertutup sendiri saat ditinggalkan.
    pub fn preview(&mut self, path: &str) {
        self.with::<Preview>(|p, a| p.show(a, path, false));
    }
}

fn work_area() -> ((i32, i32, i32, i32), f32) {
    let (x, y) = window::cursor();
    let all = window::monitors();
    all.iter().find(|m| x >= m.left && x < m.left + m.w && y >= m.top && y < m.top + m.h).or(all.first()).map_or(((0, 0, 1920, 1040), 1.0), |m| ((m.work.0, m.work.1, m.work.2 - m.work.0, m.work.3 - m.work.1), m.dpi))
}

impl Window {
    fn new(passive: bool) -> Option<Window> {
        let sheet = Sheet::new(&t("Pratinjau"), passive, false).ok()?;
        sheet.round();
        let (work, k) = work_area();
        Some(Window {
            sheet,
            passive,
            path: String::new(),
            detail: String::new(),
            serial: 0,
            view: View::Waiting,
            room: room(work, k),
            work,
            size: (480.0, 280.0),
            place: (0, 0),
            surface: None,
            shown: false,
            dirty: false,
            at: (0.0, 0.0),
            mouse: None,
            asked: Asked::default(),
            hits: vec![],
            pressed: None,
            hold: Hold::Nothing,
            focus: false,
            copied: None,
        })
    }
    fn body(&self) -> Rect {
        rect(0.0, HEAD, self.size.0, self.size.1 - HEAD)
    }
    /// Di tengah area kerja layarnya.
    fn arrange(&mut self, w: f32, h: f32) {
        self.size = (w.max(480.0).min(self.room.w), h.max(120.0).min(self.room.h) + HEAD);
        let (pw, ph) = ((self.size.0 * self.room.k).round() as i32, (self.size.1 * self.room.k).round() as i32);
        self.place = (self.work.0 + (self.work.2 - pw) / 2, self.work.1 + (self.work.3 - ph) / 2);
        self.sheet.place(self.place.0, self.place.1, pw, ph);
        self.dirty = true;
        self.put_film();
    }
    /// Gambar videonya mengisi ruang di atas bilah pemutarnya, dengan perbandingan aslinya.
    fn put_film(&self) {
        let View::Media { film: Some(film), video: true, .. } = &self.view else { return };
        let r = rect(0.0, HEAD, self.size.0, self.size.1 - HEAD - BAR);
        let (w, h) = film.video_size().map_or((r.w, r.h), |(w, h)| {
            let k = (r.w / w as f32).min(r.h / h as f32);
            (w as f32 * k, h as f32 * k)
        });
        let (r, k) = (r.center(w, h), self.room.k);
        film.place(((r.x * k) as i32, (r.y * k) as i32, (r.w * k).round() as i32, (r.h * k).round() as i32));
    }

    /// Tinggi dan lebar isi yang bisa digulir.
    fn extent(&self) -> (f32, f32) {
        match &self.view {
            View::Text(v) => (v.tall(), v.wide()),
            View::Markdown(d) => (d.tall(), 0.0),
            View::Pdf { ratios, .. } => (pdf_tops(ratios, self.sheet_wide()).last().copied().unwrap_or(0.0), 0.0),
            View::Archive(all, more) => (4.0 + all.len() as f32 * 26.0 + if *more > 0 { 17.0 } else { 0.0 } + 18.0, 0.0),
            _ => (0.0, 0.0),
        }
    }
    /// Lebar halaman PDF; yang tidak muat menyisakan tempat untuk batang gulirnya.
    fn sheet_wide(&self) -> f32 {
        let (View::Pdf { ratios, .. }, r) = (&self.view, self.body()) else { return 0.0 };
        let whole = r.w - EDGE * 2.0;
        if pdf_tops(ratios, whole).last().is_some_and(|t| *t > r.h) { whole - ui::BAR } else { whole }
    }
    fn port(&self) -> Port {
        let ((tall, wide), text) = (self.extent(), matches!(self.view, View::Text(_)));
        let edge = if text { text::edge(self.room.k) } else { 0.0 };
        let (r, pad) = (self.body().inset(edge, edge), if text { text::PAD } else { [0.0; 4] });
        let (w, h) = (r.w - pad[0] - pad[2], r.h - pad[1] - pad[3]);
        let down = tall > h + 0.5;
        let side = wide > w + 0.5 - if down { ui::BAR } else { 0.0 };
        let down = down || side && tall > h + 0.5 - ui::BAR;
        let (right, bottom) = (if down { ui::BAR } else { 0.0 }, if side { ui::BAR } else { 0.0 });
        Port {
            view: rect(r.x + pad[0], r.y + pad[1], w - right, h - bottom),
            down: down.then(|| rect(r.right() - ui::BAR, r.y, ui::BAR, r.h - bottom)),
            side: side.then(|| rect(r.x, r.bottom() - ui::BAR, r.w - right, ui::BAR)),
        }
    }
    fn most(&self) -> (f32, f32) {
        let (e, r) = (self.extent(), self.port().view);
        ((e.0 - r.h).max(0.0), (e.1 - r.w).max(0.0))
    }
    fn scroll(&mut self, down: f32, side: f32) {
        let most = self.most();
        let to = ((self.at.0 + down).clamp(0.0, most.0), (self.at.1 + side).clamp(0.0, most.1));
        self.dirty |= to != self.at;
        self.at = to;
    }
    /// Pegangan batang gulir: panjang jalurnya, panjang pegangannya, dan letaknya.
    fn grips(&self) -> ((f32, f32, f32), (f32, f32, f32)) {
        let (e, m, p) = (self.extent(), self.most(), self.port());
        let one = |track: f32, room: f32, whole: f32, most: f32, at: f32| {
            let long = (track * room / whole.max(1.0)).clamp(8.5, track.max(8.5));
            (track, long, if most > 0.0 { (track - long) * at / most } else { 0.0 })
        };
        (one(p.down.map_or(1.0, |r| r.h), p.view.h, e.0, m.0, self.at.0), one(p.side.map_or(1.0, |r| r.w), p.view.w, e.1, m.1, self.at.1))
    }

    fn draw(&mut self, a: &App, s: &mut Surface) -> windows::core::Result<()> {
        let (g, th, k) = (a.gfx(), a.th, self.room.k);
        let now = a.now();
        let scrolls = HashMap::new();
        g.begin(s)?;
        g.place(k, 0.0, 0.0);
        g.fill(rect(-1.0, -1.0, self.size.0 + 2.0, self.size.1 + 2.0), 0.0, th.panel.fade(1.0));
        let mut ui = Ui::new(g, th, self.mouse, self.pressed.clone(), &scrolls).rounded(k);
        let (r, port) = (self.body(), self.port());
        let (view, at) = (port.view, (g.snap(self.at.0), g.snap(self.at.1)));
        match &self.view {
            View::Waiting | View::Photo(_) | View::Pdf { .. } => {}
            View::Card(icon, lines) => card(&mut ui, icon.as_ref(), lines, rect(r.x, r.y, r.w, r.h - 18.0)),
            View::Text(v) => {
                v.paint(g, &th, view, at);
                if self.focus {
                    let edge = text::edge(k);
                    g.frame(r.inset(edge / 2.0, edge / 2.0), 10.0, th.accent, edge);
                }
            }
            View::Markdown(d) => d.paint(&mut ui, view, at.0, self.copied.filter(|c| now < c.1).map(|c| c.0)),
            View::Archive(all, more) => archive(&mut ui, all, *more, view, at.0),
            View::Media { film, video, icon, playing } => {
                let film = film.as_ref();
                if let (false, Some(p)) = (*video, icon) {
                    let face = rect(r.x, r.y, r.w, r.h - BAR);
                    g.picture(p, icons::inside(p, face.center(96.0, 96.0)), 0.0);
                }
                player(&mut ui, rect(r.x, r.bottom() - BAR, r.w, BAR), film, *playing, if let Hold::Seek(v) = self.hold { Some(v) } else { None });
            }
        }
        // Kepala digambar paling akhir, supaya isi yang digulir tidak menutupinya.
        self.head(a, &mut ui);
        let ((down, side), grip) = (self.grips(), th.faint.fade(0.7));
        if let Some(lane) = port.down {
            g.fill(rect(lane.x, lane.y + down.2, lane.w, down.1), 3.0, grip);
        }
        if let Some(lane) = port.side {
            g.fill(rect(lane.x + side.2, lane.y, side.1, lane.h), 3.0, grip);
        }
        self.hits = ui.hits;
        self.asked.tell(a, ui.tip.take(), th);
        g.end()?;
        self.pictures(s);
        Ok(())
    }

    fn head(&self, a: &App, ui: &mut Ui) {
        let fg = ui.th.fg;
        let mut r = rect(0.0, 0.0, self.size.0, HEAD);
        ui.g.fill(r, 0.0, ui.th.panel.fade(1.0));
        r.cut_right(10.0);
        ui.icon_button(r.cut_right(34.0).center(34.0, 30.0), "\u{E711}", 15.0, fg, &t("Tutup"), act("tutup"), true);
        r.cut_right(4.0);
        ui.icon_button(r.cut_right(34.0).center(34.0, 30.0), "\u{E8C8}", 15.0, fg, &t("Taruh di rak"), act("rak"), true);
        r.cut_right(8.0);
        let (label, snap) = (t("Buka"), |v: f32| ui.g.snap(v));
        let (wide, tall) = (snap(ui.g.width(&label, ui.plain(13.0))) + 28.0, snap(13.0 * 1.33) + 14.0);
        let button = r.cut_right(wide);
        ui.soft_button(rect(button.x, button.y + snap((HEAD - tall) / 2.0), wide, tall), &label, act("buka"), true);
        r.cut_right(14.0);
        let style = ui.dim(12.5);
        ui.text(&self.detail, r.cut_right(ui.g.snap(ui.g.width(&self.detail, style))), style.right());
        r.cut_right(12.0);
        r.cut_left(16.0);
        let badge = r.cut_left(20.0).center(20.0, 20.0);
        if let Some(p) = icons::get(&a.link(), "pratinjau", &self.path, 40) {
            ui.g.picture(&p, icons::inside(&p, badge), 0.0);
        }
        r.cut_left(10.0);
        ui.text(name_of(&self.path), r, ui.strong(14.0));
    }

    /// Foto dan halaman PDF disalin piksel demi piksel: sudah seukuran layarnya, dan tidak perlu disimpan dua kali.
    fn pictures(&self, s: &mut Surface) {
        let k = self.room.k;
        let (top, r) = ((HEAD * k).round() as i32, self.body());
        match &self.view {
            View::Photo(p) => {
                let at = ((s.w - p.w as i32) / 2, top + (s.h - top - p.h as i32) / 2);
                copy(s, p, at, top);
            }
            View::Pdf { ratios, pages, .. } => {
                let tops = pdf_tops(ratios, self.sheet_wide());
                let (left, wide) = ((EDGE * k).round() as i32, self.sheet_wide() * k);
                for (i, y) in tops.iter().enumerate().take(ratios.len()) {
                    let (y, tall) = (((r.y + y - self.at.0) * k).round() as i32, wide * ratios[i]);
                    if y > s.h || y + (tall as i32) < top {
                        continue;
                    }
                    match pages.get(&i) {
                        Some(p) => copy(s, p, (left, y), top),
                        None => white(s, (left, y, wide as i32, tall as i32), top),
                    }
                }
            }
            _ => {}
        }
    }
    /// Hanya halaman yang terlihat dan satu layar sesudahnya yang diminta; yang jauh dilepas supaya memorinya tidak membengkak.
    fn ask_pages(&mut self) {
        let (r, at, k, wide) = (self.body(), self.at.0, self.room.k, self.sheet_wide());
        let View::Pdf { ratios, pages, asked, ask } = &mut self.view else { return };
        let tops = pdf_tops(ratios, wide);
        let near = |i: usize, from: f32, to: f32| tops[i + 1] > from && tops[i] < to;
        for i in (0..ratios.len()).rev().filter(|i| near(*i, at, at + r.h * 2.0)) {
            if asked.insert(i) {
                let _ = ask.send((i, (wide * k).round() as u32));
            }
        }
        pages.retain(|i, _| near(*i, at - r.h * 2.0, at + r.h * 3.0));
        asked.retain(|i| pages.contains_key(i) || near(*i, at - r.h * 2.0, at + r.h * 3.0));
    }

    fn paint(&mut self, a: &App) {
        self.dirty = false;
        self.ask_pages();
        let (w, h) = ((self.size.0 * self.room.k).round() as i32, (self.size.1 * self.room.k).round() as i32);
        let Some(mut s) = self.surface.take().filter(|s| (s.w, s.h) == (w, h)).or_else(|| Surface::new(w, h).ok()) else { return };
        if self.draw(a, &mut s).is_ok() {
            if std::mem::replace(&mut self.shown, true) {
                self.sheet.present(&s, (0, 0, w, h));
            } else {
                self.sheet.show(&s);
                if !self.passive {
                    self.sheet.focus();
                }
            }
        }
        self.surface = Some(s);
    }

    /// Letak mouse di dalam isinya.
    fn inside(&self, m: (f32, f32)) -> (f32, f32) {
        let view = self.port().view;
        (m.0 - view.x, m.1 - view.y)
    }
    fn down(&mut self, m: (f32, f32)) {
        let (port, (down, side)) = (self.port(), self.grips());
        // Batangnya tipis, jadi sedikit di sebelahnya pun dianggap kena.
        let lane = |r: Option<Rect>| r.is_some_and(|r| r.inset(-4.0, -4.0).has(m) && m.1 > HEAD);
        if let Some(h) = self.hits.iter().rev().find(|h| h.area.has(m)).cloned() {
            if let Act::PartSlide(..) = h.act {
                self.hold = Hold::Seek(Ui::slide_at(h.area, m.0));
            } else {
                self.pressed = Some(h.act);
            }
        } else if lane(port.down) {
            // Menekan jalurnya memindahkan pegangannya ke sana.
            let at = m.1 - port.down.map_or(0.0, |r| r.y);
            self.hold = Hold::Down(if (down.2..down.2 + down.1).contains(&at) { at - down.2 } else { down.1 / 2.0 });
            self.drag(m);
        } else if lane(port.side) {
            let at = m.0 - port.side.map_or(0.0, |r| r.x);
            self.hold = Hold::Side(if (side.2..side.2 + side.1).contains(&at) { at - side.2 } else { side.1 / 2.0 });
            self.drag(m);
        } else if m.1 < HEAD {
            let c = window::cursor();
            self.hold = Hold::Head(c.0 - self.place.0, c.1 - self.place.1);
        } else {
            let (m, at) = (self.inside(m), self.at);
            if let View::Text(v) = &mut self.view {
                v.press(m, at, window::held(VK_SHIFT));
                (self.hold, self.focus) = (Hold::Text, !self.passive);
            }
        }
        self.dirty = true;
    }
    fn drag(&mut self, m: (f32, f32)) {
        let (port, most, (down, side)) = (self.port(), self.most(), self.grips());
        let r = port.view;
        match self.hold {
            Hold::Nothing => return,
            Hold::Head(dx, dy) => {
                let c = window::cursor();
                self.place = (c.0 - dx, c.1 - dy);
                let (w, h) = self.surface.as_ref().map_or((1, 1), |s| (s.w, s.h));
                self.sheet.place(self.place.0, self.place.1, w, h);
                return;
            }
            Hold::Down(from) => self.at.0 = ((m.1 - port.down.map_or(0.0, |r| r.y) - from) / (down.0 - down.1).max(1.0) * most.0).clamp(0.0, most.0),
            Hold::Side(from) => self.at.1 = ((m.0 - port.side.map_or(0.0, |r| r.x) - from) / (side.0 - side.1).max(1.0) * most.1).clamp(0.0, most.1),
            Hold::Text => {
                // Menarik melewati tepinya ikut menggulir.
                let over = if m.1 < r.y { m.1 - r.y } else { (m.1 - r.bottom()).max(0.0) };
                self.scroll(over.clamp(-40.0, 40.0), 0.0);
                let (m, at) = (self.inside((m.0, m.1.clamp(r.y, r.bottom()))), self.at);
                if let View::Text(v) = &mut self.view {
                    v.press(m, at, true);
                }
            }
            Hold::Seek(_) => {
                if let Some(h) = self.hits.iter().find(|h| matches!(h.act, Act::PartSlide(..))) {
                    self.hold = Hold::Seek(Ui::slide_at(h.area, m.0));
                }
            }
        }
        self.dirty = true;
    }
}

fn room((_, _, w, h): (i32, i32, i32, i32), k: f32) -> Room {
    Room { w: w as f32 / k * 0.78, h: h as f32 / k * 0.84 - HEAD, k }
}

/// Letak atas tiap halaman, ditambah tinggi seluruhnya di akhir.
fn pdf_tops(ratios: &[f32], wide: f32) -> Vec<f32> {
    let mut y = 0.0;
    let mut all: Vec<f32> = ratios
        .iter()
        .map(|r| {
            let at = y;
            y += wide * r + GAP;
            at
        })
        .collect();
    all.push(y - GAP + EDGE);
    all
}

/// Menaruh gambar di atas isinya; yang melewati kepala jendela dipotong.
fn copy(s: &mut Surface, p: &Picture, (x, y): (i32, i32), top: i32) {
    let (w, h) = (s.w, s.h);
    let (from, to) = (x.max(0), (x + p.w as i32).min(w));
    if from >= to {
        return;
    }
    let px = s.pixels_mut();
    for row in y.max(top)..(y + p.h as i32).min(h) {
        let src = &p.pixels[((row - y) * p.w as i32 + from - x) as usize * 4..][..(to - from) as usize * 4];
        for (t, f) in px[(row * w + from) as usize * 4..].chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            let clear = 255 - f[3] as u32;
            (0..3).for_each(|c| t[c] = (f[c] as u32 + (t[c] as u32 * clear + 127) / 255).min(255) as u8);
        }
    }
}
/// Halaman yang gambarnya belum datang.
fn white(s: &mut Surface, (x, y, w, h): (i32, i32, i32, i32), top: i32) {
    let (wide, tall) = (s.w, s.h);
    let px = s.pixels_mut();
    for row in y.max(top)..(y + h).min(tall) {
        px[(row * wide + x.max(0)) as usize * 4..(row * wide + (x + w).min(wide)) as usize * 4].fill(255);
    }
}

fn card(ui: &mut Ui, icon: Option<&Picture>, lines: &[(String, bool)], r: Rect) {
    if let Some(p) = icon {
        ui.g.picture(p, icons::inside(p, rect(28.0, r.cy() - 64.0, 128.0, 128.0)), 0.0);
    }
    let text = rect(182.0, r.y, r.w - 206.0, r.h);
    let style = |strong: bool| if strong { ui.strong(15.0) } else { ui.dim(13.5) }.wrap().top();
    let tall: Vec<f32> = lines.iter().map(|l| ui.g.snap(ui.g.measure(&l.0, style(l.1), text.w).1)).collect();
    let mut y = text.y + ui.g.snap((text.h - tall.iter().sum::<f32>() - 4.0 * (lines.len().max(1) - 1) as f32) / 2.0);
    for ((line, strong), h) in lines.iter().zip(tall) {
        ui.text(line, rect(text.x, y, text.w, h), style(*strong));
        y += h + 4.0;
    }
}

fn archive(ui: &mut Ui, all: &[(String, String)], more: usize, r: Rect, at: f32) {
    ui.g.clip(r);
    for (i, (name, size)) in all.iter().enumerate() {
        let mut row = rect(r.x + 22.0, r.y + 4.0 + i as f32 * 26.0 - at, r.w - 44.0, 26.0);
        if row.bottom() < r.y || row.y > r.bottom() {
            continue;
        }
        let style = ui.dim(12.5);
        ui.text(size, row.cut_right(ui.g.snap(ui.g.width(size, style))), style.right());
        row.cut_right(16.0);
        ui.text(name, row, ui.plain(13.0));
    }
    if more > 0 {
        ui.text(&f("dan {0} berkas lagi", &[&more]), rect(r.x + 22.0, r.y + 4.0 + all.len() as f32 * 26.0 - at, r.w - 44.0, 17.0), ui.dim(12.5));
    }
    ui.g.unclip();
}

fn player(ui: &mut Ui, r: Rect, film: Option<&Film>, playing: bool, held: Option<f32>) {
    let mut r = rect(r.x + 14.0, r.y + 8.0, r.w - 28.0, 32.0);
    let fg = ui.th.fg;
    ui.icon_button(r.cut_left(34.0).center(34.0, 30.0), if playing { "\u{E769}" } else { "\u{E768}" }, 15.0, fg, &t(if playing { "Jeda" } else { "Putar" }), act("putar"), true);
    let length = film.and_then(Film::length);
    let at = held.and_then(|h| length.map(|l| l * h as f64)).unwrap_or_else(|| film.map_or(0.0, Film::at));
    let ms = |s: f64| clock((s * 1000.0) as i64);
    let time = length.map_or(ms(at), |l| format!("{} / {}", ms(at), ms(l)));
    r.cut_right(4.0);
    let style = ui.dim(12.5);
    ui.text(&time, r.cut_right(ui.g.snap(ui.g.width(&time, style))), style.right());
    r.cut_right(12.0);
    r.cut_left(8.0);
    ui.slider(r, length.map_or(0.0, |l| (at / l) as f32), Act::PartSlide("pratinjau", "geser"), length.is_some());
}

impl Preview {
    fn show(&mut self, a: &mut App, path: &str, passive: bool) {
        // Panah di Explorer mengganti isi jendela yang sama.
        if self.window.as_ref().is_none_or(|w| w.passive != passive) {
            self.close(a);
            self.window = Window::new(passive);
        }
        self.serial += 1;
        let Some(w) = &mut self.window else { return };
        let (work, k) = work_area();
        let path = std::path::absolute(path).map_or(path.to_owned(), |p| p.display().to_string());
        (w.work, w.room, w.serial, w.view, w.at, w.hold, w.focus) = (work, room(work, k), self.serial, View::Waiting, (0.0, 0.0), Hold::Nothing, false);
        (w.path, w.dirty) = (path.clone(), w.shown);
        if !cfg!(test) {
            load::start(path, w.room, self.serial, a.link());
        }
    }
    fn close(&mut self, a: &mut App) {
        if self.window.take().is_some() {
            // Sasaran gambar sebesar jendela pratinjau tidak perlu ikut tinggal di memori.
            a.renew_gfx();
        }
    }
    fn passive(&self) -> bool {
        self.window.as_ref().is_some_and(|w| w.passive)
    }
    /// Explorer bisa lambat menjawab, jadi ditanyakan di thread sendiri.
    fn ask(&self, a: &App, follow: bool) {
        let (window, link) = (window::foreground().0 as isize, a.link());
        std::thread::spawn(move || link.send(crate::news::News::Part("pratinjau", Box::new(Selected(explorer::selected(window), follow)))));
    }

    fn loaded(&mut self, a: &mut App, l: Loaded) {
        let Some(w) = self.window.as_mut().filter(|w| w.serial == l.serial) else { return }; // pilihannya sudah berpindah lagi
        w.detail = l.detail;
        w.view = match l.body {
            Body::Card(icon, lines) => View::Card(icon, lines),
            Body::Photo(p) => View::Photo(p),
            Body::Text(laid) => View::Text(TextView::new(laid)),
            Body::Markdown(d) => View::Markdown(d),
            Body::Pdf(ratios, ask) => View::Pdf { ratios, pages: HashMap::new(), asked: HashSet::new(), ask },
            Body::Archive(all, more) => View::Archive(all, more),
            Body::Media { video, icon } => {
                let film = Film::open(&w.path, video.then_some(w.sheet.hwnd), a.link(), "pratinjau", l.serial).ok();
                View::Media { playing: film.is_some(), film, video, icon }
            }
        };
        w.arrange(l.w, l.h);
    }
    fn told(&mut self, a: &App, e: Event) {
        let Some(w) = &mut self.window else { return };
        let room = w.room;
        let View::Media { film, video, playing, .. } = &mut w.view else { return };
        match e {
            Event::Ready => {
                if let (true, Some((vw, vh))) = (*video, film.as_ref().and_then(Film::video_size)) {
                    let (vw, vh) = (vw as f32, vh as f32);
                    let fit = (room.w / vw).min((room.h - BAR) / vh).min(1.0);
                    w.detail = format!("{vw} × {vh}  ·  {}", w.detail);
                    w.arrange(vw * fit, vh * fit + BAR);
                }
            }
            Event::Ended => *playing = false,
            Event::Failed => {
                w.view = View::Waiting;
                self.serial += 1;
                w.serial = self.serial;
                let (path, detail, serial, link) = (w.path.clone(), w.detail.clone(), w.serial, a.link());
                std::thread::spawn(move || {
                    let (body, w, h) = load::failed(&path);
                    link.send(crate::news::News::Part("pratinjau", Box::new(Loaded { serial, body, w, h, detail })));
                });
            }
        }
        if let Some(w) = &mut self.window {
            w.dirty = true;
        }
    }
    fn scroll_by_key(&mut self, a: &mut App, k: VIRTUAL_KEY) {
        let ctrl = window::held(VK_CONTROL);
        let Some(w) = &mut self.window else { return };
        let page = w.port().view.h;
        // Dengan Shift, panahnya memilih teks dan layarnya mengikuti ujung pilihan itu.
        if window::held(VK_SHIFT)
            && let View::Text(v) = &mut w.view
        {
            let rows = (page / (v.stride() / 3.0)) as isize;
            let moved = match k {
                VK_LEFT => v.stretch(if ctrl { Go::WordLeft } else { Go::Left }),
                VK_RIGHT => v.stretch(if ctrl { Go::WordRight } else { Go::Right }),
                VK_HOME => v.stretch(if ctrl { Go::Start } else { Go::Home }),
                VK_END => v.stretch(if ctrl { Go::Finish } else { Go::End }),
                VK_UP => v.stretch_rows(-1),
                VK_DOWN => v.stretch_rows(1),
                VK_PRIOR => v.stretch_rows(-rows),
                VK_NEXT => v.stretch_rows(rows),
                _ => None,
            };
            if let Some((top, bottom)) = moved {
                let (at, tall) = (w.at.0, page);
                w.dirty = true;
                return w.scroll(if top < at { top - at } else if bottom > at + tall { bottom - at - tall } else { 0.0 }, 0.0);
            }
        }
        match k {
            VK_UP => w.scroll(-40.0, 0.0),
            VK_DOWN => w.scroll(40.0, 0.0),
            VK_LEFT => w.scroll(0.0, -40.0),
            VK_RIGHT => w.scroll(0.0, 40.0),
            VK_PRIOR => w.scroll(-page, 0.0),
            VK_NEXT => w.scroll(page, 0.0),
            VK_HOME => w.scroll(-1e9, 0.0),
            VK_END => w.scroll(1e9, 0.0),
            VK_A if ctrl => {
                if let View::Text(v) = &mut w.view {
                    v.all();
                    w.dirty = true;
                }
            }
            VK_C if ctrl => self.copy(a),
            _ => {}
        }
    }
    fn copy(&self, a: &mut App) {
        if let Some(View::Text(v)) = self.window.as_ref().map(|w| &w.view)
            && !v.chosen().is_empty()
        {
            a.copy(v.chosen());
        }
    }
}

impl Part for Preview {
    fn name(&self) -> &'static str {
        "pratinjau"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let Some(w) = &mut self.window else { return };
        w.dirty = true;
        match what {
            "tutup" => self.close(a),
            "rak" => {
                let path = w.path.clone();
                a.shelve(&[path]);
            }
            "buka" => {
                let path = w.path.clone();
                self.close(a);
                apps::open(&path, "");
            }
            "putar" => {
                if let View::Media { film: Some(film), playing, .. } = &mut w.view {
                    *playing = !*playing;
                    if *playing && film.length().is_some_and(|l| film.at() >= l - 0.05) {
                        film.seek(0.0);
                    }
                    film.play(*playing);
                }
            }
            "tautan" => {
                if let View::Markdown(d) = &w.view
                    && let Some(link) = d.links.get(n as usize)
                {
                    apps::open(link, "");
                }
            }
            "salin-kode" => {
                if let View::Markdown(d) = &w.view
                    && a.copy(d.code(n as usize))
                {
                    w.copied = Some((n as usize, now + 1600.0));
                }
            }
            "salin" => self.copy(a),
            _ => {}
        }
    }

    fn raw_key(&mut self, a: &mut App, key: u16, down: bool, now: f64) {
        if !a.set.space_preview {
            return;
        }
        match VIRTUAL_KEY(key) {
            VK_SPACE => {
                let repeat = std::mem::replace(&mut self.space, down) && down;
                if !down || repeat || explorer::modified() || self.typed.is_some_and(|t| now - t < 1000.0) || !explorer::list_focused() {
                    return;
                }
                if self.window.is_some() { self.close(a) } else { self.ask(a, false) }
            }
            k if (VK_PRIOR.0..=VK_DOWN.0).contains(&k.0) => {
                // Explorer memindahkan pilihannya sesaat setelah tombolnya ditekan.
                if !down && self.passive() && explorer::list_focused() {
                    self.follow = Some(now + 60.0);
                }
            }
            VK_ESCAPE if down => {
                if self.passive() {
                    self.close(a);
                }
            }
            VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN => {}
            _ if down => self.typed = Some(now),
            _ => {}
        }
    }

    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        let news = match news.downcast::<Loaded>() {
            Ok(l) => return self.loaded(a, *l),
            Err(news) => news,
        };
        let news = match news.downcast::<Page>() {
            Ok(p) => {
                if let Some(w) = self.window.as_mut().filter(|w| w.serial == p.0)
                    && let View::Pdf { pages, .. } = &mut w.view
                {
                    pages.insert(p.1, p.2);
                    w.dirty = true;
                }
                return;
            }
            Err(news) => news,
        };
        if news.is::<icons::Ready>() {
            if let Some(w) = &mut self.window {
                w.dirty = true;
            }
        } else if let Some(Told(serial, e)) = news.downcast_ref() {
            if self.window.as_ref().is_some_and(|w| w.serial == *serial) {
                self.told(a, *e);
            }
        } else if let Ok(s) = news.downcast::<Selected>() {
            match *s {
                Selected(Some(path), true) if self.window.as_ref().is_some_and(|w| w.passive && w.path != path) => self.show(a, &path, true),
                Selected(Some(path), false) if self.window.is_none() => self.show(a, &path, true),
                _ => {}
            }
        }
    }

    fn step(&mut self, a: &mut App, now: f64) {
        if self.follow.is_some_and(|f| now >= f) {
            self.follow = None;
            self.ask(a, true);
        }
        // Berpindah ke aplikasi lain menutup pratinjau yang dibuka dari Explorer.
        if self.passive() && now - self.checked > 150.0 {
            self.checked = now;
            if !explorer::is_explorer(window::foreground()) && !a.menu_open() {
                return self.close(a);
            }
        }
        let Some(w) = &mut self.window else { return };
        if w.copied.is_some_and(|c| now >= c.1) {
            (w.copied, w.dirty) = (None, true);
        }
        if let View::Media { playing: true, .. } = w.view {
            w.dirty = true;
        }
        if w.dirty && !matches!(w.view, View::Waiting) {
            w.paint(a);
        }
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        let w = self.window.as_ref();
        let playing = w.is_some_and(|w| matches!(w.view, View::Media { playing: true, .. }));
        [self.follow, playing.then_some(now + 200.0), self.passive().then_some(now + 150.0), w.and_then(|w| w.copied.map(|c| c.1))].into_iter().flatten().reduce(f64::min)
    }

    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, _now: f64) -> bool {
        let Some(w) = self.window.as_mut().filter(|w| w.sheet.id() == id) else { return false };
        let k = w.room.k;
        let at = |x: i32, y: i32| (x as f32 / k, y as f32 / k);
        match pane {
            Pane::Move(x, y) => {
                w.sheet.track();
                let m = at(x, y);
                (w.mouse, w.dirty) = (Some(m), true);
                w.drag(m);
            }
            Pane::Leave => (w.mouse, w.dirty) = (None, true),
            Pane::Down(x, y) => w.down(at(x, y)),
            Pane::Double(x, y) => {
                let (m, scroll) = (w.inside(at(x, y)), w.at);
                match &mut w.view {
                    View::Text(v) if at(x, y).1 > HEAD => v.word(m, scroll),
                    _ => w.down(at(x, y)),
                }
                w.dirty = true;
            }
            Pane::Up(x, y) => {
                let m = at(x, y);
                let (pressed, hold) = (w.pressed.take(), std::mem::replace(&mut w.hold, Hold::Nothing));
                w.dirty = true;
                if let (Hold::Seek(v), View::Media { film: Some(film), .. }) = (hold, &w.view)
                    && let Some(l) = film.length()
                {
                    film.seek(l * v as f64);
                }
                let hit = w.hits.iter().rev().find(|h| h.area.has(m)).map(|h| h.act.clone());
                if let (Some(Act::Part(_, what, n)), true) = (pressed.clone(), pressed == hit) {
                    let now = a.now();
                    self.act(a, what, n, now);
                }
            }
            Pane::Right(..) => {
                if let View::Text(v) = &w.view {
                    a.open_menu(vec![Item::new("\u{E8C8}", t("Salin"), ("pratinjau", "salin", 0)).enabled(!v.chosen().is_empty())], window::cursor(), false);
                }
            }
            Pane::Wheel(by) => {
                let by = -by * if let View::Text(v) = &w.view { v.stride() } else { 48.0 };
                if window::held_now(VK_SHIFT) { w.scroll(0.0, by) } else { w.scroll(by, 0.0) }
            }
            Pane::Key(key) => match VIRTUAL_KEY(key) {
                VK_ESCAPE | VK_SPACE => self.close(a),
                key => self.scroll_by_key(a, key),
            },
            Pane::Blur if !w.passive && !a.menu_open() => self.close(a),
            Pane::Close => self.close(a),
            Pane::Paint => w.dirty = w.shown,
            _ => {}
        }
        true
    }
    fn settings_changed(&mut self, a: &mut App, _before: &crate::settings::Settings, _now: f64) {
        if !a.set.space_preview && self.passive() {
            self.close(a);
        }
    }
    fn quit(&mut self, _a: &mut App) {
        self.window = None;
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Alat"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        r.head("Pratinjau berkas");
        r.toggle("Tekan Spasi di File Explorer atau desktop", a.set.space_preview, |s, v| s.space_preview = v);
        r.note("Tekan Spasi pada berkas yang dipilih untuk melihat isinya, dan tekan lagi untuk menutup. Panah berpindah ke berkas lain.");
    }
}

/// Pratinjau berkas karangan di folder sementara.
#[cfg(test)]
pub fn photos(a: &mut App, save: &dyn Fn(&Surface, &str)) {
    let dir = std::env::temp_dir().join(format!("hanzdeck-lihat-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bytes) in samples() {
        let path = dir.join(&name).display().to_string();
        std::fs::write(&path, bytes).unwrap();
        // Dibuka di thread MTA, seperti saat dipakai sungguhan.
        let (work, k) = ((0, 0, 1800, 1100), 1.5);
        let room = room(work, k);
        let opened = std::thread::spawn({
            let path = path.clone();
            move || {
                let _ = unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) };
                let ((body, w, h, detail), pdf) = load::open(&path, room);
                let page = pdf.map(|p| p.0.render(0, ((fit_pdf(w, room) - EDGE * 2.0 - ui::BAR) * room.k).round() as u32).unwrap());
                (body, w, h, detail, page)
            }
        })
        .join()
        .unwrap();
        let (body, w, h, detail, page) = opened;
        icons::sample(&path, 40);
        a.with::<Preview>(|p, a| {
            let mut win = Window::new(true).unwrap();
            (win.path, win.work, win.room, win.serial) = (path.clone(), work, room, 1);
            p.window = Some(win);
            p.loaded(a, Loaded { serial: 1, body, w, h, detail });
            let win = p.window.as_mut().unwrap();
            if let View::Pdf { pages, .. } = &mut win.view {
                pages.extend(page.map(|p| (0, p)));
            }
            if let View::Text(v) = &mut win.view {
                v.all();
            }
            win.paint(a);
            save(win.surface.as_ref().unwrap(), &format!("lihat-{}", name.replace('.', "-")));
            p.window = None;
        });
    }
    std::fs::remove_dir_all(dir).unwrap();
}
#[cfg(test)]
fn fit_pdf(w: f32, room: Room) -> f32 {
    w.max(480.0).min(room.w)
}

#[cfg(test)]
fn samples() -> Vec<(String, Vec<u8>)> {
    use crate::core::zip::tests::plain;
    let px: Vec<u8> = (0..1200 * 800).flat_map(|i| [(i % 1200 / 8) as u8, (i / 1200 / 5) as u8 + 60, 200, 255]).collect();
    let markdown = "# Catatan rapat\n\nRapat **dipindah** ke pukul *10.00* di ruang Melati, lihat [jadwal](https://contoh.id/jadwal) atau pakai `salin --semua`.\n\n## Yang harus dibawa\n\n- Laptop dan pengisi daya\n- Catatan minggu lalu\n  - bagian anggaran\n1. Buka proyektor\n2. Mulai tepat waktu\n\n> Yang terlambat membawa kopi.\n\n```rust\nfn main() {\n    println!(\"Halo\");\n}\n```\n\n| Nama | Tugas |\n|---|---|\n| Rani | Membuka rapat |\n| Budi | Mencatat |\n";
    let code = format!("//! Contoh kode\nuse std::io;\n\nfn main() -> io::Result<()> {{\n{}    Ok(())\n}}\n", (0..60).map(|i| format!("    println!(\"baris ke-{i} yang cukup panjang untuk melewati lebar jendela bila barisnya tidak dibungkus sama sekali\");\n")).collect::<String>());
    vec![
        ("catatan.md".into(), markdown.into()),
        ("kode.rs".into(), code.into()),
        ("surat.txt".into(), "Halo tim,\n\nrapat besok dipindah ke pukul 10.00 di ruang Melati. Tolong bawa catatan minggu lalu ya, dan kabari bila ada yang berhalangan hadir supaya jadwalnya bisa disesuaikan.\n\nSalam,\nRani".into()),
        ("arsip.zip".into(), plain(&[("laporan/akhir.docx", &[1; 5000]), ("laporan/anggaran.xlsx", &[1; 99_000]), ("foto/liburan.jpg", &[1; 1_500_000])])),
        ("foto.png".into(), crate::win::images::png((1200, 800), &px).unwrap()),
        ("program.exe".into(), vec![0; 4096]),
        ("rencana.pdf".into(), crate::win::pdf::tests::sample()),
        ("lagu.mp3".into(), b"bukan lagu sungguhan".to_vec()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jendela_digulir_dan_ditutup() {
        super::super::trial("pratinjau", |a| {
            let file = std::path::Path::new(&a.folder()).join("a.txt").display().to_string();
            std::fs::write(&file, "satu dua tiga\n".repeat(500)).unwrap();
            a.preview(&file);
            a.with::<Preview>(|p, a| {
                let serial = p.window.as_ref().unwrap().serial;
                let ((body, w, h, detail), _) = load::open(&file, p.window.as_ref().unwrap().room);
                p.loaded(a, Loaded { serial: serial + 1, body: Body::Card(None, vec![]), w, h, detail: "salah".into() });
                assert!(matches!(p.window.as_ref().unwrap().view, View::Waiting), "jawaban untuk berkas lain diabaikan");
                p.loaded(a, Loaded { serial, body, w, h, detail });
                p.step(a, 0.0);
                let w = p.window.as_mut().unwrap();
                assert!(w.detail.ends_with("KB") && w.most().0 > 1000.0 && !w.dirty);
                let id = w.sheet.id();
                assert!(p.layer(a, id, Pane::Wheel(-2.0), 0.0) && (p.window.as_ref().unwrap().at.0 - 6.0 * 15.0 * 1.33).abs() < 0.01, "tiga baris sekali putar");
                p.layer(a, id, Pane::Key(VK_END.0), 0.0);
                let w = p.window.as_ref().unwrap();
                assert_eq!(w.at.0, w.most().0);
                let View::Text(v) = &mut p.window.as_mut().unwrap().view else { panic!() };
                v.all();
                assert_eq!(v.chosen().len(), 14 * 500);
                p.act(a, "rak", 0, 0.0);
                assert!(!p.layer(a, id + 1, Pane::Key(VK_ESCAPE.0), 0.0) && p.window.is_some());
                p.layer(a, id, Pane::Key(VK_ESCAPE.0), 0.0);
                assert!(p.window.is_none());
            });
            assert!(std::fs::read_to_string(std::path::Path::new(&a.folder()).join("rak.json")).unwrap().contains("a.txt"));
        });
    }

    #[test]
    fn letak_halaman_pdf() {
        assert_eq!(pdf_tops(&[1.0, 2.0], 100.0), [0.0, 112.0, 332.0]);
        let r = room((0, 0, 1920, 1000), 1.0);
        assert!((r.w - 1497.6).abs() < 0.01 && (r.h - 790.0).abs() < 0.01);
    }

    #[test]
    fn gambar_dipotong_di_bawah_kepala() {
        let mut s = Surface::new(4, 4).unwrap();
        let p = icons::picture(2, 3, [10, 20, 30, 255].repeat(6));
        copy(&mut s, &p, (3, 0), 1);
        let seen: Vec<usize> = s.pixels().chunks(4).enumerate().filter(|p| p.1[0] == 10).map(|p| p.0).collect();
        assert_eq!(seen, [7, 11]);
    }
}
