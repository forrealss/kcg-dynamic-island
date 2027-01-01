//! Lirik di atas desktop yang bisa digeser atau memenuhi layar: hanya hurufnya, atau di atas warna maupun kaca sampul lagu.
//! Bangun hanya saat ada yang bergerak. Juga menyimpan jajaran lirik untuk halaman Musik.
use super::{
    Part,
    hotkeys::combo,
    stack::{Look, Stack},
};
use crate::{
    Act, Page,
    app::{App, Board, View},
    core::lyrics::{Found, Lyrics},
    geom::{Rect, rect},
    gfx::{Gfx, Picture, Txt},
    lang::t,
    motion::{Anim, Ease},
    settings::{HotkeyAction, LyricsBack, LyricsHeader, LyricsInk, Settings},
    theme::{BLACK, Color, Theme, WHITE, hex, rgb},
    ui::Ui,
    win::{
        icons,
        layer::{Layer, Level},
        wallpaper,
        window::{self, Monitor, Pane},
    },
};
use std::{cell::RefCell, sync::Arc};

const HEADER: f32 = 60.0;
const EDGE: f32 = 28.0;
/// Jarak tombol dari tepi bawah di layar penuh, di atas taskbar dan Dock, dan jarak mouse yang memunculkan tombol buka kunci.
const FOOT: f32 = 112.0;
const NEAR: f32 = 130.0;
/// Di layar penuh tombolnya menghilang setelah mouse diam selama ini.
const STILL: f64 = 2500.0;
const HINT: f64 = 4000.0;
/// Tetap tampil sebentar setelah dijeda, supaya tombol putarnya masih bisa ditekan.
const LINGER: f64 = 20_000.0;
const MOST_FPS: f64 = 33.0;
/// Lebar jajarannya di halaman Musik.
const PAGE: f32 = 492.0;
fn page_look(ink: Color, grid: f32) -> Look {
    Look { size: 21.0, before: 1, after: 2, centered: false, hazy: true, shaded: false, ink, lively: window::lively(), grid }
}
/// Letak dan kepekatan pudar di tepi, dipotong supaya semuanya di antara 0 dan 1.
fn within(stops: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let at = |p: f32| {
        let next = stops.iter().position(|s| s.0 >= p);
        match next {
            Some(0) => stops[0].1,
            Some(i) => stops[i - 1].1 + (stops[i].1 - stops[i - 1].1) * (p - stops[i - 1].0) / (stops[i].0 - stops[i - 1].0).max(1e-6),
            None => stops.last().map_or(1.0, |s| s.1),
        }
    };
    let mut all = vec![(0.0, at(0.0))];
    all.extend(stops.iter().filter(|s| s.0 > 0.0 && s.0 < 1.0));
    all.push((1.0, at(1.0)));
    all
}

#[derive(Default)]
pub struct Lyric {
    /// Jajaran untuk halaman Musik di notch.
    page: RefCell<Stack>,
    stack: Stack,
    layer: Option<Layer>,
    board: Board,
    monitor: Monitor,
    full: bool,
    /// Letak jendelanya dalam piksel dan ukurannya tanpa skala.
    at: (i32, i32),
    size: (f32, f32),
    look: String,
    light: bool,
    ground: Color,
    fade: Option<Anim>,
    header: Option<Anim>,
    unlock: Option<Anim>,
    wanted: bool,
    locked: bool,
    offered: bool,
    hint: f64,
    paused: Option<f64>,
    cursor: (i32, i32),
    moved: f64,
    watched: f64,
    /// Kursor dan letak jendela saat mulai diseret.
    drag: Option<((i32, i32), (i32, i32))>,
    glass: Option<(u64, Arc<Picture>)>,
    stale: bool,
    drawn: f64,
}

fn act(what: &'static str) -> Act {
    Act::Part("lirik", what, 0)
}
/// Warna yang cukup kontras di atas latarnya.
fn clear(c: Color, ground: Color, goal: Color, most: f32) -> Color {
    (0..20).map(|i| c.mix(goal, i as f32 * 0.05)).find(|x| x.contrast(ground) >= most).unwrap_or(goal)
}

/// Baris yang dinyanyikan, dan bagiannya yang sudah menyala.
fn singing(a: &App, l: &Lyrics) -> (i64, f32) {
    let at = a.song_at() + a.set.lyrics_offset_ms as i64;
    let Some(i) = l.index(at) else { return (-1, 1.0) };
    let sung = l.sung_for(i);
    let done = if !a.set.lyrics_glow || sung <= 0 { 1.0 } else { ((at - l.lines[i].0) as f32 / sung as f32).clamp(0.0, 1.0) };
    (i as i64, done)
}
/// Bagian baris `index` yang sudah menyala. Lagunya terus berjalan sejak jajarannya disiapkan, jadi saat dilukis ia bisa sudah sampai di
/// baris berikutnya; baris yang masih tampil itu berarti sudah menyala penuh, bukan padam.
fn lit(a: &App, index: i64) -> f32 {
    synced(a).map_or(1.0, |l| match singing(a, l) {
        (i, done) if i == index => done,
        (i, _) => if i > index { 1.0 } else { 0.0 },
    })
}
fn song(a: &App) -> u64 {
    a.track.as_ref().map_or(0, |t| t.key().bytes().fold(7u64, |h, b| h.wrapping_mul(1_099_511_628_211) ^ b as u64))
}
fn synced(a: &App) -> Option<&Lyrics> {
    match &a.lyrics {
        Found::Ready(l) if l.synced => Some(l),
        _ => None,
    }
}

