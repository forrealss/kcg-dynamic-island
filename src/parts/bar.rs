//! Bar tipis di atas layar, di balik notch: satu untuk tiap layar.
use super::{
    Part,
    calls::Calls,
    glass,
    glass::Glass,
    running::Running,
    status::{self, Here, Status, Strip},
};
use crate::{
    app::App,
    core::docking::{Hover, clean_bar, needs_dark_text},
    geom::rect,
    gfx::{Gfx, Picture, Surface},
    motion::{Anim, Ease},
    options::{List, Rows},
    settings::{BarItem, DockMaterial, Settings},
    theme::{Color, Theme, hex},
    win::{
        appbar::AppBar,
        appwindows,
        layer::{Layer, Level},
        live,
        window::{self, Monitor, Pane},
    },
};
use std::sync::Arc;

/// Jarak deretannya dari tepi layar.
const SIDE: f32 = 6.0;

struct View {
    layer: Layer,
    space: AppBar,
    monitor: Monitor,
    /// Tempat yang diberikan Windows, bisa di bawah bar aplikasi lain.
    top: i32,
    left: Strip,
    right: Strip,
    theme: Theme,
    tint: Color,
    glass: Option<Arc<Picture>>,
    full: bool,
    shown: bool,
    maximized: bool,
    hover: Hover,
    /// 1 berarti tersembunyi di atas tepi layar.
    hide: Anim,
    /// Sisi yang sedang diolah mouse-nya: benar untuk kanan.
    side: Option<bool>,
    stale: bool,
}

#[derive(Default)]
pub struct Bar {
    views: Vec<View>,
    on: bool,
    seen: (u64, u64, u64),
    checked: f64,
    edge: f64,
}

/// Warna rata-rata bagian paling atas gambarnya, tempat bar berada.
fn top_color(p: &Picture) -> [f32; 3] {
    let rows = (p.h / 24).max(1) as usize * p.w as usize;
    let mut sum = [0u64; 3];
    for c in p.pixels.chunks_exact(4).take(rows) {
        (0..3).for_each(|i| sum[i] += c[2 - i] as u64);
    }
    sum.map(|s| s as f32 / rows.max(1) as f32 / 255.0)
}

