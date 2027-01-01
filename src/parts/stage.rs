//! Stage Manager: jajaran jendela di tepi kiri atau kanan tiap layar.
use super::{Part, pictures::Pictures, running::Running};
use crate::{
    Act,
    app::{App, Board, Hud, View},
    core::docking::KnownApp,
    geom::{Rect, rect},
    gfx::Txt,
    lang::t,
    motion::{Anim, Ease},
    options::Rows,
    parts::menu::Item,
    settings::{Settings, StageSide},
    theme::{BLACK, WHITE, rgb},
    ui::Ui,
    win::{
        appwindows, icons,
        layer::{Layer, Level},
        window::{self, Monitor, Pane},
    },
};
use std::{any::Any, collections::HashSet};

const CARD: (f32, f32) = (152.0, 96.0);
const GAP: f32 = 26.0;
const SIDE: f32 = 16.0;
const WIDE: f32 = CARD.0 + SIDE + 34.0;
const STEP: f32 = CARD.1 + GAP;
/// Setipis ini tidak terlihat, tetapi Windows tetap mengirim gerakan mouse di atasnya.
const TOUCH: f32 = 1.0 / 255.0;

struct Card {
    hwnd: isize,
    app: KnownApp,
    title: String,
    /// Tinggi dan kepekatannya saat masuk dan keluar, dan besarnya saat disorot.
    grow: Anim,
    alpha: Anim,
    lean: Anim,
    leaving: bool,
}

/// Jajaran di satu layar.
struct Lane {
    layer: Layer,
    board: Board,
    monitor: Monitor,
    cards: Vec<Card>,
    /// 1 berarti menyingkir ke luar tepi.
    hide: Anim,
    scroll: Anim,
    inside: bool,
    /// Mouse-nya baru pergi; jajarannya menutup pada waktu ini.
    leave: Option<f64>,
    full: bool,
    shown: bool,
    visible: HashSet<isize>,
    over: Option<isize>,
    active: isize,
    stale: bool,
}

#[derive(Default)]
pub struct Stage {
    lanes: Vec<Lane>,
    on: bool,
    checked: f64,
    seen: (u64, u64),
    /// Aplikasi yang baru dipakai, dan kapan paling lambat jendela lainnya diperkecil.
    single: Option<(isize, f64)>,
    active: isize,
    waiting: bool,
}

impl Lane {
    fn right(a: &App) -> bool {
        a.set.stage_side == StageSide::Right
    }
    /// Tinggi area kerja, dan daerah jajarannya di tengahnya.
    fn area(&self, a: &App, now: f64) -> (f32, Rect) {
        let tall = (self.monitor.work.3 - self.monitor.work.1) as f32 / self.monitor.dpi;
        let most = tall.min(a.set.stage_count as f32 * STEP);
        let h = self.content(now).min(most);
        (tall, rect(0.0, (tall - h) / 2.0, WIDE, h))
    }
    fn content(&self, now: f64) -> f32 {
        self.cards.iter().map(|c| STEP * c.grow.at(now)).sum()
    }
    /// Kotak kartu ke-`i` sebelum membesar, dalam satuan tanpa skala dari sudut jendelanya.
    fn spot(&self, a: &App, i: usize, now: f64) -> Rect {
        let (_, area) = self.area(a, now);
        let before: f32 = self.cards[..i].iter().map(|c| STEP * c.grow.at(now)).sum();
        let x = if Lane::right(a) { 26.0 } else { 24.0 };
        rect(x, area.y + before + GAP / 2.0 - self.scroll.at(now), CARD.0, CARD.1)
    }
    fn place(&self, a: &App) -> (i32, i32) {
        let (l, t, r, _) = self.monitor.work;
        (if Lane::right(a) { r - (WIDE * self.monitor.dpi).round() as i32 } else { l }, t)
    }
    fn moving(&self, now: f64) -> bool {
        self.stale || self.hide.moving(now) || self.scroll.moving(now) || self.cards.iter().any(|c| c.grow.moving(now) || c.alpha.moving(now) || c.lean.moving(now))
    }