impl App {
    /// Menyiapkan jajaran lirik halaman Musik; dipanggil sebelum notch dilukis.
    pub fn prepare_lyrics(&mut self, zoom: f32, now: f64) {
        if let (Some(l), Some(p)) = (synced(self), self.part::<Lyric>()) {
            let (index, _) = singing(self, l);
            let mut s = p.page.borrow_mut();
            s.dress(page_look(self.th.fg, self.dpi().max(1.0)), PAGE);
            s.update(self.gfx(), l, song(self), index, zoom, cfg!(test) || self.ms(100.0) <= 0.0, now);
        }
    }
}

impl Lyric {
    /// Lirik di halaman Musik; baris yang tidak muat memudar di tepinya.
    pub fn paint_page(&self, a: &App, ui: &mut Ui, area: Rect, now: f64) {
        let Some(l) = synced(a) else { return };
        let s = self.page.borrow();
        let (index, done) = (s.index(), lit(a, s.index()));
        ui.g.mask(area, &[(0.0, 0.0), (0.12, 1.0), (0.76, 1.0), (1.0, 0.0)], |g| s.paint(g, area, done, now));
        if a.track.as_ref().is_some_and(|t| t.can_seek) {
            for (i, r) in s.spots(area, now) {
                if i != index {
                    ui.hit(r.cross(&area), Act::LyricAt(l.lines[i as usize].0));
                }
            }
        }
    }
    /// Halaman Musik perlu digambar lagi: hurufnya sedang menyala atau barisnya bergeser.
    fn page_glows(&self, a: &App, now: f64) -> (bool, bool) {
        if !a.is_open(Page::Music) || a.track.as_ref().is_none_or(|t| !t.playing) {
            return (false, false);
        }
        let Some(l) = synced(a) else { return (false, false) };
        (self.page.borrow().moving(now), singing(a, l).1 < 1.0)
    }

    fn view(&self) -> View {
        (self.monitor.dpi, 0.0, 0.0)
    }
    fn header_shown(&self, a: &App) -> bool {
        // Di layar penuh tombolnya selalu bisa dimunculkan, supaya selalu ada jalan keluar.
        self.full || a.set.lyrics_header != LyricsHeader::Never
    }
    /// Daerah hurufnya, baris tombolnya, dan tombol buka kuncinya.
    fn places(&self, a: &App, g: &Gfx) -> (Rect, Rect, Rect) {
        let (w, h) = self.size;
        let (span, snap) = (self.stack.look().span(), |v: f32| (v * self.monitor.dpi).round_ties_even() / self.monitor.dpi);
        let keys = self.keys(a);
        let wide_of = |text: &str, t: Txt| snap(g.measure(text, t, 10_000.0).0);
        // Ikon 13, jarak 8, tulisannya, lalu pintasannya; jarak 13 di kedua tepi.
        let wide = 47.0 + wide_of(&t("Buka kunci"), Txt::new(13.0, WHITE).bold()) + if keys.is_empty() { 0.0 } else { 9.0 + wide_of(&keys, Txt::new(12.0, WHITE)) };
        let tall = 16.0 + snap(13.0 * 1.33);
        if self.full {
            let bar = rect(w / 2.0 - 310.0, h - FOOT - 14.0 - 52.0, 620.0, 52.0);
            // Di tengah ruang yang tersisa di atas baris tombolnya.
            let words = rect(snap(w * 0.08), 14.0 + snap((bar.y - 8.0 - 14.0 - snap(span)) / 2.0), w * 0.84, span);
            let lift = FOOT + 22.0 + if a.set.lyrics_header == LyricsHeader::Always { 58.0 } else { 0.0 };
            return (words, bar, rect(snap((w - wide) / 2.0), h - lift - tall, wide, tall));
        }
        let top = if self.header_shown(a) { HEADER } else { 0.0 };
        (rect(18.0, 14.0 + top, w - 36.0, h - EDGE - top), rect(18.0, 14.0, w - 36.0, 52.0), rect(w - 24.0 - wide, 22.0, wide, tall))
    }
    fn keys(&self, a: &App) -> String {
        a.set.hotkeys.iter().find(|k| k.action == HotkeyAction::LyricsLock).and_then(combo).map(|c| c.shown()).unwrap_or_default()
    }