impl View {
    fn new(monitor: Monitor) -> Option<View> {
        let layer = Layer::new("Bar atas KCG Notch", Level::Top, false).ok()?;
        Some(View {
            space: AppBar::new(layer.hwnd),
            layer,
            top: monitor.roof,
            monitor,
            left: Strip::new("bar", false),
            right: Strip::new("bar", false),
            theme: Theme::of(&Settings::default(), false),
            tint: glass::base(false),
            glass: None,
            full: false,
            shown: false,
            maximized: false,
            hover: Hover::default(),
            hide: Anim::still(0.0),
            side: None,
            stale: true,
        })
    }
    fn wide(&self) -> f32 {
        self.monitor.w as f32 / self.monitor.dpi
    }
    fn here(&self, a: &App, right: bool) -> Here {
        let x = if right { self.wide() - SIDE - self.right.width() } else { SIDE };
        Here { monitor: self.monitor.clone(), left: self.monitor.left + (x * self.monitor.dpi).round() as i32, top: self.top, theme: self.theme, bar: a.set.bar_height as f32 }
    }
    /// Warna, kaca, dan isinya, setelah setelan atau wallpapernya berubah.
    fn dress(&mut self, a: &mut App) {
        let s = a.set.clone();
        let light = a.th.light;
        self.tint = match s.bar_color.as_str() {
            "" => glass::base(light),
            "aksen" => hex(&s.accent),
            c => hex(c),
        };
        let wanted = s.bar_material == DockMaterial::Glass;
        // Selama yang baru dihitung, misalnya setelah wallpaper berganti, yang lama tetap dipakai.
        let picture = a.glass(&self.monitor, if wanted { 70 } else { 0 }).or(self.glass.take());
        let behind = picture.as_deref().map_or([0.0; 3], top_color);
        let dark = needs_dark_text([self.tint.r, self.tint.g, self.tint.b], s.bar_opacity, behind);
        self.theme = if dark == light { a.th } else { glass::theme(&s, dark) };
        self.glass = picture.filter(|_| wanted);
        let (left, right) = clean_bar(&s.bar_left, &s.bar_right);
        let tall = s.bar_height as f32;
        (self.left.grid, self.right.grid) = (self.monitor.dpi, self.monitor.dpi);
        self.left.set(left, tall, tall);
        self.right.set(right, tall, tall);
        self.right.signs = s.bar_calls;
        self.left.arrange(a);
        self.arrange_right(a);
        self.stale = true;
    }
    /// Deretan kanan, yang tandanya tidak boleh masuk ke tempat notch.
    fn arrange_right(&mut self, a: &mut App) -> bool {
        self.right.room = self.most(a).1;
        self.right.arrange(a)
    }
    fn locate(&mut self, a: &App, again: bool) {
        // Bila boleh menghilang, jendela maksimal harus bisa memakai tempatnya.
        self.top = if a.set.bar_auto_hide || a.set.bar_hide_maximized {
            self.space.release();
            self.monitor.roof
        } else {
            self.space.reserve(true, &self.monitor, (a.set.bar_height as f32 * self.monitor.dpi).round() as i32, again).1
        };
        self.stale = true;
    }
    fn shared(&self, a: &App) -> bool {
        a.monitor().device == self.monitor.device
    }
    fn check(&mut self, a: &mut App, now: f64) {
        let full = window::fullscreen(&self.monitor).is_some();
        if full == self.full && self.shown != full {
            // Tidak ada yang berubah.
        } else {
            (self.full, self.shown, self.stale) = (full, !full, true);
            self.layer.show(!full);
            a.behind_notch(self.layer.hwnd);
        }
        let active = a.part::<Running>().map_or(0, |r| r.active());
        self.maximized = !a.set.bar_auto_hide && a.set.bar_hide_maximized && active != 0 && appwindows::maximized(active) && appwindows::monitor_of(active) == self.monitor.device;
        self.touch(a, now);
    }
    /// Muncul saat kursor menyentuh tepi atas, dan tetap tampil selama ada panel yang terbuka darinya.
    fn touch(&mut self, a: &mut App, now: f64) {
        let (x, y) = window::cursor();
        let (m, shared) = (&self.monitor, self.shared(a));
        let here = x >= m.left && x < m.left + m.w;
        let hold = a.part::<Calls>().is_some_and(|c| c.notice(now)) || a.flyout_open() || a.menu_open() || a.load_on(&m.device) || a.shade_on(&m.device) || shared && a.keeps_bar(now);
        let distance = if here { (y - m.roof).max(0) as f32 / m.dpi } else { -1.0 };
        let hide = (a.set.bar_auto_hide || self.maximized) && !self.hover.update(now, distance, a.set.bar_height as f32, hold);
        if shared {
            a.tuck_notch(hide && a.set.bar_auto_hide, now);
        }
        let to = if hide { 1.0 } else { 0.0 };
        if to != self.hide.to() {
            self.hide.go(now, to, a.ms(if hide { 180.0 } else { 220.0 }), Ease::Smooth);
            self.stale = true;
        }
    }
    /// Lebar paling besar tiap deretan, supaya tidak masuk ke tempat notch.
    fn most(&self, a: &App) -> (f32, f32) {
        let wide = self.wide();
        if !self.shared(a) {
            return ((wide / 2.0 - SIDE).max(120.0), (wide / 2.0 - SIDE).max(120.0));
        }
        let scale = a.k() / self.monitor.dpi;
        let notch = if a.set.show_music_in_bar && a.set.lyrics_in_bar { crate::app::LYRIC_MOST * scale } else { 400.0 };
        let (side, shift) = ((wide - notch) / 2.0, a.offset(a.set.notch_offset as f32));
        ((side + shift - SIDE).max(120.0), (side - shift - SIDE).max(120.0))
    }
    fn draw(&self, a: &App, g: &Gfx, s: &Surface, now: f64) {
        if g.begin(s).is_err() {
            return;
        }
        let (k, tall) = (self.monitor.dpi, a.set.bar_height as f32);
        let y = -self.hide.at(now) * (tall + 1.0);
        g.alpha.set(1.0);
        g.place(k, 0.0, y * k);
        let whole = rect(0.0, 0.0, self.wide(), tall);
        let screen = rect(0.0, (self.monitor.top - self.top) as f32 / k, self.wide(), self.monitor.h as f32 / k);
        g.plate(whole, 0.0, self.glass.as_deref().map(|p| (p, screen)), self.tint.fade(a.set.bar_opacity as f32 / 100.0), self.theme.light, false);
        let (left, right) = self.most(a);
        g.clip(rect(0.0, 0.0, SIDE + left, tall));
        self.left.paint(a, g, &self.theme, SIDE, 0.0);
        g.unclip();
        g.clip(rect(whole.w - SIDE - right, 0.0, right + SIDE, tall));
        self.right.paint(a, g, &self.theme, whole.w - SIDE - self.right.width(), 0.0);
        g.unclip();
        let _ = g.end();
    }
    fn paint(&mut self, a: &App, now: f64) {
        self.stale = false;
        let (w, h) = (self.monitor.w, (a.set.bar_height as f32 * self.monitor.dpi).round() as i32);
        if let Some(s) = self.layer.take(w, h) {
            self.draw(a, a.gfx(), &s, now);
            self.layer.present(s, self.monitor.left, self.top, 1.0);
        }
    }
    fn input(&mut self, a: &mut App, pane: Pane, now: f64) {
        let k = self.monitor.dpi;
        let at = |x: i32, y: i32| (x as f32 / k, y as f32 / k);
        let (wide, rw) = (self.wide(), self.right.width());
        let point = match pane {
            Pane::Move(x, y) | Pane::Down(x, y) | Pane::Up(x, y) | Pane::Double(x, y) | Pane::Right(x, y) | Pane::Middle(x, y) => Some(at(x, y)),
            Pane::Wheel(_) => {
                let (x, y) = window::cursor();
                Some(at(x - self.monitor.left, y - self.top))
            }
            _ => None,
        };
        if let Pane::Move(..) = pane {
            self.layer.track();
        }
        let start = wide - SIDE - rw;
        let over = point.map(|p| p.0 >= start);
        // Selama ditekan, gerakannya tetap milik sisi tempat tekanannya dimulai.
        let side = match pane {
            Pane::Down(..) | Pane::Double(..) => {
                self.side = over;
                over
            }
            Pane::Up(..) => self.side.take().or(over),
            _ => self.side.or(over),
        };
        for right in [false, true] {
            let here = self.here(a, right);
            let strip = if right { &mut self.right } else { &mut self.left };
            let mine = side == Some(right);
            let p = point.unwrap_or((-1.0, -1.0));
            let at = (p.0 - if right { start } else { SIDE }, p.1);
            let pane = if mine || point.is_none() { pane } else if let Pane::Move(..) = pane { Pane::Leave } else { continue };
            self.stale |= strip.input(a, &here, pane, at, now);
        }
    }
}