    /// Menyamakan kartunya dengan jendela yang ada; yang baru tumbuh, dan yang ditutup mengecil dulu.
    fn sync(&mut self, a: &App, windows: &[(isize, KnownApp, String)], active: isize, now: f64) {
        let animate = self.shown && self.hide.to() < 1.0 && self.cards.iter().any(|c| !c.leaving);
        let (enter, fold, fade) = (a.ms(240.0), a.ms(220.0), a.ms(160.0));
        for c in &mut self.cards {
            if !c.leaving && !windows.iter().any(|w| w.0 == c.hwnd && w.1 == c.app) {
                c.leaving = true;
                let time = if animate { (fold, fade) } else { (0.0, 0.0) };
                c.grow.go(now, 0.0, time.0, Ease::Smooth);
                c.alpha.go(now, 0.0, time.1, Ease::Smooth);
            }
        }
        let mut next: Vec<Card> = vec![];
        for (hwnd, app, title) in windows {
            match self.cards.iter().position(|c| !c.leaving && c.hwnd == *hwnd) {
                Some(i) => {
                    // Yang sedang menutup tetap di tempatnya, tepat sebelum tetangganya.
                    next.extend(self.cards.extract_if(..i, |c| c.leaving));
                    let at = self.cards.iter().position(|c| !c.leaving && c.hwnd == *hwnd).unwrap_or(0);
                    let mut c = self.cards.remove(at);
                    c.title = title.clone();
                    next.push(c);
                }
                None => {
                    let start = |to: f32| if animate { Anim::from_to(now, 0.0, to, enter) } else { Anim::still(to) };
                    next.push(Card { hwnd: *hwnd, app: app.clone(), title: title.clone(), grow: start(1.0), alpha: start(1.0), lean: Anim::still(0.97), leaving: false });
                }
            }
        }
        next.extend(self.cards.drain(..).filter(|c| c.leaving));
        next.retain(|c| !c.leaving || c.grow.moving(now));
        (self.cards, self.active, self.stale) = (next, active, true);
    }
    fn tuck(&mut self, a: &App, hide: bool, now: f64) {
        let to = if hide { 1.0 } else { 0.0 };
        if self.hide.to() != to {
            self.hide.go(now, to, a.ms(220.0), Ease::Smooth);
            self.stale = true;
        }
    }
    fn covered(&self, a: &App, now: f64) -> bool {
        let (k, (x, y), (_, area)) = (self.monitor.dpi, self.place(a), self.area(a, now));
        let mine = (x, y + (area.y * k) as i32, (WIDE * k) as i32, ((area.h * k) as i32).max(1));
        let Some(r) = a.part::<Running>() else { return false };
        r.apps.iter().flat_map(|x| &x.windows).filter(|w| w.monitor == self.monitor.device && !appwindows::minimized(w.hwnd)).any(|w| {
            let b = appwindows::bounds(w.hwnd);
            b.0 < mine.0 + mine.2 && mine.0 < b.0 + b.2 && b.1 < mine.1 + mine.3 && mine.1 < b.1 + b.3
        })
    }
    /// Jajarannya menyingkir bila ada jendela di tempatnya atau bila selalu disembunyikan, dan kembali saat mouse menyentuh tepi layar.
    fn check(&mut self, a: &App, now: f64) {
        let full = window::fullscreen(&self.monitor).is_some();
        let show = !full && !self.cards.is_empty();
        if (full, show) != (self.full, self.shown) {
            (self.full, self.shown, self.stale) = (full, show, true);
            self.layer.show(show);
        }
        if !full {
            let hide = !self.inside && (a.set.stage_auto_hide || self.covered(a, now));
            self.tuck(a, hide, now);
        }
    }
    /// Jendela yang kartunya baru terlihat dipotret lagi, hanya selama mouse di sini.
    fn renew(&mut self, a: &mut App, now: f64) {
        if !self.inside {
            return;
        }
        let (_, area) = self.area(a, now);
        let view: HashSet<isize> = (0..self.cards.len()).filter(|i| self.spot(a, *i, now).cross(&rect(0.0, area.y - STEP, WIDE, area.h + 2.0 * STEP)).h > 0.0).map(|i| self.cards[i].hwnd).collect();
        for hwnd in view.difference(&self.visible) {
            a.take_picture(*hwnd);
        }
        self.visible = view;
    }