    /// Ukuran, latar, dan warna hurufnya menurut pengaturan.
    fn dress(&mut self, a: &App) {
        let s = &a.set;
        let tone = a.cover.as_ref().map(|c| c.1);
        let (w, h) = (self.monitor.w as f32 / self.monitor.dpi, self.monitor.h as f32 / self.monitor.dpi);
        let look = format!(
            "{}|{}|{:?}|{:?}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}|{:?}|{}|{}",
            self.full, self.monitor.device, s.lyrics_back, s.lyrics_ink, s.lyrics_header, s.floating_lyrics_locked, s.lyrics_size, s.lyrics_lines, s.lyrics_width, s.lyrics_centered, s.lyrics_blur, s.lyrics_back_opacity, s.accent, tone.map(|c| (c.r, c.g, c.b)), a.th.light, self.monitor.dpi
        );
        if look == self.look {
            return;
        }
        self.look = look;
        let solid = s.lyrics_back == LyricsBack::Solid;
        let strength = s.lyrics_back_opacity as f32 / 100.0;
        self.light = solid && a.th.light;
        self.ground = match s.lyrics_back {
            LyricsBack::Solid => a.th.surface,
            // Warna lagu yang cukup gelap untuk huruf putih.
            LyricsBack::Song => clear(tone.unwrap_or_else(|| hex(&s.accent)), WHITE, BLACK, 8.5),
            _ => rgb(0x121318),
        };
        let goal = if self.light { BLACK } else { WHITE };
        let ink = match (s.lyrics_ink, tone) {
            (LyricsInk::Accent, _) => clear(hex(&s.accent), self.ground, goal, 8.0),
            (LyricsInk::Cover, Some(c)) => clear(c, self.ground, goal, 8.0),
            _ if self.light => a.th.fg,
            _ => WHITE,
        };
        let before = (s.lyrics_lines as i64 - 1) / 2;
        // Latar yang tipis tidak cukup gelap untuk hurufnya, jadi bayangannya dipakai lagi.
        let shaded = s.lyrics_back == LyricsBack::None || s.lyrics_back == LyricsBack::Song && strength < 0.6;
        let mut look = Look { size: s.lyrics_size as f32, before, after: s.lyrics_lines as i64 - 1 - before, centered: s.lyrics_centered, hazy: s.lyrics_blur, shaded, ink, lively: window::lively(), grid: self.monitor.dpi };
        if self.full {
            look.size *= (w / 960.0).min(h / 540.0).max(1.0);
            let less = (h * 0.7 / look.span()).min(1.0);
            if less < 1.0 {
                look.size = (look.size * less).floor();
            }
            (self.size, self.at) = ((w, h), (self.monitor.left, self.monitor.top));
            self.stack.dress(look, w * 0.84);
        } else {
            let width = s.lyrics_width as f32;
            self.size = (width, (look.span() + EDGE + if s.lyrics_header == LyricsHeader::Never { 0.0 } else { HEADER }).ceil());
            self.stack.dress(look, width - 36.0);
        }
        self.stale = true;
    }
    /// Letak tersimpan bisa berada di monitor yang sudah dilepas, atau jendelanya baru saja membesar.
    fn settle(&mut self, a: &App) {
        let all = window::monitors();
        let Some(main) = all.iter().find(|m| m.primary).or(all.first()).cloned() else { return };
        let (w, h) = ((self.size.0 * main.dpi) as i32, (self.size.1 * main.dpi) as i32);
        let wanted = a.set.floating_lyrics_x.zip(a.set.floating_lyrics_y).map(|(x, y)| ((x * main.dpi as f64) as i32, (y * main.dpi as f64) as i32));
        let middle = |(x, y): (i32, i32)| all.iter().find(|m| x + w / 2 >= m.left && x + w / 2 < m.left + m.w && y + h / 2 >= m.top && y + h / 2 < m.top + m.h);
        if let Some((p, m)) = wanted.and_then(|p| middle(p).map(|m| (p, m.clone()))) {
            self.at = (p.0.clamp(m.left, (m.left + m.w - w).max(m.left)), p.1.clamp(m.top, (m.top + m.h - h).max(m.top)));
            self.monitor = m;
        } else {
            let (l, t, r, b) = main.work;
            (self.at, self.monitor) = ((l + (r - l - w) / 2, (t + 1).max(b - h - (24.0 * main.dpi) as i32)), main);
        }
    }
    /// Layar tempat jendelanya berada, untuk memenuhinya.
    fn screen(&self) -> Option<Monitor> {
        let k = self.monitor.dpi;
        let (x, y) = (self.at.0 + (self.size.0 * k / 2.0) as i32, self.at.1 + (self.size.1 * k / 2.0) as i32);
        let all = window::monitors();
        all.iter().find(|m| x >= m.left && x < m.left + m.w && y >= m.top && y < m.top + m.h).or(all.iter().find(|m| m.primary)).cloned()
    }