impl Bar {
    fn sync(&mut self, a: &mut App, now: f64) {
        if self.on != a.set.bar_on {
            self.on = a.set.bar_on;
            a.use_running("bar", self.on, now);
            a.use_status("bar", self.on);
            if !self.on {
                a.close_shade(false, now);
                a.tuck_notch(false, now);
            }
        }
        let monitors: Vec<Monitor> = if self.on { window::monitors().into_iter().filter(|m| a.set.bar_all_screens || m.primary).collect() } else { vec![] };
        self.views.retain(|v| monitors.iter().any(|m| m.device == v.monitor.device));
        for m in monitors {
            match self.views.iter_mut().find(|v| v.monitor.device == m.device) {
                Some(v) => v.monitor = m,
                None => self.views.extend(View::new(m)),
            }
        }
        if !self.views.iter().any(|v| v.shared(a)) || !a.set.bar_auto_hide {
            a.tuck_notch(false, now);
        }
        for v in &mut self.views {
            v.dress(a);
            v.locate(a, false);
            v.check(a, now);
        }
    }
}

impl Part for Bar {
    fn name(&self) -> &'static str {
        "bar"
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(at) = self.views.iter().position(|v| v.layer.id() == id) else { return false };
        let mut v = self.views.swap_remove(at);
        match pane {
            Pane::Moved => v.locate(a, true),
            pane => v.input(a, pane, now),
        }
        self.views.push(v);
        true
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if !self.on {
            return;
        }
        let seen = (a.part::<Status>().map_or(0, |s| s.version), a.part::<Running>().map_or(0, |r| r.version), a.part::<Glass>().map_or(0, |g| g.version));
        let (glass, fresh) = (seen.2 != self.seen.2, (seen.0, seen.1) != (self.seen.0, self.seen.1));
        self.seen = seen;
        let second = now - self.checked >= 1000.0;
        if second {
            self.checked = now;
        }
        let edge = (a.set.bar_auto_hide || a.set.bar_hide_maximized) && now - self.edge >= 48.0;
        if edge {
            self.edge = now;
        }
        let mut views = std::mem::take(&mut self.views);
        for v in &mut views {
            if glass {
                v.dress(a);
            } else if fresh || second {
                let changed = v.left.arrange(a) | v.arrange_right(a);
                v.stale |= changed;
            }
            if fresh || second {
                v.check(a, now);
            } else if edge {
                v.touch(a, now);
            }
            if v.shown && (v.stale || v.hide.moving(now)) {
                let moving = v.hide.moving(now);
                v.paint(a, now);
                v.stale = moving;
            }
        }
        self.views.extend(views);
    }
    fn moving(&self, now: f64) -> bool {
        self.views.iter().any(|v| v.shown && (v.stale || v.hide.moving(now)))
    }
    fn wake(&self, a: &App, now: f64) -> Option<f64> {
        (self.on && (a.set.bar_auto_hide || a.set.bar_hide_maximized)).then_some(now + 48.0)
    }
    fn display(&mut self, a: &mut App, now: f64) {
        if self.on {
            self.sync(a, now);
        }
    }
    fn explorer(&mut self, a: &mut App, _now: f64) {
        for v in &mut self.views {
            v.space.forget();
            v.locate(a, false);
        }
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, now: f64) {
        if cfg!(test) || !self.on && !a.set.bar_on {
            return;
        }
        let look = |s: &Settings| {
            let bar = (s.bar_on, s.bar_all_screens, s.bar_left.clone(), s.bar_right.clone(), s.bar_height, s.bar_material, s.bar_color.clone(), s.bar_opacity);
            let hide = (s.bar_auto_hide, s.bar_hide_maximized, s.bar_date, s.bar_seconds, (s.bar_battery_percent, s.bar_calls), s.theme, s.accent.clone());
            (bar, hide, s.start_logo, s.start_image.clone(), s.clock, s.language)
        };
        if self.on != a.set.bar_on || look(before) != look(&a.set) {
            self.sync(a, now);
        }
    }
    fn quit(&mut self, a: &mut App) {
        self.views.clear();
        if std::mem::take(&mut self.on) {
            let now = a.now();
            a.use_running("bar", false, now);
            a.use_status("bar", false);
        }
    }
    fn sections(&self) -> &'static [&'static str] {
        &["Bar atas"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Bar atas");
        r.toggle("Tampilkan bar atas", s.bar_on, |s, v| s.bar_on = v);
        r.note("Bar tipis di belakang notch, terpisah dari Dock. Aplikasi yang memakai menu klasik Windows, seperti File dan Edit, menunya ikut tampil di sini.");
        r.toggle("Tampilkan di semua layar", s.bar_all_screens, |s, v| s.bar_all_screens = v);
        r.toggle("Tampilkan bar dan notch saat kursor di tepi atas", s.bar_auto_hide, |s, v| s.bar_auto_hide = v);
        if !s.bar_auto_hide {
            r.toggle("Sembunyikan saat jendela dimaksimalkan", s.bar_hide_maximized, |s, v| s.bar_hide_maximized = v);
        }
        r.head("Tampilan");
        r.range("Tinggi bar", (24, 44, 1), s.bar_height, |v| format!("{v} px"), |s, v| s.bar_height = v);
        let colors = [("Sama dengan notch", ""), ("Gelap", "#121215"), ("Terang", "#FAFAFC"), ("Aksen", "aksen"), ("Biru malam", "#16213A"), ("Anggur", "#3A1626")].map(|(n, c)| (n, c.to_owned()));
        r.choice("Warna", &colors, s.bar_color.clone(), |s, v| s.bar_color = v);
        r.choice("Bahan", &[("Kaca", DockMaterial::Glass), ("Polos", DockMaterial::Flat)], s.bar_material, |s, v| s.bar_material = v);
        r.range("Kepekatan warna", (0, 100, 5), s.bar_opacity, |v| format!("{v}%"), |s, v| s.bar_opacity = v);
        r.toggle("Persentase baterai", s.bar_battery_percent, |s, v| s.bar_battery_percent = v);
        r.toggle("Tanggal di sebelah jam", s.bar_date, |s, v| s.bar_date = v);
        r.toggle("Jam menampilkan detik", s.bar_seconds, |s, v| s.bar_seconds = v);
        if live::ABLE {
            r.toggle("Tanda mic, kamera, dan panggilan", s.bar_calls, |s, v| s.bar_calls = v);
            r.note("Hijau berarti sedang dipakai aplikasi lain. Klik mic untuk mematikannya, telepon untuk mengakhiri panggilan, dan kotak merah untuk berhenti membagikan layar. KCG Notch hanya melihat aplikasi mana yang memakainya, tanpa merekam apa pun.");
        }
        // Isi yang belum dipakai di sisi mana pun bisa ditambahkan ke tiap sisi.
        let free: Vec<BarItem> = BarItem::ALL.iter().copied().filter(|i| !s.bar_left.contains(i) && !s.bar_right.contains(i)).collect();
        for (title, items, list, remove, add) in [
            ("Isi kiri", &s.bar_left, List::BarLeft, (|s, i| _ = s.bar_left.remove(i)) as fn(&mut Settings, usize), (|s, v| s.bar_left.extend(v)) as fn(&mut Settings, Option<BarItem>)),
            ("Isi kanan", &s.bar_right, List::BarRight, |s, i| _ = s.bar_right.remove(i), |s, v| s.bar_right.extend(v)),
        ] {
            r.head(title);
            for (i, item) in items.iter().enumerate() {
                r.listed(&crate::lang::t(status::name(*item)), list, i, remove);
            }
            if !free.is_empty() {
                let options: Vec<(&str, Option<BarItem>)> = std::iter::once(("Pilih", None)).chain(free.iter().map(|i| (status::name(*i), Some(*i)))).collect();
                r.choice("Tambah", &options, None, add);
            }
        }
        r.note("Suhu, GPU, dan kipas hanya tampil bila sensornya bisa dibaca. Banyak laptop tidak membuka putaran kipasnya.");
        r.note("Ikon tersembunyi masih uji coba: membuka panel milik Windows, yang tidak selalu mau tampil saat taskbar disembunyikan.");
    }
}