    fn draw(&self, a: &App, ui: &mut Ui, now: f64) {
        let (g, right) = (ui.g, Lane::right(a));
        let (tall, area) = self.area(a, now);
        if self.inside {
            g.fill(rect(0.0, 0.0, WIDE, tall), 0.0, WHITE.fade(TOUCH));
        }
        g.fill(rect(if right { WIDE - 3.0 } else { 0.0 }, 5.0, 3.0, tall - 10.0), 0.0, BLACK.fade(TOUCH));
        let hidden = self.hide.at(now);
        if hidden >= 1.0 {
            return;
        }
        let away = hidden * if right { WIDE } else { -WIDE };
        // Celah antar kartu ikut menangkap mouse supaya jajarannya tidak menutup saat mouse melintas.
        g.clip(area);
        g.fill(area.moved(away, 0.0), 0.0, BLACK.fade(TOUCH));
        for (i, c) in self.cards.iter().enumerate() {
            let spot = self.spot(a, i, now).moved(away, 0.0);
            if spot.bottom() < area.y - 20.0 || spot.y > area.bottom() + 20.0 {
                continue;
            }
            let k = c.lean.at(now) * if c.leaving || c.grow.at(now) < 1.0 { 0.6 + 0.4 * c.grow.at(now) } else { 1.0 };
            g.alpha.set(c.alpha.at(now));
            let r = rect(spot.cx() - CARD.0 * k / 2.0, spot.cy() - CARD.1 * k / 2.0, CARD.0 * k, CARD.1 * k);
            self.card(a, ui, c, r, k);
            g.alpha.set(1.0);
        }
        g.unclip();
    }
    fn card(&self, a: &App, ui: &mut Ui, c: &Card, r: Rect, k: f32) {
        let g = ui.g;
        for i in 0..8 {
            let d = i as f32 * 1.6;
            g.frame(r.inset(-d, -d).moved(0.0, 4.0), 9.0 * k + d, BLACK.fade(0.085 * (1.0 - i as f32 / 8.0)), 1.7);
        }
        g.fill(r, 9.0 * k, ui.th.panel);
        match a.part::<Pictures>().and_then(|p| p.of(c.hwnd)) {
            Some(p) => {
                // Memenuhi kartunya, rata atas.
                let s = (r.w / p.w as f32).max(r.h / p.h as f32);
                let whole = rect(r.cx() - p.w as f32 * s / 2.0, r.y, p.w as f32 * s, p.h as f32 * s);
                g.plate(r, 9.0 * k, Some((&p, whole)), BLACK.fade(0.0), false, false);
            }
            None => {
                // Belum pernah terlihat sejak HanzDeck berjalan, misalnya jendela yang sudah diperkecil sejak awal.
                let style = Txt { size: 12.0 * k, ..ui.dim(12.0) }.wrap().center();
                ui.text(&c.app.name, rect(r.x + 12.0 * k, r.y + 10.0 * k, r.w - 24.0 * k, r.h - 36.0 * k), style);
            }
        }
        let bar = rect(r.x + 2.0 * k, r.bottom() - 25.0 * k, r.w - 4.0 * k, 23.0 * k);
        g.fill(bar, 6.0 * k, rgb(0x0C0E15).fade(0.784));
        ui.text(&c.title, rect(bar.x + 32.0 * k, bar.y, bar.w - 38.0 * k, bar.h), Txt::new(11.0 * k, WHITE));
        let on = c.hwnd == self.active;
        let edge = if on { 2.0 } else { 1.0 };
        g.frame(r.inset(edge / 2.0, edge / 2.0), 9.0 * k, if on { ui.th.accent } else { ui.th.track }, edge);
        let icon = rect(r.x - 6.0 * k, r.bottom() + 12.0 * k - 34.0 * k, 34.0 * k, 34.0 * k);
        if let Some(p) = icons::plain(&a.link(), "jajar", &c.app.target, 68).or_else(|| if c.app.path.is_empty() { None } else { icons::plain(&a.link(), "jajar", &c.app.path, 68) }) {
            g.picture(&p, icons::inside(&p, icon), 0.0);
        }
        if c.leaving || self.hide.to() > 0.0 {
            return;
        }
        ui.hit(r, Act::Part("jajar", "buka", c.hwnd as i64));
        ui.right(r, Act::Part("jajar", "menu", c.hwnd as i64));
        if self.over == Some(c.hwnd) {
            // Gambar jendelanya bisa terang atau gelap, jadi tombolnya membawa latar sendiri.
            let b = rect(r.right() - 30.0 * k, r.y + 6.0 * k, 24.0 * k, 24.0 * k);
            g.fill(b, 8.0 * k, if ui.over(b) { rgb(0xC42B1C) } else { rgb(0x0C0E15).fade(0.843) });
            ui.glyph("\u{E8BB}", b, 9.0 * k, WHITE);
            ui.hit(b, Act::Part("jajar", "tutup", c.hwnd as i64));
        }
    }
    fn view(&self) -> View {
        (self.monitor.dpi, 0.0, 0.0)
    }
    fn paint(&mut self, a: &mut App, now: f64) {
        self.stale = false;
        self.cards.retain(|c| !c.leaving || c.grow.moving(now));
        let k = self.monitor.dpi;
        let (w, h) = ((WIDE * k).round() as i32, self.monitor.work.3 - self.monitor.work.1);
        let Some(s) = self.layer.take(w, h) else { return };
        let (mut board, th, view) = (std::mem::take(&mut self.board), a.th, self.view());
        a.draw_board(&mut board, view, &s, th, |a, ui| self.draw(a, ui, now));
        self.board = board;
        let (x, y) = self.place(a);
        self.layer.present(s, x, y, 1.0);
    }
}