    fn sync(&mut self, a: &mut App, now: f64) {
        let s = &a.set;
        let playing = a.track.as_ref().is_some_and(|t| t.playing);
        if playing || a.track.is_none() {
            self.paused = None;
        } else {
            self.paused.get_or_insert(now);
        }
        let lingers = !playing && self.wanted && (self.board.over() || self.paused.is_some_and(|p| now - p < LINGER));
        let show = s.floating_lyrics && a.track.is_some() && synced(a).is_some() && (playing || lingers) && !a.fullscreen();
        if !show {
            return self.reveal(a, false, now);
        }
        if self.layer.is_none() {
            if cfg!(test) {
                return;
            }
            let Ok(layer) = Layer::new("Lirik melayang", Level::Top, false) else { return };
            self.layer = Some(layer);
            (self.full, self.look, self.fade) = (false, String::new(), None);
            self.dress(a);
            self.settle(a);
            self.locked = s.floating_lyrics_locked;
        }
        if self.full != a.set.lyrics_full {
            if a.set.lyrics_full {
                if let Some(m) = self.screen() {
                    self.monitor = m;
                }
                self.full = true;
                self.dress(a);
                if let Some(l) = &self.layer {
                    window::lowest_topmost(l.hwnd);
                }
            } else {
                self.full = false;
                self.dress(a);
                self.settle(a);
                if let Some(l) = &self.layer {
                    l.show(true);
                }
            }
        }
        let size = self.size;
        self.dress(a);
        if size != self.size && !self.full {
            self.settle(a);
        }
        // Setelah dikunci, tombolnya diperlihatkan sebentar supaya jelas di mana membukanya.
        if a.set.floating_lyrics_locked && !self.locked {
            self.hint = now + HINT;
        }
        self.locked = a.set.floating_lyrics_locked;
        self.reveal(a, true, now);
        self.watch(a, now);
    }
    fn reveal(&mut self, a: &App, show: bool, now: f64) {
        if show == self.wanted {
            return;
        }
        self.wanted = show;
        let from = self.fade.map_or(0.0, |f| f.at(now));
        self.fade = Some(Anim::from_to(now, from, if show { 1.0 } else { 0.0 }, a.ms(if show { 320.0 } else { 240.0 })));
        self.stale = true;
        if let (true, Some(l)) = (show, &self.layer) {
            l.show(true);
        }
    }
    /// Menampilkan tombol buka kunci saat mouse di dekatnya. Hanya di atas tombol itu jendelanya berhenti tembus klik.
    fn watch(&mut self, a: &App, now: f64) {
        self.watched = now;
        let cursor = window::cursor();
        if cursor != self.cursor {
            (self.cursor, self.moved) = (cursor, now);
        }
        let k = self.monitor.dpi;
        let m = ((cursor.0 - self.at.0) as f32 / k, (cursor.1 - self.at.1) as f32 / k);
        let (_, bar, button) = self.places(a, a.gfx());
        let whole = rect(0.0, 0.0, self.size.0, self.size.1);
        let near = if self.full { button.inset(-NEAR, -NEAR) } else { whole };
        let offer = self.locked && self.wanted && (now < self.hint || near.has(m));
        if let Some(l) = &self.layer {
            l.click_through(self.locked && !(offer && button.has(m)));
        }
        let go = |x: &mut Option<Anim>, on: bool, time: f64| {
            let mut v = x.unwrap_or(Anim::still(0.0));
            let was = v.to();
            v.go(now, if on { 1.0 } else { 0.0 }, a.ms(time), Ease::Smooth);
            *x = Some(v);
            was != v.to()
        };
        self.offered = offer;
        self.stale |= go(&mut self.unlock, offer, if offer { 140.0 } else { 240.0 });
        // Di layar penuh mouse selalu berada di atasnya, jadi yang dilihat gerakannya.
        let pointed = whole.has(m) && (!self.full || bar.has(m) || now - self.moved < STILL);
        let header = a.set.lyrics_header;
        let show = header == LyricsHeader::Always || (self.full || header == LyricsHeader::Hover) && !self.locked && pointed;
        self.stale |= go(&mut self.header, show, if show { 160.0 } else { 260.0 });
    }