#[cfg(test)]
impl Bar {
    /// Bar karangan selebar layar 1080p berskala 150%.
    pub fn photo(a: &mut App) -> Option<Surface> {
        let m = Monitor { device: "uji".into(), w: 1920, h: 1080, work: (0, 0, 1920, 1020), dpi: 1.5, ..Default::default() };
        let px = (0..160 * 90u32).flat_map(|i| [(i / 160 * 2 + 60) as u8, (i % 160 / 2 + 30) as u8, (160 - i / 160) as u8, 255]).collect();
        let picture = crate::win::icons::picture(160, 90, px);
        a.with::<Glass>(|g, _| g.sample(&m, 70, picture));
        Bar::photo_on(a, &m)
    }
    /// Menekan ikon ini di sisi kanan bar, lalu memotret panel yang dibukanya.
    pub fn open_panel(a: &mut App, m: &Monitor, item: BarItem, least: f32) -> Surface {
        let mut v = View::new(m.clone()).unwrap();
        v.dress(a);
        let (x, y) = v.right.middle_of(item).unwrap();
        let (x, y) = ((v.wide() - SIDE - v.right.width() + x) as i32, y as i32);
        v.input(a, Pane::Down(x, y), 0.0);
        v.input(a, Pane::Up(x, y), 0.0);
        a.run_soon();
        let s = a.flyout_photo_tall(least).unwrap();
        a.close_flyout(false);
        s
    }
    /// Menu tanda mic, kamera, dan panggilan, dibuka dengan menekan tanda kameranya.
    pub fn calls_photo(a: &mut App) -> Option<Surface> {
        let mut v = View::new(Monitor { device: "uji".into(), w: 1920, h: 1080, work: (0, 0, 1920, 1020), dpi: 1.5, ..Default::default() })?;
        v.dress(a);
        let (x, y) = v.right.sign_at(crate::parts::calls::Sign::Camera)?;
        let (x, y) = (((v.wide() - SIDE - v.right.width() + x) * 1.5) as i32, (y * 1.5) as i32);
        v.input(a, Pane::Down(x, y), 0.0);
        v.input(a, Pane::Up(x, y), 0.0);
        a.run_soon();
        let s = a.flyout_photo();
        a.close_flyout(false);
        s
    }
    /// Deretan kanannya saja, tanpa alas.
    pub fn strip_photo(a: &mut App, tall: f32) -> Surface {
        let mut strip = Strip::new("bar", false);
        strip.set(a.set.bar_right.clone(), tall, tall);
        strip.arrange(a);
        let s = Surface::new(strip.width().ceil() as i32, tall as i32).unwrap();
        let g = a.gfx();
        g.begin(&s).unwrap();
        g.place(1.0, 0.0, 0.0);
        strip.paint(a, g, &a.th, 0.0, 0.0);
        g.end().unwrap();
        s
    }
    pub fn photo_on(a: &mut App, m: &Monitor) -> Option<Surface> {
        let mut v = View::new(m.clone())?;
        v.dress(a);
        let s = Surface::new(m.w, (a.set.bar_height as f32 * m.dpi) as i32).ok()?;
        v.draw(a, a.gfx(), &s, 0.0);
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Page;

    #[test]
    fn tanda_panggilan_bisa_ditekan_dan_tidak_pernah_terpotong() {
        use crate::{parts::calls::Sign, win::live::Ask};
        crate::parts::trial("bar-panggilan", |a| {
            let (to, from) = std::sync::mpsc::channel();
            // Layar kecil dengan semua ikon yang mungkin dipasang.
            a.set.bar_right = vec![BarItem::Weather, BarItem::Cpu, BarItem::Ram, BarItem::Tray, BarItem::Wifi, BarItem::Volume, BarItem::Search, BarItem::Control, BarItem::Clock];
            let mut v = View::new(Monitor { device: "uji".into(), w: 1024, h: 768, work: (0, 0, 1024, 768), dpi: 1.5, ..Default::default() }).unwrap();
            v.dress(a);
            let (plain, room) = (v.right.width(), v.most(a).1);
            assert!(v.right.sign_at(Sign::Mic).is_none());
            a.with::<Calls>(|c, _| {
                c.sample(false);
                c.listen_with(to);
            });
            assert!(v.arrange_right(a) && v.right.width() <= room && plain + 100.0 > room, "{plain} {} {room}", v.right.width());
            assert!(v.right.middle_of(BarItem::Clock).is_some(), "jamnya tetap ada");
            let press = |a: &mut App, v: &mut View, s: Sign| {
                let (x, y) = v.right.sign_at(s).unwrap();
                let (x, y) = (((v.wide() - SIDE - v.right.width() + x) * 1.5) as i32, (y * 1.5) as i32);
                v.input(a, Pane::Down(x, y), 0.0);
                v.input(a, Pane::Up(x, y), 0.0);
                a.run_soon();
            };
            for s in [Sign::Share, Sign::Call, Sign::Mic] {
                press(a, &mut v, s);
                let Ok(Ask::Stop(asked)) = from.try_recv() else { panic!("{s:?} tidak menghentikan apa pun") };
                let want = match s {
                    Sign::Share => matches!(asked, crate::win::live::Stop::Share(_)),
                    Sign::Call => matches!(asked, crate::win::live::Stop::Call(_)),
                    _ => matches!(asked, crate::win::live::Stop::Mic(true)),
                };
                assert!(want, "{s:?}: {asked:?}");
            }
            press(a, &mut v, Sign::Camera);
            assert!(a.flyout_open() && from.try_recv().is_err(), "kamera hanya membuka menunya");
            a.close_flyout(false);
        });
    }

    #[test]
    fn ikon_cari_membuka_spotlight_dan_menariknya_membuka_pusat_kontrol() {
        crate::parts::trial("bar-cari", |a| {
            let mut v = View::new(Monitor { device: "uji".into(), w: 1920, h: 1080, work: (0, 0, 1920, 1080), dpi: 1.0, ..Default::default() }).unwrap();
            v.dress(a);
            let (x, y) = v.right.middle_of(BarItem::Search).unwrap();
            let (x, y) = ((v.wide() - SIDE - v.right.width() + x) as i32, y as i32);
            let open = |a: &App| a.part::<crate::parts::spotlight::Spotlight>().unwrap().is_open();
            for now in [true, false] {
                v.input(a, Pane::Down(x, y), 0.0);
                v.input(a, Pane::Up(x, y), 0.0);
                assert!(open(a) == now && a.shade_page().is_none());
            }
            v.input(a, Pane::Down(x, y), 0.0);
            v.input(a, Pane::Move(x, y + 120), 0.0);
            v.input(a, Pane::Up(x, y + 120), 0.0);
            assert!(!open(a) && a.shade_page() == Some(Page::Control));
        });
    }

    #[test]
    fn warna_teks_mengikuti_latarnya() {
        let plain = |c: u8| Picture { w: 48, h: 48, pixels: [c, c, c, 255].repeat(48 * 48), id: 1 };
        assert!((top_color(&plain(255))[0] - 1.0).abs() < 0.001 && top_color(&plain(0)) == [0.0; 3]);
        let tint = [0.07; 3];
        assert!(needs_dark_text(tint, 20, top_color(&plain(250))) && !needs_dark_text(tint, 80, top_color(&plain(250))));
    }
}