impl Stage {
    fn sync(&mut self, a: &mut App, now: f64) {
        if self.on != a.set.stage_on {
            self.on = a.set.stage_on;
            a.use_running("jajar", self.on, now);
            self.seen = (u64::MAX, u64::MAX);
        }
        let monitors = if self.on { window::monitors() } else { vec![] };
        self.lanes.retain(|l| monitors.iter().any(|m| m.device == l.monitor.device));
        for m in monitors {
            match self.lanes.iter_mut().find(|l| l.monitor.device == m.device) {
                Some(l) => (l.monitor, l.stale) = (m, true),
                None => {
                    if let Some(l) = lane(m) {
                        self.lanes.push(l);
                    }
                }
            }
        }
        self.refresh(a, now);
    }
    fn refresh(&mut self, a: &mut App, now: f64) {
        for l in &mut self.lanes {
            let (windows, active) = windows(a, &l.monitor.device);
            l.sync(a, &windows, active, now);
            l.check(a, now);
            l.renew(a, now);
        }
    }
    /// Satu aplikasi pada satu waktu: jendela aplikasi lain di layar yang sama diperkecil.
    fn others(&self, a: &App, active: isize) {
        let Some(r) = a.part::<Running>() else { return };
        let Some(app) = r.of(active) else { return };
        let device = app.windows.iter().find(|w| w.hwnd == active).map(|w| w.monitor.clone());
        for w in r.apps.iter().filter(|x| x.app != app.app).flat_map(|x| &x.windows) {
            // Yang sengaja dibuat selalu di atas, misalnya video kecil, dibiarkan.
            if Some(&w.monitor) == device.as_ref() && !appwindows::minimized(w.hwnd) && !appwindows::topmost(w.hwnd) {
                appwindows::minimize(w.hwnd);
            }
        }
    }
}

fn lane(monitor: Monitor) -> Option<Lane> {
    Some(Lane {
        layer: Layer::new("Stage Manager", Level::Top, false).ok()?,
        board: Board::default(),
        monitor,
        cards: vec![],
        hide: Anim::still(0.0),
        scroll: Anim::still(0.0),
        inside: false,
        leave: None,
        full: false,
        shown: false,
        visible: HashSet::new(),
        over: None,
        active: 0,
        stale: true,
    })
}

/// Satu kartu per jendela menurut urutan Dock, termasuk yang aktif. Jendela yang tak ditampilkan Dock tetap tersedia.
fn windows(a: &App, device: &str) -> (Vec<(isize, KnownApp, String)>, isize) {
    let Some(r) = a.part::<Running>() else { return (vec![], 0) };
    let all: Vec<_> = r.apps.iter().flat_map(|x| x.windows.iter().filter(|w| w.monitor == device).map(|w| (w.hwnd, x.app.clone(), w.title.clone()))).collect();
    (all, r.active())
}

impl App {
    /// Menutup jendela seperti tombol silangnya. Windows tidak mengizinkan aplikasi biasa memerintah aplikasi yang berjalan
    /// sebagai administrator; pengguna diberi tahu alasannya.
    pub fn close_windows(&mut self, windows: &[isize]) -> bool {
        if cfg!(test) {
            return true;
        }
        let refused = windows.iter().filter(|w| !appwindows::close(**w)).count();
        if refused > 0 {
            let now = self.now();
            self.show_hud(Hud { warn: true, ..Hud::text("\u{E72E}", t("Aplikasi ini berjalan sebagai administrator")) }, now);
        }
        refused == 0
    }
}