    fn draw(&self, a: &App, ui: &mut Ui, now: f64) {
        let (g, s, full) = (ui.g, &a.set, self.full);
        let whole = rect(0.0, 0.0, self.size.0, self.size.1);
        let (corner, strength) = (if full { 0.0 } else { 26.0 }, s.lyrics_back_opacity as f32 / 100.0);
        if !s.floating_lyrics_locked {
            // Setipis ini tidak terlihat, tetapi tetap bisa diseret dan ditunjuk.
            g.fill(whole, 0.0, BLACK.fade(1.0 / 255.0));
        }
        // Warnanya di dalam bingkai tipisnya, kaca sampulnya sampai ke tepi.
        let edge = if full { 0.0 } else { 1.0 };
        let (inside, round) = (whole.inset(edge, edge), (corner - edge / 2.0).max(0.0));
        if let (LyricsBack::Glass, Some((_, p))) = (s.lyrics_back, &self.glass) {
            let share = g.alpha.get();
            g.alpha.set(share * (0.25 + strength * 0.75).min(1.0));
            g.picture(p, whole, corner);
            g.alpha.set(share);
        }
        if s.lyrics_back != LyricsBack::None && !full {
            g.frame(whole.inset(0.5, 0.5), corner, if self.light { a.th.track } else { WHITE.fade(0.18) }, 1.0);
        }
        match s.lyrics_back {
            LyricsBack::None => {}
            LyricsBack::Glass => g.fill(inside, round, rgb(0x0C0D12).fade((90.0 + 80.0 * strength).floor() / 255.0)),
            LyricsBack::Solid => g.fill(inside, round, self.ground.fade(strength)),
            LyricsBack::Song => g.fade_fill(inside, round, self.ground.fade(strength), self.ground.mix(BLACK, 0.5).fade(strength)),
        }
        let (words, bar, button) = self.places(a, g);
        let done = lit(a, self.stack.index());
        if s.lyrics_lines == 1 {
            g.clip(words);
            self.stack.paint(g, words, done, now);
            g.unclip();
        } else {
            // Baris di tepi memudar, bukan terpotong.
            let (top, low) = self.stack.reach(now);
            let soft = (if full { 60.0f32 } else { 26.0 }).min(self.stack.look().size * 0.8) / self.stack.look().span() * (low - top);
            let stops = [(top, 0.0), (top + soft, 1.0), (low - soft, 1.0), (low, 0.0)].map(|(y, share)| (y / words.h, share));
            g.mask(words, &within(&stops), |g| self.stack.paint(g, words, done, now));
        }
        let shown = self.header.map_or(0.0, |h| h.at(now));
        if self.header_shown(a) && shown > 0.0 {
            g.alpha.set(shown);
            self.bar(a, ui, bar, shown > 0.5);
            g.alpha.set(1.0);
        }
        let offered = self.unlock.map_or(0.0, |u| u.at(now));
        if offered > 0.0 {
            g.alpha.set(offered * if ui.pressed.as_ref() == Some(&act("buka")) && ui.over(button) { 0.7 } else { 1.0 });
            g.fill(button, 10.0, rgb(0x101116).fade(240.0 / 255.0));
            if ui.over(button) {
                g.fill(button, 10.0, ui.th.hover);
            }
            let keys = self.keys(a);
            ui.glyph("\u{E72E}", rect(button.x + 13.0, button.y, 13.0, button.h), 13.0, WHITE);
            let label = t("Buka kunci");
            let style = Txt::new(13.0, WHITE).bold();
            let wide = g.snap(g.measure(&label, style, 10_000.0).0);
            ui.text(&label, rect(button.x + 34.0, button.y, wide + 2.0, button.h), style);
            ui.text(&keys, rect(button.x + 43.0 + wide, button.y, 200.0, button.h), Txt::new(12.0, WHITE.fade(0.65)));
            if self.offered {
                ui.hit(button, act("buka"));
            }
            g.alpha.set(1.0);
        }
    }
    /// Sampul, judul, dan tombolnya.
    fn bar(&self, a: &App, ui: &mut Ui, r: Rect, live: bool) {
        let g = ui.g;
        if a.set.lyrics_back == LyricsBack::None || self.full {
            g.fill(r, 18.0, rgb(0x101116).fade(0.722));
        }
        let fg = ui.th.fg;
        let mut text = rect(r.x + 7.0, r.y, r.w - 13.0, r.h);
        let cover = text.cut_left(38.0).center(38.0, 38.0);
        g.fill(cover, 9.0, WHITE.fade(0.15));
        if let Some((p, _)) = &a.cover {
            g.picture(p, cover, 9.0);
        }
        if !self.locked {
            let playing = a.track.as_ref().is_some_and(|t| t.playing);
            let full = if self.full { ("\u{E923}", "Kembali ke ukuran biasa") } else { ("\u{E740}", "Lirik layar penuh") };
            let play = if playing { ("\u{E769}", "Jeda") } else { ("\u{E768}", "Putar") };
            let keys = [
                ("\u{E8BB}", "Tutup lirik melayang", act("tutup")),
                ("\u{E72E}", "Kunci. Arahkan mouse ke liriknya untuk membuka lagi.", act("kunci")),
                (full.0, full.1, act("penuh")),
                ("\u{E790}", "Ganti latar lirik", act("latar")),
                ("\u{E893}", "Lagu berikutnya", Act::Next),
                (play.0, play.1, Act::Toggle),
                ("\u{E892}", "Lagu sebelumnya", Act::Previous),
            ];
            for (i, (icon, name, act)) in keys.into_iter().enumerate() {
                if i == 4 {
                    text.cut_right(8.0);
                }
                let b = text.cut_right(30.0).center(30.0, 26.0);
                ui.icon_button(b, icon, if i == 5 { 14.0 } else { 11.0 }, fg, &t(name), act, live);
            }
            text.cut_right(10.0);
        }
        text.cut_left(11.0);
        if let Some(t) = &a.track {
            let (title, artist) = (Txt::new(13.5, fg).bold().top(), Txt::new(12.0, fg.fade(0.72)).top());
            let (high, low) = (g.snap(title.tall()), g.snap(artist.tall()));
            let y = r.y + g.snap((r.h - high - low) / 2.0);
            ui.text(&t.title, rect(text.x, y, text.w, high + 1.0), title);
            ui.text(&t.artist, rect(text.x, y + high, text.w, low + 1.0), artist);
        }
    }
    fn theme(&self, a: &App) -> Theme {
        // Di layar penuh tombolnya di atas pil gelap, apa pun latarnya.
        Theme { fg: if self.light && !self.full { a.th.fg } else { WHITE }, ..a.th }
    }

    fn paint(&mut self, a: &mut App, whole: bool, now: f64) {
        let Some(mut layer) = self.layer.take() else { return };
        let k = self.monitor.dpi;
        let (w, h) = ((self.size.0 * k).round() as i32, (self.size.1 * k).round() as i32);
        let opacity = self.fade.map_or(1.0, |f| f.at(now));
        if let (Some(l), true) = (synced(a), self.wanted) {
            let (index, _) = singing(a, l);
            self.stack.update(a.gfx(), l, song(a), index, k, a.ms(100.0) <= 0.0, now);
        }
        let fresh = !layer.holds(w, h);
        if let Some(s) = layer.take(w, h) {
            let (mut board, view, th) = (std::mem::take(&mut self.board), self.view(), self.theme(a));
            if whole || fresh || !self.full {
                a.draw_board(&mut board, view, &s, th, |a, ui| self.draw(a, ui, now));
                layer.present(s, self.at.0, self.at.1, opacity);
            } else {
                // Di layar penuh hanya daerah hurufnya yang dilukis ulang selama menyala.
                let (words, ..) = self.places(a, a.gfx());
                let part = rect((words.x * k).floor(), (words.y * k).floor(), (words.w * k).ceil() + 1.0, (words.h * k).ceil() + 1.0);
                a.draw_board_part(&mut board, view, &s, part, th, |a, ui| self.draw(a, ui, now));
                layer.present_part(s, self.at.0, self.at.1, opacity, part);
            }
            self.board = board;
        }
        self.layer = Some(layer);
        (self.stale, self.drawn) = (false, now);
    }
    /// Sampul yang diburamkan, dibuat di latar sekali untuk tiap lagu.
    fn soften(&mut self, a: &App) {
        let Some((p, _)) = a.cover.as_ref().filter(|_| a.set.lyrics_back == LyricsBack::Glass) else { return };
        if self.glass.as_ref().is_some_and(|g| g.0 == p.id) {
            return;
        }
        // Bagian tengah sampulnya yang dua kali lebih lebar daripada tingginya.
        const SIZE: (u32, u32) = (120, 60);
        let (w, h) = if p.w < p.h * 2 { (p.w, (p.w / 2).max(1)) } else { ((p.h * 2).min(p.w), p.h) };
        let (x, y) = (((p.w - w) / 2) as usize, ((p.h - h) / 2) as usize);
        let part: Vec<u8> = p.pixels.chunks_exact(p.w as usize * 4).skip(y).take(h as usize).flat_map(|row| &row[x * 4..(x + w as usize) * 4]).copied().collect();
        let mut pixels = crate::core::pixels::shrink(&part, (w, h), SIZE);
        wallpaper::soft(&mut pixels, SIZE.0 as usize, SIZE.1 as usize, 13);
        self.glass = Some((p.id, Arc::new(icons::picture(SIZE.0, SIZE.1, pixels))));
        self.stale = true;
    }
}