impl Part for Stage {
    fn name(&self) -> &'static str {
        "jajar"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let hwnd = n as isize;
        match what {
            "buka" => {
                appwindows::activate(hwnd);
                for l in &mut self.lanes {
                    if std::mem::take(&mut l.inside) {
                        l.visible.clear();
                        l.check(a, now);
                    }
                }
            }
            "tutup" => drop(a.close_windows(&[hwnd])),
            "menu" => {
                let Some(c) = self.lanes.iter().flat_map(|l| &l.cards).find(|c| c.hwnd == hwnd) else { return };
                let call = |what: &'static str| ("jajar", what, n);
                let at = crate::options::SECTIONS.iter().position(|s| s.title == "Stage Manager").unwrap_or(0) as i64;
                let items = vec![Item::title(&c.app.name), Item::new("\u{E737}", &c.title, call("buka")), Item::line(), Item::new("\u{E8BB}", t("Tutup jendela"), call("tutup")), Item::new("\u{E713}", t("Pengaturan Stage Manager"), ("app", "pengaturan", at))];
                a.open_menu(items, window::cursor(), false);
            }
            _ => {}
        }
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(at) = self.lanes.iter().position(|l| l.layer.id() == id) else { return false };
        let mut l = self.lanes.swap_remove(at);
        match pane {
            Pane::Wheel(by) => {
                let most = (l.content(now) - l.area(a, now).1.h).max(0.0);
                let to = (l.scroll.to() - by * STEP).clamp(0.0, most);
                l.scroll.go(now, to, a.ms(260.0), Ease::Smooth);
            }
            Pane::Leave => {
                l.leave = Some(now + 180.0);
                l.board = Board::default();
            }
            pane => {
                if let Pane::Move(..) = pane {
                    l.leave = None;
                    if !l.inside {
                        l.inside = true;
                        l.tuck(a, false, now);
                        l.renew(a, now);
                    }
                }
                let (mut board, view) = (std::mem::take(&mut l.board), l.view());
                a.board_input(&mut board, view, &l.layer, pane);
                l.board = board;
            }
        }
        let m = match pane {
            Pane::Move(x, y) => Some((x as f32 / l.monitor.dpi, y as f32 / l.monitor.dpi)),
            Pane::Leave => None,
            _ => l.over.map(|_| (-1.0, -1.0)),
        };
        if m != Some((-1.0, -1.0)) {
            let over = m.and_then(|m| (0..l.cards.len()).find(|i| !l.cards[*i].leaving && l.spot(a, *i, now).has(m))).map(|i| l.cards[i].hwnd);
            if over != l.over {
                l.over = over;
                let time = a.ms(240.0);
                for c in &mut l.cards {
                    c.lean.go(now, if Some(c.hwnd) == over { 1.03 } else { 0.97 }, time, Ease::Springy);
                }
            }
        }
        l.stale = true;
        self.lanes.push(l);
        true
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if !self.on {
            return;
        }
        let seen = (a.part::<Running>().map_or(0, |r| r.version), a.part::<Pictures>().map_or(0, |p| p.version));
        if seen.0 != self.seen.0 {
            self.refresh(a, now);
            let active = a.part::<Running>().map_or(0, |r| r.active());
            if active != self.active {
                (self.active, self.waiting) = (active, true);
            }
            // Jendela yang baru dibuka sudah aktif sebelum masuk daftar.
            if self.waiting && a.part::<Running>().is_some_and(|r| r.of(active).is_some()) {
                self.waiting = false;
                // Jendela yang sudah mengecil tidak bisa dipotret, jadi gambarnya ditunggu sebentar.
                self.single = a.set.stage_single.then_some((active, now + 300.0));
            }
        } else if seen.1 != self.seen.1 {
            self.lanes.iter_mut().for_each(|l| l.stale = true);
        }
        self.seen = seen;
        if let Some((active, _)) = self.single.filter(|s| now >= s.1) {
            self.single = None;
            if active == self.active && !cfg!(test) {
                self.others(a, active);
            }
        }
        let check = now - self.checked >= 300.0;
        if check {
            self.checked = now;
        }
        let mut lanes = std::mem::take(&mut self.lanes);
        for l in &mut lanes {
            if l.leave.is_some_and(|t| now >= t) {
                l.leave = None;
                l.inside = false;
                l.visible.clear();
                l.stale = true;
                l.check(a, now);
            }
            if check {
                l.check(a, now);
            }
            if l.shown && l.moving(now) {
                l.paint(a, now);
                if l.cards.iter().any(|c| c.leaving && !c.grow.moving(now)) {
                    l.stale = true;
                }
            }
        }
        self.lanes.extend(lanes);
    }
    fn moving(&self, now: f64) -> bool {
        self.lanes.iter().any(|l| l.shown && l.moving(now))
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        self.on.then(|| self.lanes.iter().filter_map(|l| l.leave).chain(self.single.map(|s| s.1)).fold(now + 300.0, f64::min))
    }
    fn display(&mut self, a: &mut App, now: f64) {
        if self.on {
            self.sync(a, now);
        }
    }
    fn heard(&mut self, _a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if news.is::<icons::Ready>() {
            self.lanes.iter_mut().for_each(|l| l.stale = true);
        }
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, now: f64) {
        let look = |s: &Settings| (s.stage_on, s.stage_side, s.stage_count, s.stage_auto_hide, s.dock_items.clone());
        if !cfg!(test) && (self.on != a.set.stage_on || self.on && look(before) != look(&a.set)) {
            self.sync(a, now);
        }
    }
    fn quit(&mut self, a: &mut App) {
        self.lanes.clear();
        if self.on {
            let now = a.now();
            a.use_running("jajar", false, now);
        }
    }
    fn sections(&self) -> &'static [&'static str] {
        &["Stage Manager"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Stage Manager");
        r.toggle("Tampilkan jajaran aplikasi di tepi layar", s.stage_on, |s, v| s.stage_on = v);
        r.note("Gulir untuk melihat semua jendela sesuai urutan Dock. Saat tertutup aplikasi lain, arahkan kursor ke tepi layar untuk membukanya.");
        r.choice("Sisi", &[("Kiri", StageSide::Left), ("Kanan", StageSide::Right)], s.stage_side, |s, v| s.stage_side = v);
        r.choice("Di tampilan desktop", &[("Selalu tampil", false), ("Hanya saat di-hover", true)], s.stage_auto_hide, |s, v| s.stage_auto_hide = v);
        r.note("Hanya saat di-hover: jajarannya sembunyi, lalu muncul ketika kursor diarahkan ke tepi layar.");
        r.range("Jendela yang terlihat", (2, 6, 1), s.stage_count, |v| v.to_string(), |s, v| s.stage_count = v);
        r.toggle("Satu aplikasi pada satu waktu", s.stage_single, |s, v| s.stage_single = v);
        r.note("Jendela aplikasi lain diperkecil saat Anda berpindah. Jendela yang selalu di atas dibiarkan.");
    }
}