impl Part for Lyric {
    fn name(&self) -> &'static str {
        "lirik"
    }
    fn act(&mut self, a: &mut App, what: &str, _n: i64, now: f64) {
        match what {
            "latar" => a.change(|s| {
                let at = LyricsBack::ALL.iter().position(|b| *b == s.lyrics_back).unwrap_or(0);
                s.lyrics_back = LyricsBack::ALL[(at + 1) % LyricsBack::ALL.len()];
            }),
            "penuh" => a.change(|s| s.lyrics_full = !s.lyrics_full),
            "kunci" => a.change(|s| s.floating_lyrics_locked = true),
            "buka" => a.change(|s| s.floating_lyrics_locked = false),
            "ganti-kunci" => a.change(|s| s.floating_lyrics_locked = !s.floating_lyrics_locked),
            "tutup" => a.change(|s| s.floating_lyrics = false),
            "ganti" => a.change(|s| s.floating_lyrics = !s.floating_lyrics),
            _ => {}
        }
        self.sync(a, now);
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(layer) = self.layer.take() else { return false };
        if layer.id() != id {
            self.layer = Some(layer);
            return false;
        }
        let view = self.view();
        match pane {
            Pane::Double(x, y) if !self.board.hits_at(view, x, y) => a.order(("lirik", "penuh", 0)),
            Pane::Down(x, y) if !self.full && !self.board.hits_at(view, x, y) => self.drag = Some((window::cursor(), self.at)),
            Pane::Move(..) if self.drag.is_some() => {
                if let Some((from, at)) = self.drag {
                    let c = window::cursor();
                    self.at = (at.0 + c.0 - from.0, at.1 + c.1 - from.1);
                    layer.move_to(self.at.0, self.at.1);
                }
            }
            Pane::Up(..) if self.drag.is_some() => {
                self.drag = None;
                let all = window::monitors();
                let k = all.iter().find(|m| m.primary).map_or(1.0, |m| m.dpi) as f64;
                let (x, y) = (self.at.0 as f64 / k, self.at.1 as f64 / k);
                if let Some(m) = self.screen() {
                    self.monitor = m;
                }
                a.change(|s| (s.floating_lyrics_x, s.floating_lyrics_y) = (Some(x), Some(y)));
            }
            pane => {
                let mut board = std::mem::take(&mut self.board);
                a.board_input(&mut board, view, &layer, pane);
                self.board = board;
            }
        }
        self.layer = Some(layer);
        self.watch(a, now);
        self.stale = true;
        true
    }
    fn step(&mut self, a: &mut App, now: f64) {
        let (moves, glows) = self.page_glows(a, now);
        if moves || glows && now - self.drawn >= MOST_FPS {
            a.refresh();
            self.drawn = now;
        }
        if self.layer.is_none() && !a.set.floating_lyrics {
            return;
        }
        if now - self.watched >= 80.0 {
            self.sync(a, now);
            self.watched = now;
        }
        if self.layer.is_none() {
            return;
        }
        self.soften(a);
        let fading = self.fade.is_some_and(|f| f.moving(now));
        if !self.wanted && !fading {
            (self.layer, self.fade, self.glass, self.stack) = (None, None, None, Stack::default());
            return;
        }
        let parts = [&self.fade, &self.header, &self.unlock].iter().any(|x| x.is_some_and(|x| x.moving(now)));
        let done = synced(a).map_or(1.0, |l| singing(a, l).1);
        let playing = a.track.as_ref().is_some_and(|t| t.playing);
        if self.stale || parts {
            self.paint(a, true, now);
            self.stale = parts;
        } else if self.stack.moving(now) || self.turned(a) || playing && done < 1.0 && now - self.drawn >= MOST_FPS {
            self.paint(a, false, now);
        }
    }
    fn moving(&self, now: f64) -> bool {
        self.layer.is_some() && (self.stale || self.stack.moving(now) || [&self.fade, &self.header, &self.unlock].iter().any(|x| x.is_some_and(|x| x.moving(now)))) || self.page.borrow().moving(now)
    }
    fn wake(&self, a: &App, now: f64) -> Option<f64> {
        let glows = self.page_glows(a, now).1 || self.layer.is_some() && a.track.as_ref().is_some_and(|t| t.playing) && synced(a).is_some_and(|l| singing(a, l).1 < 1.0);
        let next = || {
            let at = a.song_at() + a.set.lyrics_offset_ms as i64;
            synced(a)?.next_at(at).map(|n| now + (n - at).clamp(15, 10_000) as f64)
        };
        let watching = self.layer.is_some().then_some(now + 80.0);
        let waiting = (a.set.floating_lyrics && self.layer.is_none()).then_some(now + 1000.0);
        [glows.then_some(now + MOST_FPS), watching, waiting, next().filter(|_| self.layer.is_some() || a.is_open(Page::Music))].into_iter().flatten().reduce(f64::min)
    }
    fn settings_changed(&mut self, a: &mut App, _before: &Settings, now: f64) {
        if a.set.floating_lyrics || self.layer.is_some() {
            self.sync(a, now);
            self.stale = true;
        }
    }
    fn display(&mut self, a: &mut App, _now: f64) {
        if self.layer.is_some() {
            self.look.clear();
            self.settle(a);
        }
    }
}

impl Lyric {
    /// Barisnya baru saja berganti.
    fn turned(&self, a: &App) -> bool {
        synced(a).is_some_and(|l| self.stack.index() != singing(a, l).0)
    }
}

#[cfg(test)]
impl Lyric {
    /// Lirik melayang dengan lagu karangan, di layar 720p untuk layar penuh.
    pub fn photo(&mut self, a: &mut App, full: bool) -> Option<crate::gfx::Surface> {
        if full {
            a.set.lyrics_full = true;
        }
        self.photo_on(a, true, 1e6)
    }
    /// Seperti yang tampil dengan atau tanpa mouse di atasnya; `later` milidetik setelah barisnya mulai bergeser.
    pub fn photo_on(&mut self, a: &mut App, pointed: bool, later: f64) -> Option<crate::gfx::Surface> {
        self.monitor = Monitor { device: "uji".into(), w: 1280, h: 720, work: (0, 0, 1280, 680), dpi: 1.0, ..Default::default() };
        (self.full, self.look, self.locked) = (a.set.lyrics_full, String::new(), a.set.floating_lyrics_locked);
        let header = a.set.lyrics_header == LyricsHeader::Always || (self.full || a.set.lyrics_header == LyricsHeader::Hover) && !self.locked && pointed;
        let share = |on: bool| Some(Anim::still(if on { 1.0 } else { 0.0 }));
        (self.header, self.unlock) = (share(header), share(self.locked && pointed));
        if later >= 1e6 {
            self.stack = Stack::default();
        }
        self.dress(a);
        self.soften(a);
        let l = synced(a)?.clone();
        let (index, _) = singing(a, &l);
        self.stack.update(a.gfx(), &l, 1, index, 1.0, later >= 1e6, 0.0);
        // Huruf buramnya lama disiapkan di program uji; selama itu lagunya dianggap belum berjalan.
        if let Some(t) = &mut a.track {
            t.at = crate::clock::unix_ms();
        }
        let s = crate::gfx::Surface::new(self.size.0 as i32, self.size.1 as i32).ok()?;
        let (mut board, th) = (Board::default(), self.theme(a));
        a.draw_board(&mut board, self.view(), &s, th, |a, ui| self.draw(a, ui, later));
        Some(s)
    }
}

impl Lyric {
    /// Jendela lirik melayangnya, selama tampil.
    pub fn window(&self) -> Option<isize> {
        self.layer.as_ref().map(Layer::id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warna_huruf_selalu_terbaca() {
        for c in [0x1B6FE0, 0xFFDE00, 0x101010, 0xF0F0F0, 0xC4161C] {
            let deep = clear(rgb(c), WHITE, BLACK, 8.5);
            assert!(deep.contrast(WHITE) >= 8.4, "{c:06X}");
            assert!(clear(rgb(c), deep, WHITE, 8.0).contrast(deep) >= 7.9);
        }
    }

    #[test]
    fn nyala_mengikuti_baris_yang_tampil() {
        crate::parts::trial("lirik-nyala", |a| {
            a.sample();
            a.set.lyrics_glow = true;
            a.lyrics = Lyrics::lrc("[00:10.00]Satu baris lagu\n[00:20.00]Baris kedua lagu\n[00:30.00]Baris ketiga").map_or(Found::Missing, Found::Ready);
            if let Some(t) = &mut a.track {
                (t.playing, t.position) = (false, 20_000);
            }
            assert_eq!(singing(a, synced(a).unwrap()), (1, 0.0), "baris kedua baru mulai");
            assert_eq!([0, 1, 2].map(|i| lit(a, i)), [1.0, 0.0, 0.0], "baris yang masih tampil tidak padam sebelum bergeser");
        });
    }

    #[test]
    fn letak_dan_ukuran_lirik_melayang() {
        let folder = std::env::temp_dir().join(format!("hanzdeck-lirik-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let mut a = App::quiet(folder).unwrap();
        a.with::<Lyric>(|l, a| {
            l.monitor = Monitor { device: "uji".into(), w: 1920, h: 1080, dpi: 1.0, ..Default::default() };
            l.dress(a);
            // Lima baris, tepi atas bawah, dan baris tombolnya.
            let span = l.stack.look().span();
            assert_eq!(l.size, (720.0, (span + EDGE + HEADER).ceil()));
            let (words, bar, _) = l.places(a, a.gfx());
            assert!(words.y == bar.bottom() + 8.0 && words.w == 684.0);
            a.set.lyrics_header = LyricsHeader::Never;
            l.dress(a);
            assert_eq!(l.size.1, (span + EDGE).ceil());
            // Di layar penuh hurufnya membesar sebanding layarnya, dan tetap muat.
            (l.full, a.set.lyrics_lines) = (true, 7);
            l.dress(a);
            assert!(l.size == (1920.0, 1080.0) && l.stack.look().span() <= 1080.0 * 0.7 + 1.0 && l.stack.look().size > 28.0);
            assert!(l.header_shown(a), "selalu ada jalan keluar");
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