#[cfg(test)]
impl Stage {
    /// Jajaran karangan di layar 1080p berskala 150%.
    pub fn photo(a: &mut App, right: bool) -> Option<crate::gfx::Surface> {
        a.set.stage_side = if right { StageSide::Right } else { StageSide::Left };
        let m = Monitor { device: "uji".into(), w: 1920, h: 1080, work: (0, 0, 1920, 1020), dpi: 1.5, ..Default::default() };
        let mut l = lane(m)?;
        let names = [("Peramban", "Jadwal tim - Peramban"), ("Musik", "Lagu Senja"), ("Surel", "Kotak masuk (3)"), ("Terminal", "cargo test")];
        let all: Vec<_> = names.iter().enumerate().map(|(i, (n, title))| (i as isize + 1, KnownApp { name: (*n).into(), target: format!("jajar-{n}"), path: String::new() }, (*title).to_owned())).collect();
        for (n, _) in names {
            icons::sample(&format!("jajar-{n}"), 68);
        }
        a.with::<Pictures>(|p, _| {
            for i in 1..=3u32 {
                let px = (0..320 * 200u32).flat_map(|n| if n / 320 < 18 { [60, 50, 46, 255] } else { [(200 - i * 30) as u8, (225 - n % 320 / 8 - i * 12) as u8, (150 + i * 30) as u8, 255] }).collect();
                p.put(i as isize, icons::picture(320, 200, px));
            }
        });
        l.sync(a, &all, 1, 0.0);
        (l.inside, l.over, l.shown) = (true, Some(2), true);
        l.cards[1].lean = Anim::still(1.03);
        let s = crate::gfx::Surface::new((WIDE * 1.5) as i32, 1020).ok()?;
        let (mut board, th) = (Board::default(), a.th);
        a.draw_board(&mut board, l.view(), &s, th, |a, ui| l.draw(a, ui, 1e6));
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let folder = std::env::temp_dir().join(format!("hanzdeck-jajar-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::create_dir_all(&folder);
        App::quiet(folder).unwrap()
    }
    fn win(hwnd: isize, name: &str) -> (isize, KnownApp, String) {
        (hwnd, KnownApp { name: name.into(), target: name.into(), path: String::new() }, format!("judul {hwnd}"))
    }

    #[test]
    fn kartu_mengikuti_jendelanya() {
        let mut a = app();
        let m = Monitor { device: "uji".into(), w: 1920, h: 1080, work: (0, 0, 1920, 1000), dpi: 1.0, ..Default::default() };
        let mut l = lane(m).unwrap();
        l.sync(&a, &[win(1, "a"), win(2, "b"), win(3, "c")], 1, 0.0);
        l.shown = true;
        assert!(l.cards.iter().all(|c| c.grow.at(0.0) == 1.0), "yang pertama langsung tampil tanpa animasi");
        let names = |l: &Lane| l.cards.iter().map(|c| (c.hwnd, c.leaving)).collect::<Vec<_>>();
        // Yang ditutup mengecil di tempatnya, yang baru tumbuh.
        l.sync(&a, &[win(1, "a"), win(3, "c"), win(4, "d")], 3, 1000.0);
        assert_eq!(names(&l), [(1, false), (2, true), (3, false), (4, false)]);
        assert!(l.cards[3].grow.at(1000.0) == 0.0 && l.cards[1].grow.at(1000.0) == 1.0);
        l.sync(&a, &[win(1, "a"), win(3, "c"), win(4, "d")], 3, 9000.0);
        assert_eq!(names(&l), [(1, false), (3, false), (4, false)]);
        // Nomor jendela yang dipakai ulang aplikasi lain adalah kartu baru.
        l.sync(&a, &[win(1, "z"), win(3, "c"), win(4, "d")], 3, 10_000.0);
        assert_eq!(l.cards.iter().filter(|c| c.hwnd == 1).count(), 2);
        // Urutannya mengikuti Dock.
        l.sync(&a, &[win(4, "d"), win(3, "c"), win(1, "z")], 3, 20_000.0);
        assert_eq!(names(&l), [(4, false), (3, false), (1, false)]);

        // Empat kartu muat; jajarannya di tengah area kerja dan tidak melewati batas pilihannya.
        let (tall, area) = l.area(&a, 99_000.0);
        assert_eq!((tall, area.h), (1000.0, 3.0 * STEP));
        a.set.stage_count = 2;
        assert_eq!(l.area(&a, 99_000.0).1.h, 2.0 * STEP);
        assert!((l.spot(&a, 0, 99_000.0).y - (500.0 - STEP + GAP / 2.0)).abs() < 0.01);
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn sorotan_klik_dan_gulir() {
        let mut a = app();
        let m = Monitor { device: "uji".into(), w: 1920, h: 1080, work: (0, 0, 1920, 1000), dpi: 1.0, ..Default::default() };
        a.with::<Stage>(|s, a| {
            let mut l = lane(m).unwrap();
            l.sync(a, &(1..=8).map(|i| win(i, "a")).collect::<Vec<_>>(), 1, 0.0);
            l.shown = true;
            l.paint(a, 0.0);
            let id = l.layer.id();
            s.lanes.push(l);
            let spot = s.lanes[0].spot(a, 1, 0.0);
            let (x, y) = (spot.cx() as i32, spot.cy() as i32);
            assert!(s.layer(a, id, Pane::Move(x, y), 10.0) && s.lanes[0].over == Some(2) && s.lanes[0].inside);
            assert!(!s.layer(a, id + 1, Pane::Move(x, y), 10.0));
            s.layer(a, id, Pane::Wheel(-1.0), 20.0);
            assert_eq!(s.lanes[0].scroll.to(), STEP);
            s.layer(a, id, Pane::Wheel(-9.0), 20.0);
            assert_eq!(s.lanes[0].scroll.to(), 4.0 * STEP, "berhenti di kartu terakhir");
            s.layer(a, id, Pane::Leave, 30.0);
            assert!(s.lanes[0].leave == Some(210.0) && s.lanes[0].over.is_none());
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
