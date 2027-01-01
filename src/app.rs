//! Keadaan aplikasi, lingkaran utama, dan penggambaran notch.
use crate::{
    Act, Clockwork, Daya, Field, FieldId, Page, ScrollId,
    clock::{self, unix_ms},
    core::{lyrics, lyrics::Found, media::Track, notes::{Note, Notes}, prayer, quick, tasks::{Task, Tasks}, timers::{Plan, Timers}, weather, weather::Report},
    field::Go,
    geom::{Rect, rect},
    gfx::{Gfx, Picture, Surface, Txt},
    motion::{Anim, Ease},
    news::{Link, News},
    notch::{Controller, PANEL_WIDTH, scale},
    pages,
    settings::{Look, Place, Settings, Slot, Store},
    theme::{BLUE, Color, RED, Theme},
    ui::{Hit, Scrolled, Ui},
    win::{audio, brightness, media as player, radio, shell, shell::{Choice, Tray}, system::{Reader, Stats}, window::{self, Input, Monitor, Window}},
};
#[cfg(test)]
use crate::core::media;
#[cfg(test)]
use std::path::Path;
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
    time::Instant,
};
use windows::{
    Devices::Radios::RadioKind,
    Win32::{
        Foundation::{HANDLE, HWND},
        System::Threading::{CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer, TIMER_ALL_ACCESS},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

/// Isi panel sedikit dikecilkan, seperti pilihan bawaan versi aslinya.
const COMPACT: f32 = 0.88;
/// Ruang tambahan di bawah dan samping untuk pantulan saat membuka.
const BOUNCE: f32 = 28.0;
const CLOSED_HEIGHT: f32 = 34.0;
const LEAST_WIDTH: f32 = 204.0;
pub const HEADER: f32 = 50.0;
const PEEK: f64 = 5000.0;

pub struct Alert {
    pub icon: &'static str,
    pub title: String,
    pub text: String,
}

pub enum Undo {
    Task(Task),
    Note(Note),
}

/// Penggeser yang sedang dipegang.
struct Drag {
    act: Act,
    area: Rect,
    value: f32,
}

pub struct App {
    g: Gfx,
    win: Window,
    tray: Option<Tray>,
    store: Store,
    pub set: Settings,
    pub th: Theme,
    ctl: Controller,
    pub page: Page,
    start: Instant,
    mon: Monitor,
    hidden: bool,
    surface: Option<Surface>,

    progress: Anim,
    closed_w: Anim,
    open_h: Anim,
    fade: Anim,
    slide: Anim,
    glow: Anim,
    glow_of: Color,
    was_open: bool,
    idle_seen: String,

    mouse: Option<(f32, f32)>,
    pressed: Option<Act>,
    drag: Option<Drag>,
    hits: Vec<Hit>,
    scrolled: Vec<Scrolled>,
    scrolls: HashMap<ScrollId, f32>,
    dirty: bool,
    /// Masih bergerak pada putaran sebelumnya.
    moved: bool,

    pub fields: HashMap<FieldId, Field>,
    pub focus: Option<FieldId>,
    typed: f64,
    previous: HWND,
    note_dirty: Option<f64>,

    news: Receiver<News>,
    link: Link,
    player: Option<Sender<player::Ask>>,
    audio: Option<Sender<audio::Ask>>,
    screen: Option<Sender<Option<u8>>>,

    reader: Reader,
    pub stats: Stats,
    pub track: Option<Track>,
    pub cover: Option<(Picture, Color)>,
    pub lyrics: Found,
    pub volume: Option<f32>,
    pub muted: bool,
    pub brightness: Option<u8>,
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub network: String,
    pub light: bool,
    pub power_menu: bool,
    pub armed: Option<(Daya, f64)>,
    hud: f64,

    pub kind: Clockwork,
    pub timers: Timers,
    pub tasks: Tasks,
    pub editing: Option<u64>,
    pub notes: Notes,
    pub note: u64,
    pub undo: Option<(String, Undo, f64)>,
    pub weather: Option<Report>,
    weather_of: Option<Place>,
    weather_tried: i64,
    pub weather_busy: bool,
    pub city: bool,
    pub cities: Option<Vec<Place>>,
    pub cities_offline: bool,
    city_ask: Option<f64>,
    prayed: i64,
    pub alert: Option<Alert>,
    alert_until: f64,
    alerts: VecDeque<Alert>,
    ticked: f64,
    quit: bool,
}

impl App {
    pub fn new(folder: PathBuf) -> windows::core::Result<App> {
        let mut a = App::quiet(folder)?;
        a.tray = Some(Tray::new(a.win.hwnd));
        a.player = Some(player::start(a.link.clone()));
        a.audio = Some(audio::start(a.link.clone()));
        a.win.show(true);
        Ok(a)
    }

    /// Tanpa ikon tray dan tanpa thread latar, juga untuk memotret tampilan.
    fn quiet(folder: PathBuf) -> windows::core::Result<App> {
        let store = Store(folder);
        let set: Settings = store.load("pengaturan.json");
        let (to, news) = channel();
        let win = Window::new()?;
        let link = Link::new(to, win.hwnd);
        let light = shell::light();
        let (weather_of, weather) = store.load::<Option<(Place, Report)>>("cuaca.json").map_or((None, None), |(p, r)| (Some(p), Some(r)));
        let mut a = App {
            g: Gfx::new()?,
            win,
            tray: None,
            th: Theme::new(set.look == Look::Light || set.look == Look::Windows && light, set.accent),
            ctl: Controller::new(set.by_click),
            page: set.last_page,
            start: Instant::now(),
            mon: window::monitor(),
            hidden: false,
            surface: None,
            progress: Anim::still(0.0),
            closed_w: Anim::still(LEAST_WIDTH),
            open_h: Anim::still(208.0),
            fade: Anim::still(1.0),
            slide: Anim::still(0.0),
            glow: Anim::still(0.0),
            glow_of: crate::theme::BLACK,
            was_open: false,
            idle_seen: String::new(),
            mouse: None,
            pressed: None,
            drag: None,
            hits: vec![],
            scrolled: vec![],
            scrolls: HashMap::new(),
            dirty: true,
            moved: false,
            fields: HashMap::new(),
            focus: None,
            typed: 0.0,
            previous: HWND::default(),
            note_dirty: None,
            news,
            link,
            player: None,
            audio: None,
            screen: None,
            reader: Reader::default(),
            stats: Stats::default(),
            track: None,
            cover: None,
            lyrics: Found::Off,
            volume: None,
            muted: false,
            brightness: None,
            wifi: None,
            bluetooth: None,
            network: String::new(),
            light,
            power_menu: false,
            armed: None,
            hud: f64::MIN,
            kind: Clockwork::Timer,
            timers: store.load("waktu.json"),
            tasks: store.load("tugas.json"),
            editing: None,
            notes: store.load("catatan.json"),
            note: 0,
            undo: None,
            weather: weather.filter(|_| weather_of == set.place),
            weather_of,
            weather_tried: 0,
            weather_busy: false,
            city: false,
            cities: None,
            cities_offline: false,
            city_ask: None,
            prayed: unix_ms() / 1000,
            alert: None,
            alert_until: 0.0,
            alerts: VecDeque::new(),
            ticked: f64::MIN,
            quit: false,
            set,
            store,
        };
        a.timers.pomodoro.prepare(&a.plan());
        if a.timers.pomodoro.clock.active() && !a.timers.timer.active() {
            a.kind = Clockwork::Pomodoro;
        } else if a.timers.stopwatch.running() {
            a.kind = Clockwork::Stopwatch;
        }
        a.stats = a.reader.read(a.stats);
        a.open_h = Anim::still(pages::height(&a));
        Ok(a)
    }

    pub fn pinned(&self) -> bool {
        self.ctl.pinned
    }
    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }
    fn plan(&self) -> Plan {
        Plan { focus: self.set.focus_minutes, short: self.set.short_minutes, long: self.set.long_minutes }
    }
    /// Selisih UTC di kota jadwal salat, dalam detik.
    pub fn place_offset(&self) -> i64 {
        let Some(p) = &self.set.place else { return clock::offset() };
        prayer::fixed_offset(&p.zone).or_else(|| self.weather.as_ref().map(|w| w.offset)).unwrap_or_else(clock::offset)
    }

    // ---------------------------------------------------------------- lingkaran utama

    pub fn run(&mut self) {
        let timer = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.ok();
        while !self.quit {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            while let Some(i) = window::next() {
                self.input(i);
            }
            if self.quit {
                break;
            }
            let now = self.now();
            self.step(now);
            let moving = self.moving(now);
            // Keadaan akhir setelah gerakannya selesai juga harus digambar, supaya jendelanya kembali kecil.
            if (self.dirty || moving || self.moved) && !self.hidden {
                self.dirty = false;
                self.paint();
            }
            self.moved = moving;
            let wait = if moving { 1000.0 / self.fps() - (self.now() - now) } else { self.wake(now) - self.now() };
            self.sleep(timer, wait);
        }
        self.save_note();
        if let Some(s) = &self.screen {
            let _ = s.send(None);
        }
    }

    /// Bergerak secepat layarnya, kecuali saat hemat baterai.
    fn fps(&self) -> f64 {
        if self.stats.saver { 30.0 } else { self.mon.hz as f64 }
    }

    fn sleep(&self, timer: Option<HANDLE>, ms: f64) {
        unsafe {
            if ms <= 0.0 {
                return;
            }
            match timer {
                // Pewaktu biasa hanya tepat sampai 15 ms, terlalu kasar untuk layar 144 Hz.
                Some(t) if ms < 50.0 && SetWaitableTimer(t, &(-(ms * 10_000.0) as i64), 0, None, None, false).is_ok() => {
                    MsgWaitForMultipleObjectsEx(Some(&[t]), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
                _ => {
                    MsgWaitForMultipleObjectsEx(None, ms.ceil().min(60_000.0) as u32, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
        }
    }

    fn moving(&self, now: f64) -> bool {
        [&self.progress, &self.closed_w, &self.open_h, &self.fade, &self.slide, &self.glow].iter().any(|a| a.moving(now))
    }

    /// Kapan paling lambat harus bangun lagi.
    fn wake(&self, now: f64) -> f64 {
        let mut at = self.ticked + 1000.0;
        let mut soon = |t: f64| at = at.min(t);
        if let Some(due) = self.ctl.due() {
            soon(due);
        }
        if let Some(t) = self.note_dirty {
            soon(t);
        }
        if let Some(t) = self.city_ask {
            soon(t);
        }
        if self.alert.is_some() {
            soon(self.alert_until);
        }
        if now < self.hud {
            soon(self.hud);
        }
        if self.ctl.open {
            if self.focus.is_some() {
                soon(now + 530.0 - (now - self.typed) % 530.0);
            }
            if let Some((.., t)) = &self.undo {
                soon(*t);
            }
            match self.page {
                Page::Music if self.track.as_ref().is_some_and(|t| t.playing) => soon(now + 200.0),
                Page::Timer if self.timers.stopwatch.running() && self.kind == Clockwork::Stopwatch => soon(now + 50.0),
                _ => {}
            }
        } else if let (Found::Ready(l), Some(t)) = (&self.lyrics, &self.track)
            && t.playing
            && let Some(next) = l.next_at(t.now(unix_ms()) + self.set.lyrics_offset)
        {
            soon(now + ((next - t.now(unix_ms()) - self.set.lyrics_offset) as f64 / t.rate).max(0.0) + 5.0);
        }
        if let Some(left) = [self.timers.timer.ends, self.timers.pomodoro.clock.ends].into_iter().flatten().map(|e| e - unix_ms()).min() {
            soon(now + (left.rem_euclid(1000) + 2) as f64);
        }
        at.max(now)
    }

    /// Semua yang terjadi karena waktu berjalan.
    fn step(&mut self, now: f64) {
        self.ctl.tick(now);
        if self.note_dirty.is_some_and(|t| now >= t) {
            self.save_note();
        }
        if self.city_ask.is_some_and(|t| now >= t) {
            self.city_ask = None;
            self.find_cities();
        }
        if self.alert.is_some() && now >= self.alert_until {
            // Jangan menghilang selagi dibaca.
            if self.mouse.is_some() { self.alert_until = now + 1500.0 } else { self.next_alert(now) }
        }
        if self.undo.as_ref().is_some_and(|u| now >= u.2) {
            self.undo = None;
            self.dirty = true;
        }
        if self.armed.as_ref().is_some_and(|a| now >= a.1 + 3000.0) {
            self.armed = None;
            self.dirty = true;
        }
        self.ring(now);
        if now - self.ticked >= 1000.0 {
            self.ticked = now;
            self.tick(now);
        }
        if self.ctl.open != self.was_open {
            self.opened(now);
        }
        if self.ctl.open {
            self.dirty |= self.focus.is_some() || self.page == Page::Timer || self.page == Page::Music && self.track.as_ref().is_some_and(|t| t.playing);
        } else {
            self.refresh_idle(now);
        }
        let height = if self.alert.is_some() { 96.0 } else { pages::height(self) };
        if height != self.open_h.to() {
            // Selagi mulai terbuka langsung memakai ukuran akhir, agar hanya ada satu gerakan.
            if self.progress.at(now) < 0.05 { self.open_h = Anim::still(height) } else { self.open_h.go(now, height, 240.0, Ease::Smooth) }
            self.dirty = true;
        }
        self.glows(now);
    }

    fn tick(&mut self, now: f64) {
        // Kabar mouse pergi bisa hilang, misalnya bila tombolnya dilepas di luar notch.
        if self.mouse.is_some() && self.drag.is_none() && self.pressed.is_none() && !self.win.under_mouse() {
            self.leave(now);
        }
        self.stats = self.reader.read(self.stats);
        self.dirty |= self.ctl.open;
        let hide = self.set.hide_fullscreen && window::fullscreen(&self.mon, self.win.hwnd);
        if hide != self.hidden {
            self.hidden = hide;
            if hide {
                self.ctl.close();
                self.surface = None;
            }
            self.win.show(!hide);
            self.dirty = true;
            if !hide && self.alert.is_none() && !self.alerts.is_empty() {
                self.next_alert(now);
            }
        }
        let local = clock::local();
        for t in self.tasks.due(local) {
            self.announce(Alert { icon: "\u{E9D5}", text: t.schedule(local), title: t.title }, now);
            self.store.save("tugas.json", &self.tasks);
        }
        let (from, unix) = (self.prayed, unix_ms() / 1000);
        self.prayed = unix;
        // Lewat dari lima menit, misalnya karena laptop tidur, pengingatnya tidak lagi berguna.
        if let Some(p) = self.set.place.clone().filter(|_| self.set.prayer_alerts && unix - from < 300) {
            let offset = self.place_offset();
            for (i, at, early) in prayer::due(&p, offset, from, unix, self.set.prayer_early) {
                let name = prayer::NAMES[i];
                let title = if early { format!("{} menit lagi {name}", self.set.prayer_early) } else { format!("Waktunya {name}") };
                self.announce(Alert { icon: "\u{E823}", title, text: format!("{}  ·  {}", clock::hm(at + offset), p.name) }, now);
            }
        }
        if self.ctl.open && self.page == Page::Weather || self.weather.is_some() && self.ctl.open && self.page == Page::Home {
            self.ensure_weather(false);
        }
    }

    /// Timer dan Pomodoro yang habis.
    fn ring(&mut self, now: f64) {
        let (unix, plan) = (unix_ms(), self.plan());
        let timer = self.timers.timer.tick(unix);
        let phase = self.timers.pomodoro.tick(&plan, unix);
        if timer {
            self.announce(Alert { icon: "\u{E916}", title: "Waktu habis".into(), text: format!("Timer {} selesai", clock::left(self.timers.timer.length / 1000)) }, now);
        }
        if let Some(p) = phase {
            let next = self.timers.pomodoro;
            self.announce(Alert { icon: "\u{E916}", title: format!("{} selesai", p.name()), text: format!("Sekarang: {}, {}", next.phase.name().to_lowercase(), clock::left(next.clock.length / 1000)) }, now);
        }
        if timer || phase.is_some() {
            self.store.save("waktu.json", &self.timers);
        }
    }

    fn announce(&mut self, a: Alert, now: f64) {
        self.alerts.push_back(a);
        // Selama layar penuh notch-nya tidak terlihat, jadi pengingatnya menunggu.
        if self.alert.is_none() && !self.hidden {
            self.next_alert(now);
        }
    }
    fn next_alert(&mut self, now: f64) {
        self.alert = self.alerts.pop_front();
        self.dirty = true;
        if self.alert.is_some() {
            self.blur(false);
            self.alert_until = now + 8000.0;
            self.ctl.peek(now, 60_000.0);
            self.ctl.hold(true, now);
            shell::ding();
        } else {
            self.ctl.hold(self.focus.is_some(), now);
            if !self.ctl.pinned && self.mouse.is_none() {
                self.ctl.close();
            }
        }
    }

    fn opened(&mut self, now: f64) {
        self.was_open = self.ctl.open;
        let open = self.ctl.open;
        self.progress.go(now, if open { 1.0 } else { 0.0 }, if open { 420.0 } else { 280.0 }, if open { Ease::Springy } else { Ease::Smooth });
        self.dirty = true;
        if open {
            if self.page == Page::Settings {
                self.page = self.set.last_page;
            }
            self.entered(now);
        } else {
            self.blur(true);
            self.left_page();
            self.drag = None;
            self.pressed = None;
            // Waktu halaman ditutup, daftar hasil dan menu tidak perlu menunggu pengguna.
            (self.city, self.cities, self.power_menu, self.armed) = (false, None, false, None);
        }
    }
    fn entered(&mut self, _now: f64) {
        match self.page {
            Page::Control => {
                match &self.screen {
                    Some(s) => drop(s.send(None)),
                    None => self.screen = Some(brightness::start(self.link.clone())),
                }
                radio::run(self.link.clone(), None);
                self.light = shell::light();
            }
            Page::Weather => self.ensure_weather(false),
            Page::Notes => {
                if self.notes.find(self.note).is_none() {
                    self.note = self.notes.items.first().map_or(0, |n| n.id);
                }
                self.load_note();
            }
            _ => {}
        }
    }
    fn left_page(&mut self) {
        if self.page == Page::Notes {
            self.save_note();
            self.notes.tidy();
        }
    }

    // ---------------------------------------------------------------- menggambar

    fn k(&self) -> f32 {
        scale(self.set.scale, self.mon.w as f32 / self.mon.dpi) * self.mon.dpi
    }

    fn paint(&mut self) {
        let now = self.now();
        let (p, k) = (self.progress.at(now), self.k());
        let small = !self.ctl.open && p <= 0.0;
        let (cw, oh) = (self.closed_w.at(now), self.open_h.at(now) * COMPACT);
        let (w, h) = if small {
            (self.closed_w.to().max(cw) + 20.0, CLOSED_HEIGHT)
        } else {
            (PANEL_WIDTH + 40.0, oh.max(self.open_h.to() * COMPACT) + BOUNCE)
        };
        let (pw, ph) = ((w * k).ceil() as i32, (h * k).ceil() as i32);
        if self.surface.as_ref().is_none_or(|s| s.w != pw || s.h != ph) {
            self.surface = None; // yang lama dilepas dulu, supaya tidak ada dua sekaligus
            self.surface = Surface::new(pw, ph).ok();
        }
        let Some(surface) = self.surface.take() else { return };
        let drawn = self.draw(&surface, now, p, k);
        if drawn.is_err() {
            // Sasaran gambarnya hilang, misalnya setelah layar berganti: dibuat ulang.
            if let Ok(g) = Gfx::new() {
                self.g = g;
            }
            self.dirty = true;
        } else {
            self.win.present(&surface, self.mon.left + (self.mon.w - pw) / 2, self.mon.top);
        }
        self.surface = Some(surface);
    }

    fn draw(&mut self, s: &Surface, now: f64, p: f32, k: f32) -> windows::core::Result<()> {
        let g = &self.g;
        g.begin(s)?;
        let (cw, oh, mid) = (self.closed_w.at(now), self.open_h.at(now) * COMPACT, s.w as f32 / 2.0);
        let width = (cw + (PANEL_WIDTH * COMPACT - cw) * p).max(0.0);
        // Tingginya sedikit menyusul lebarnya, jadi notch terasa mengalir turun, bukan sekadar membesar.
        let grow = if p > 0.0 && p < 1.0 { p.powf(1.3) } else { p };
        let height = (CLOSED_HEIGHT + (oh - CLOSED_HEIGHT) * grow).max(0.0);
        let glow = self.glow.at(now);
        g.place(k, mid, 0.0);
        g.notch(rect(-width / 2.0, 0.0, width, height), p, self.th.surface, (glow > 0.0).then(|| self.glow_of.fade(glow)));

        let closed = (1.0 - p * 4.0).clamp(0.0, 1.0);
        if closed > 0.0 {
            g.clip(rect(-width / 2.0, 0.0, width, height));
            g.alpha.set(closed);
            let target = self.closed_w.to();
            self.paint_idle(g, rect(-target / 2.0, 0.0, target, CLOSED_HEIGHT), now);
            g.unclip();
        }
        let shown = ((p - 0.55) / 0.45).clamp(0.0, 1.0);
        let mut out = (vec![], vec![]);
        if shown > 0.0 {
            // Isinya ikut tumbuh dari tepi atas bersama bentuknya.
            let z = k * COMPACT * (0.92 + 0.08 * p.clamp(0.0, 1.0));
            let (ox, tall) = (mid - PANEL_WIDTH / 2.0 * z, self.open_h.to());
            g.place(k, mid, 0.0);
            g.clip(rect(-width / 2.0, 0.0, width, height));
            g.place(z, ox, 0.0);
            g.alpha.set(shown);
            let mouse = self.mouse.filter(|_| self.ctl.open && self.drag.is_none()).map(|(x, y)| ((x - ox) / z, y / z));
            let th = match &self.cover {
                Some((_, c)) if glow > 0.5 => self.th.tinted(*c),
                _ => self.th,
            };
            let mut ui = Ui::new(g, th, mouse, self.pressed.clone(), &self.scrolls);
            if let Some(a) = &self.alert {
                pages::alert(&mut ui, a, rect(0.0, 0.0, PANEL_WIDTH, 96.0));
            } else {
                pages::header(self, &mut ui);
                g.alpha.set(shown * self.fade.at(now));
                g.place(z, ox + self.slide.at(now) * z, 0.0);
                pages::paint(self, &mut ui, rect(0.0, HEADER, PANEL_WIDTH, tall - HEADER));
                if let Some((text, ..)) = &self.undo {
                    pages::undo(&mut ui, text, rect(0.0, tall - 50.0, PANEL_WIDTH, 40.0));
                }
            }
            out = (ui.hits, ui.scrolled);
            g.place(k, mid, 0.0);
            g.unclip();
        }
        g.end()?;
        (self.hits, self.scrolled) = out;
        Ok(())
    }

    /// Skala dan tepi kiri panel, untuk menerjemahkan posisi mouse.
    fn panel(&self) -> (f32, f32) {
        let k = self.k();
        let w = ((PANEL_WIDTH + 40.0) * k).ceil();
        (k * COMPACT, w / 2.0 - PANEL_WIDTH / 2.0 * k * COMPACT)
    }

    // ---------------------------------------------------------------- notch tertutup

    fn slot(&self, s: Slot, local: i64) -> String {
        match s {
            Slot::Empty => String::new(),
            Slot::Clock => clock::hm(local),
            Slot::Date => clock::short_date(local),
            Slot::Battery => self.stats.battery.map_or(String::new(), |b| format!("{b}%")),
            Slot::Cpu => self.stats.cpu.map_or(String::new(), |c| format!("CPU {c}%")),
            Slot::Ram => format!("RAM {}%", self.stats.ram),
            Slot::Tasks => format!("{} tugas", self.tasks.left_today(local)),
        }
    }

    /// Kegiatan di tengah notch: ikon (kosong berarti sampul lagu), teks, dan apakah itu lirik.
    fn activity(&self, now: f64) -> Option<(&'static str, String, bool)> {
        let unix = unix_ms();
        if now < self.hud
            && let Some(v) = self.volume
        {
            return Some(if self.muted { ("\u{E74F}", "Senyap".into(), false) } else { (pages::volume_icon(v), format!("{:.0}%", v * 100.0), false) });
        }
        let music = self.track.as_ref().filter(|t| t.playing);
        let note = if self.cover.is_some() { "" } else { "\u{E8D6}" };
        if let (Some(t), Found::Ready(l)) = (music, &self.lyrics)
            && l.synced
        {
            let line = l.index(t.now(unix) + self.set.lyrics_offset).map_or(t.title.as_str(), |i| if l.lines[i].1.is_empty() { "♪" } else { &l.lines[i].1 });
            return Some((note, line.to_owned(), true));
        }
        if let Some(t) = self.timers.running_text(unix) {
            return Some(("\u{E916}", t, false));
        }
        if let Some(p) = &self.set.place
            && let Some(a) = prayer::around(p, unix / 1000, self.place_offset())
            && a.times[a.next] - unix / 1000 < 900
        {
            return Some(("\u{E823}", format!("{} {}", prayer::NAMES[a.next], clock::left(a.times[a.next] - unix / 1000)), false));
        }
        music.map(|t| (note, t.title.clone(), false))
    }

    /// Menghitung ulang isi dan lebar notch tertutup; digambar lagi hanya bila berubah.
    fn refresh_idle(&mut self, now: f64) {
        let local = clock::local();
        let (left, right, activity) = (self.slot(self.set.left, local), self.slot(self.set.right, local), self.activity(now));
        let seen = format!("{left}|{right}|{activity:?}|{}|{}", self.stats.plugged, self.cover.as_ref().map_or(0, |c| c.0.id));
        if seen == self.idle_seen {
            return;
        }
        self.idle_seen = seen;
        self.dirty = true;
        let t = Txt::new(13.0, self.th.fg).bold();
        let bolt = |s: Slot| if s == Slot::Battery && self.stats.plugged { 16.0 } else { 0.0 };
        let side = |s: &str, slot: Slot| if s.is_empty() { 0.0 } else { self.g.width(s, t) + 14.0 + bolt(slot) };
        let sides = side(&left, self.set.left).max(side(&right, self.set.right));
        let middle = activity.as_ref().map_or(24.0, |(icon, text, sings)| {
            let most = if *sings { (480.0 - 2.0 * sides - 56.0).clamp(150.0, 240.0) } else { 190.0 };
            let text = if *sings { most } else { self.g.width(text, t).min(most) };
            28.0 + if icon.is_empty() { 28.0 } else { 20.0 } + text
        });
        let width = (2.0 * sides + middle).max(LEAST_WIDTH).ceil();
        self.closed_w.go(now, width, 260.0, Ease::Smooth);
    }

    fn paint_idle(&self, g: &Gfx, r: Rect, now: f64) {
        let (local, t, th) = (clock::local(), Txt::new(13.0, self.th.fg).bold(), &self.th);
        let side = |slot: Slot, right: bool| -> f32 {
            let text = self.slot(slot, local);
            if text.is_empty() {
                return 0.0;
            }
            let (battery, w) = (slot == Slot::Battery, g.width(&text, t));
            let bolt = if battery && self.stats.plugged { 16.0 } else { 0.0 };
            let x = if right { r.right() - 14.0 - w } else { r.x + 14.0 + bolt };
            if bolt > 0.0 {
                g.text("\u{E945}", rect(x - 16.0, r.y, 14.0, r.h), Txt::icon(11.0, th.accent_text));
            }
            g.text(&text, rect(x, r.y, w + 2.0, r.h), if battery && self.stats.low() { Txt { color: RED, ..t } } else { t });
            w + 14.0 + bolt
        };
        let sides = side(self.set.left, false).max(side(self.set.right, true));
        let Some((icon, text, sings)) = self.activity(now) else { return };
        let mut mid = rect(r.x + sides + 14.0, r.y, (r.w - 2.0 * sides - 28.0).max(0.0), r.h);
        let lead = if icon.is_empty() { 28.0 } else { 20.0 };
        let wide = if sings { mid.w - lead } else { g.width(&text, t).min(mid.w - lead) };
        mid.x = mid.cx() - (wide + lead) / 2.0;
        if let (true, Some((pic, _))) = (icon.is_empty(), &self.cover) {
            g.picture(pic, rect(mid.x, r.cy() - 10.0, 20.0, 20.0), 5.0);
        } else {
            g.text(icon, rect(mid.x, r.y + 1.0, 14.0, r.h), Txt::icon(13.0, th.fg));
        }
        g.text(&text, rect(mid.x + lead, r.y, wide + 1.0, r.h), if sings { t.center() } else { t });
    }

    /// Selama liriknya tampil, latar notch mengikuti warna sampul lagunya.
    fn glows(&mut self, now: f64) {
        let open = self.ctl.open && self.page == Page::Music && self.alert.is_none() && self.track.is_some();
        let sings = !self.ctl.open && self.track.as_ref().is_some_and(|t| t.playing) && matches!(&self.lyrics, Found::Ready(l) if l.synced) && now >= self.hud;
        let want = if (open || sings) && self.cover.is_some() { 1.0 } else { 0.0 };
        if let (true, Some((_, c))) = (want > 0.0, &self.cover) {
            self.glow_of = self.th.glow(*c);
        }
        if want != self.glow.to() {
            self.glow.go(now, want, 420.0, Ease::Smooth);
            self.dirty = true;
        }
    }

    // ---------------------------------------------------------------- masukan

    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        let (z, ox) = self.panel();
        ((x - ox) / z, y / z)
    }
    fn hit(&self, m: (f32, f32)) -> Option<Hit> {
        self.hits.iter().rev().find(|h| h.area.has(m)).cloned()
    }

    fn input(&mut self, i: Input) {
        let now = self.now();
        match i {
            Input::Move(x, y) => {
                let (x, y) = (x as f32, y as f32);
                if self.mouse.is_none() {
                    // Selama tombolnya ditekan, gerakan di luar notch juga dikabarkan.
                    if !self.win.under_mouse() {
                        return;
                    }
                    self.ctl.entered(now);
                }
                self.win.track(true);
                self.mouse = Some((x, y));
                self.dirty |= self.ctl.open;
                let m = self.at(x, y);
                if let Some(d) = &mut self.drag {
                    d.value = Ui::slide_at(d.area, m.0);
                    self.slid();
                } else if let (Some(Act::Focus(id)), true) = (self.pressed.clone(), self.focus.is_some()) {
                    self.point(id, m, true);
                }
            }
            Input::Leave => self.leave(now),
            Input::Down(x, y) => {
                let m = self.at(x as f32, y as f32);
                let hit = self.hit(m).filter(|_| self.ctl.open);
                self.pressed = hit.as_ref().map(|h| h.act.clone());
                self.dirty = true;
                let Some(h) = hit else {
                    self.blur(true);
                    return;
                };
                match h.act {
                    Act::Volume | Act::Brightness | Act::Seek => {
                        self.drag = Some(Drag { value: Ui::slide_at(h.area, m.0), area: h.area, act: h.act });
                        self.slid();
                    }
                    Act::Focus(id) => {
                        self.focus_on(id);
                        self.point(id, m, window::held(VK_SHIFT));
                    }
                    _ => {}
                }
            }
            Input::Up(x, y) => {
                self.dirty = true;
                let pressed = self.pressed.take();
                if let Some(d) = self.drag.take() {
                    if d.act == Act::Seek
                        && let Some(t) = &mut self.track
                    {
                        (t.position, t.at) = ((d.value as f64 * t.length as f64) as i64, unix_ms());
                        let to = t.position;
                        self.play(player::Ask::Seek(to));
                    }
                    return;
                }
                let hit = self.hit(self.at(x as f32, y as f32)).filter(|_| self.ctl.open);
                match (pressed, hit) {
                    (Some(a), Some(h)) if h.act == a => self.act(a),
                    (None, _) => self.ctl.clicked(now),
                    _ => {}
                }
            }
            Input::Wheel(by) => self.wheel(by),
            Input::Key(k) => self.key(VIRTUAL_KEY(k)),
            Input::Char(c) => self.char(c),
            Input::Blur => self.blur(false),
            Input::Display => {
                self.mon = window::monitor();
                self.surface = None;
                self.dirty = true;
                if let Some(t) = &self.tray {
                    t.again();
                }
            }
            Input::News => {
                while let Ok(n) = self.news.try_recv() {
                    self.heard(n, now);
                }
            }
            Input::Tray(WM_LBUTTONUP) | Input::Show => self.ctl.peek(now, PEEK),
            Input::Tray(WM_RBUTTONUP) => match self.tray.as_ref().and_then(Tray::menu) {
                Some(Choice::Open) => self.ctl.peek(now, PEEK),
                Some(Choice::Settings) => {
                    self.ctl.peek(now, PEEK * 2.0);
                    self.step(now);
                    self.go(Page::Settings);
                }
                Some(Choice::Startup) => shell::set_starts(!shell::starts()),
                Some(Choice::Exit) => self.quit = true,
                None => {}
            },
            Input::Tray(_) => {}
            Input::Quit => self.quit = true,
        }
    }

    fn leave(&mut self, now: f64) {
        self.win.track(false);
        if self.mouse.take().is_some() {
            self.ctl.left(now);
            self.dirty |= self.ctl.open;
        }
    }

    fn wheel(&mut self, by: f32) {
        let Some((x, y)) = self.mouse.filter(|_| self.ctl.open) else { return };
        let m = self.at(x, y);
        if let Some(s) = self.scrolled.iter().rev().find(|s| s.area.has(m)) {
            let at = self.scrolls.entry(s.id).or_default();
            *at = (*at - by * 48.0).clamp(0.0, s.most);
            self.dirty = true;
            return;
        }
        match self.hit(m).map(|h| h.act) {
            Some(Act::Volume) => self.set_volume(self.volume.unwrap_or(0.0) + by * 0.02),
            Some(Act::Brightness) => self.set_brightness(self.brightness.unwrap_or(0) as f32 / 100.0 + by * 0.02),
            Some(Act::Focus(FieldId::Note)) => {
                if let Some(f) = self.fields.get_mut(&FieldId::Note) {
                    let most = self.g.measure(&f.text, note_text(), pages::NOTE.w - 26.0).1 - pages::NOTE.h + 18.0;
                    f.shift = (f.shift - by * 48.0).clamp(0.0, most.max(0.0));
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }

    fn slid(&mut self) {
        let Some(d) = &self.drag else { return };
        let v = d.value;
        match d.act {
            Act::Volume => self.set_volume(v),
            Act::Brightness => self.set_brightness(v),
            _ => {}
        }
        self.dirty = true;
    }
    /// Posisi lagu yang ditampilkan, mengikuti penggeser selama dipegang.
    pub fn song_at(&self) -> i64 {
        let Some(t) = &self.track else { return 0 };
        match &self.drag {
            Some(d) if d.act == Act::Seek => (d.value as f64 * t.length as f64) as i64,
            _ => t.now(unix_ms()),
        }
    }
    fn set_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        self.volume = Some(v);
        self.dirty = true;
        if let Some(a) = &self.audio {
            let _ = a.send(audio::Ask::Level(v));
        }
    }
    fn set_brightness(&mut self, v: f32) {
        let v = (v.clamp(0.0, 1.0) * 100.0).round() as u8;
        self.dirty = true;
        if self.brightness.replace(v) != Some(v)
            && let Some(s) = &self.screen
        {
            let _ = s.send(Some(v));
        }
    }
    fn play(&self, a: player::Ask) {
        if let Some(p) = &self.player {
            let _ = p.send(a);
        }
    }

    // ---------------------------------------------------------------- mengetik

    fn lines(id: FieldId) -> bool {
        id == FieldId::Note
    }
    fn layout(&self, id: FieldId) -> Option<windows::Win32::Graphics::DirectWrite::IDWriteTextLayout> {
        let f = self.fields.get(&id)?;
        self.g.layout(&f.text, &note_text(), if App::lines(id) { pages::NOTE.w - 26.0 } else { 100_000.0 }, 100_000.0).ok()
    }
    fn room(id: FieldId) -> Rect {
        match id {
            FieldId::Note => pages::NOTE.inset(13.0, 9.0),
            FieldId::Task => pages::TASK.inset(13.0, 0.0),
            FieldId::City => pages::CITY.inset(13.0, 0.0),
        }
    }

    fn focus_on(&mut self, id: FieldId) {
        self.typed = self.now();
        if self.focus.is_none() {
            self.previous = window::foreground();
            self.win.typing(true);
        }
        self.focus = Some(id);
        self.fields.entry(id).or_default();
        let now = self.now();
        self.ctl.hold(true, now);
        self.dirty = true;
    }
    fn blur(&mut self, back: bool) {
        if self.focus.take().is_none() {
            return;
        }
        self.win.typing(false);
        if back && window::foreground() == self.win.hwnd {
            window::activate(self.previous);
        }
        let now = self.now();
        self.ctl.hold(self.alert.is_some(), now);
        self.dirty = true;
    }
    fn point(&mut self, id: FieldId, m: (f32, f32), extend: bool) {
        let (room, lines) = (App::room(id), App::lines(id));
        let Some(l) = self.layout(id) else { return };
        let Some(f) = self.fields.get_mut(&id) else { return };
        let (x, y) = if lines { (m.0 - room.x, m.1 - room.y + f.shift) } else { (m.0 - room.x + f.shift, 5.0) };
        f.point(&l, x, y, extend);
        self.typed = self.now();
    }

    fn key(&mut self, k: VIRTUAL_KEY) {
        let Some(id) = self.focus else { return };
        let (ctrl, shift) = (window::held(VK_CONTROL), window::held(VK_SHIFT));
        let lines = App::lines(id);
        if k == VK_ESCAPE {
            self.blur(true);
            if self.editing.take().is_some() {
                self.fields.entry(FieldId::Task).or_default().set("");
            }
            return;
        }
        if k == VK_RETURN && !lines {
            match id {
                FieldId::Task => self.save_task(),
                _ => {
                    self.city_ask = None;
                    self.find_cities();
                }
            }
            return;
        }
        let layout = if k == VK_UP || k == VK_DOWN { self.layout(id) } else { None };
        let hwnd = self.win.hwnd;
        let f = self.fields.entry(id).or_default();
        let before = f.text.len();
        match k {
            VK_LEFT => f.go(if ctrl { Go::WordLeft } else { Go::Left }, shift),
            VK_RIGHT => f.go(if ctrl { Go::WordRight } else { Go::Right }, shift),
            VK_HOME => f.go(if ctrl || !lines { Go::Start } else { Go::Home }, shift),
            VK_END => f.go(if ctrl || !lines { Go::Finish } else { Go::End }, shift),
            VK_UP | VK_DOWN if lines => {
                if let Some(l) = &layout {
                    f.vertical(l, k == VK_DOWN, shift);
                }
            }
            VK_BACK => f.erase(if ctrl { Go::WordLeft } else { Go::Left }),
            VK_DELETE => f.erase(if ctrl { Go::WordRight } else { Go::Right }),
            VK_RETURN => f.insert("\n", MOST_TEXT),
            VK_A if ctrl => f.all(),
            VK_C | VK_X if ctrl && !f.chosen().is_empty() => {
                shell::copy(hwnd, f.chosen());
                if k == VK_X {
                    f.insert("", MOST_TEXT);
                }
            }
            VK_V if ctrl => {
                let text = shell::paste(hwnd);
                f.insert(&if lines { text } else { text.replace('\n', " ") }, if lines { MOST_TEXT } else { 300 });
            }
            _ => return,
        }
        let changed = f.text.len() != before || k == VK_V || k == VK_X;
        self.edited(id, changed);
    }

    fn char(&mut self, c: u16) {
        let Some(id) = self.focus else { return };
        // Huruf di luar BMP datang sebagai dua bagian.
        static HIGH: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
        let high = HIGH.swap(if (0xD800..0xDC00).contains(&c) { c } else { 0 }, std::sync::atomic::Ordering::Relaxed);
        let text = if (0xDC00..0xE000).contains(&c) { String::from_utf16_lossy(&[high, c]) } else { String::from_utf16_lossy(&[c]) };
        if c < 32 || c == 127 || (0xD800..0xDC00).contains(&c) || window::held(VK_CONTROL) && !window::held(VK_MENU) {
            return;
        }
        self.fields.entry(id).or_default().insert(&text, if App::lines(id) { MOST_TEXT } else { 300 });
        self.edited(id, true);
    }

    /// Setelah kursornya bergerak atau isinya berubah.
    fn edited(&mut self, id: FieldId, changed: bool) {
        let now = self.now();
        self.typed = now;
        self.dirty = true;
        let (room, layout) = (App::room(id), self.layout(id));
        if let (Some(l), Some(f)) = (layout, self.fields.get_mut(&id)) {
            f.follow(&l, room.w, room.h, App::lines(id));
        }
        if changed {
            match id {
                FieldId::Note => self.note_dirty = Some(now + 600.0),
                FieldId::City => self.city_ask = Some(now + 450.0),
                FieldId::Task => {}
            }
        }
    }
    pub fn caret_on(&self) -> bool {
        ((self.now() - self.typed) / 530.0) as i64 % 2 == 0
    }

    // ---------------------------------------------------------------- perintah

    fn go(&mut self, to: Page) {
        if to == self.page {
            return;
        }
        let now = self.now();
        self.blur(true);
        self.left_page();
        let at = |p| Page::NAV.iter().position(|n| n.0 == p).unwrap_or(Page::NAV.len());
        // Halaman baru datang dari sisi ikonnya di baris navigasi.
        self.slide = Anim::from_to(now, if at(to) > at(self.page) { 28.0 } else { -28.0 }, 0.0, 240.0);
        self.fade = Anim::from_to(now, 0.0, 1.0, 180.0);
        self.page = to;
        (self.city, self.cities, self.power_menu) = (false, None, false);
        self.scrolls.clear();
        if to != Page::Settings && self.set.last_page != to {
            self.set.last_page = to;
            self.save();
        }
        self.entered(now);
        self.dirty = true;
    }
    fn save(&self) {
        self.store.save("pengaturan.json", &self.set);
    }
    fn restyle(&mut self) {
        self.light = shell::light();
        self.th = Theme::new(self.set.look == Look::Light || self.set.look == Look::Windows && self.light, self.set.accent);
        self.ctl.by_click = self.set.by_click;
        self.surface = None;
        self.idle_seen.clear();
        self.save();
    }

    fn act(&mut self, a: Act) {
        let (now, unix, local) = (self.now(), unix_ms(), clock::local());
        self.dirty = true;
        match a {
            Act::Nav(p) => self.go(p),
            Act::Pin => self.ctl.toggle_pin(),
            Act::Dismiss => self.next_alert(now),
            Act::Focus(_) | Act::Seek | Act::Volume | Act::Brightness => {}
            Act::Open(what) => {
                shell::open(what);
                self.ctl.close();
            }

            Act::Previous => self.play(player::Ask::Previous),
            Act::Toggle => {
                if let Some(t) = &mut self.track {
                    (t.position, t.at, t.playing) = (t.now(unix), unix, !t.playing);
                }
                self.play(player::Ask::Toggle);
            }
            Act::Next => self.play(player::Ask::Next),
            Act::LyricAt(ms) => self.play(player::Ask::Seek((ms - self.set.lyrics_offset).max(0))),
            Act::LyricShift(by) => {
                self.set.lyrics_offset += by;
                self.save();
            }
            Act::LyricRetry => self.find_lyrics(),

            Act::Mute => {
                self.muted = !self.muted;
                if let Some(a) = &self.audio {
                    let _ = a.send(audio::Ask::Mute(self.muted));
                }
            }
            Act::Wifi(on) => {
                self.wifi = Some(on);
                radio::run(self.link.clone(), Some((RadioKind::WiFi, on)));
            }
            Act::Bluetooth(on) => {
                self.bluetooth = Some(on);
                radio::run(self.link.clone(), Some((RadioKind::Bluetooth, on)));
            }
            Act::Light(on) => {
                shell::set_light(on);
                self.restyle();
            }
            Act::WinKey(k) => {
                self.ctl.close();
                shell::win_key(k);
            }
            Act::PowerMenu(on) => (self.power_menu, self.armed) = (on, None),
            Act::Power(d) => {
                // Yang menutup pekerjaan pengguna butuh klik kedua dalam tiga detik.
                let sure = matches!(d, Daya::Lock | Daya::Sleep) || self.armed.is_some_and(|(x, t)| x == d && now - t > 350.0);
                if !sure {
                    if self.armed.is_none_or(|(x, _)| x != d) {
                        self.armed = Some((d, now));
                    }
                    return;
                }
                self.save_note();
                self.ctl.close();
                match d {
                    Daya::Lock => shell::lock(),
                    Daya::Sleep => shell::sleep(),
                    Daya::SignOut => shell::sign_out(),
                    Daya::Restart => shell::restart(),
                    Daya::ShutDown => shell::shut_down(),
                }
            }

            Act::Kind(k) => self.kind = k,
            Act::Preset(_) | Act::AddMinutes(_) | Act::Run | Act::Reset | Act::Extra => {
                self.time(a, unix);
                self.store.save("waktu.json", &self.timers);
            }

            Act::Done(id, done) => {
                self.tasks.set_done(id, done, local);
                self.store.save("tugas.json", &self.tasks);
            }
            Act::EditTask(id) => {
                let Some(t) = self.tasks.items.iter().find(|t| t.id == id && t.done.is_none()) else { return };
                self.editing = Some(id);
                let title = t.title.clone();
                self.fields.entry(FieldId::Task).or_default().set(&title);
                self.focus_on(FieldId::Task);
            }
            Act::RemoveTask(id) => {
                if let Some(t) = self.tasks.remove(id) {
                    self.undo = Some((format!("Dihapus: {}", t.title), Undo::Task(t), now + 6000.0));
                    self.store.save("tugas.json", &self.tasks);
                }
            }
            Act::Undo => {
                match self.undo.take() {
                    Some((_, Undo::Task(t), _)) => {
                        self.tasks.restore(t);
                        self.store.save("tugas.json", &self.tasks);
                    }
                    Some((_, Undo::Note(n), _)) => {
                        self.note = n.id;
                        self.notes.restore(n);
                        self.load_note();
                        self.store.save("catatan.json", &self.notes);
                    }
                    None => {}
                };
            }
            Act::NewNote => {
                self.save_note();
                self.note = self.notes.add(local);
                self.load_note();
                self.focus_on(FieldId::Note);
            }
            Act::OpenNote(id) => {
                self.save_note();
                self.note = id;
                self.load_note();
            }
            Act::CopyNote => shell::copy(self.win.hwnd, self.fields.get(&FieldId::Note).map_or("", |f| &f.text)),
            Act::RemoveNote => {
                self.save_note();
                if let Some(n) = self.notes.remove(self.note) {
                    if !n.blank() {
                        self.undo = Some((format!("Dihapus: {}", n.title()), Undo::Note(n), now + 6000.0));
                    }
                    self.blur(true);
                    self.note = self.notes.items.first().map_or(0, |n| n.id);
                    self.load_note();
                    self.store.save("catatan.json", &self.notes);
                }
            }

            Act::PickCity(on) => {
                (self.city, self.cities, self.cities_offline) = (on, None, false);
                if on {
                    self.fields.entry(FieldId::City).or_default().set("");
                    self.focus_on(FieldId::City);
                } else {
                    self.blur(true);
                }
            }
            Act::City(i) => {
                let Some(p) = self.cities.as_ref().and_then(|c| c.get(i)).cloned() else { return };
                self.blur(true);
                (self.city, self.cities, self.weather) = (false, None, None);
                self.set.place = Some(p);
                self.save();
                self.ensure_weather(true);
            }
            Act::Refresh => self.ensure_weather(true),

            Act::Look(l) => {
                self.set.look = l;
                self.restyle();
            }
            Act::Accent(c) => {
                self.set.accent = c;
                self.restyle();
            }
            Act::Scale(s) => {
                self.set.scale = s;
                self.restyle();
            }
            Act::ByClick(on) => {
                self.set.by_click = on;
                self.restyle();
            }
            Act::LeftSlot(s) => {
                self.set.left = s;
                self.restyle();
            }
            Act::RightSlot(s) => {
                self.set.right = s;
                self.restyle();
            }
            Act::HideFullscreen(on) => {
                self.set.hide_fullscreen = on;
                self.save();
            }
            Act::LyricsOnline(on) => {
                self.set.lyrics_online = on;
                self.save();
                self.find_lyrics();
            }
            Act::PrayerAlerts(on) => {
                self.set.prayer_alerts = on;
                self.save();
            }
            Act::Early(m) => {
                self.set.prayer_early = m;
                self.save();
            }
            Act::Hijri(d) => {
                self.set.hijri_correction = d;
                self.save();
            }
            Act::Startup(on) => shell::set_starts(on),
        }
    }

    fn time(&mut self, a: Act, unix: i64) {
        let plan = self.plan();
        let t = &mut self.timers;
        match (self.kind, a) {
            (Clockwork::Timer, Act::Preset(m)) => t.timer.length = m * 60_000,
            (Clockwork::Timer, Act::AddMinutes(m)) => t.timer.add(m, unix),
            (Clockwork::Timer, Act::Run) => if t.timer.running() { t.timer.pause(unix) } else { t.timer.start(unix) },
            (Clockwork::Timer, Act::Reset) => t.timer.reset(),
            (Clockwork::Pomodoro, Act::Run) => if t.pomodoro.clock.running() { t.pomodoro.clock.pause(unix) } else { t.pomodoro.clock.start(unix) },
            (Clockwork::Pomodoro, Act::Reset) => t.pomodoro.reset(&plan),
            (Clockwork::Pomodoro, Act::Extra) => t.pomodoro.skip(&plan, unix),
            (Clockwork::Stopwatch, Act::Run) => t.stopwatch.toggle(unix),
            (Clockwork::Stopwatch, Act::Reset) => t.stopwatch = Default::default(),
            (Clockwork::Stopwatch, Act::Extra) => t.stopwatch.lap(unix),
            _ => {}
        }
    }

    fn save_task(&mut self) {
        let local = clock::local();
        let f = self.fields.entry(FieldId::Task).or_default();
        if f.text.trim().is_empty() {
            return;
        }
        let q = quick::read(&f.text, local);
        f.set("");
        match self.editing.take().and_then(|id| self.tasks.remove(id)) {
            // Kalau kalimat barunya tanpa jadwal, jadwal lamanya dipertahankan.
            Some(old) if q.when.is_none() => self.tasks.restore(Task { title: q.title, ..old }),
            _ => self.tasks.add(q, local),
        }
        self.store.save("tugas.json", &self.tasks);
        self.dirty = true;
    }

    fn load_note(&mut self) {
        let text = self.notes.find(self.note).map_or(String::new(), |n| n.text.clone());
        let f = self.fields.entry(FieldId::Note).or_default();
        if f.text != text {
            f.set(&text);
        }
        f.shift = 0.0;
        self.dirty = true;
    }
    fn save_note(&mut self) {
        if self.note_dirty.take().is_none() {
            return;
        }
        let text = self.fields.get(&FieldId::Note).map_or(String::new(), |f| f.text.clone());
        if self.notes.update(self.note, &text, clock::local()) {
            self.store.save("catatan.json", &self.notes);
            self.dirty = true;
        }
    }

    // ---------------------------------------------------------------- kabar dari latar

    fn heard(&mut self, n: News, now: f64) {
        self.dirty |= self.ctl.open;
        match n {
            News::Media(t) => {
                let new = t.as_ref().map(Track::key) != self.track.as_ref().map(Track::key);
                self.track = t;
                if new {
                    self.scrolls.remove(&ScrollId::Words);
                    self.find_lyrics();
                }
            }
            News::Cover(c) => {
                self.cover = c;
                if self.cover.is_none() {
                    self.g.forget_picture();
                }
            }
            News::Volume { level, muted, by_user } => {
                // Jangan melawan tangan pengguna yang sedang menggeser.
                if self.drag.is_none() {
                    (self.volume, self.muted) = (level, muted);
                }
                if by_user && !self.ctl.open {
                    self.hud = now + 1400.0;
                }
            }
            News::Brightness(b) => {
                if self.drag.is_none() {
                    self.brightness = b;
                }
            }
            News::Radios { wifi, bluetooth, network } => (self.wifi, self.bluetooth, self.network) = (wifi, bluetooth, network),
            News::Lyrics(key, found) => {
                if self.track.as_ref().is_some_and(|t| t.key() == key) {
                    self.lyrics = found;
                }
            }
            News::Weather(p, r) => {
                self.weather_busy = false;
                if self.set.place.as_ref() == Some(&p) {
                    if let Some(r) = r {
                        self.store.save("cuaca.json", &Some((&p, &r)));
                        self.weather = Some(r);
                        self.weather_of = Some(p);
                    }
                } else {
                    self.ensure_weather(true);
                }
            }
            News::Places(name, found) => {
                if self.fields.get(&FieldId::City).is_some_and(|f| f.text.trim() == name) {
                    self.cities_offline = found.is_none();
                    self.cities = found;
                }
            }
        }
    }

    fn find_lyrics(&mut self) {
        let Some(t) = self.track.clone() else {
            self.lyrics = Found::Off;
            return;
        };
        if !self.set.lyrics_online || !lyrics::looks_like_song(&t) {
            self.lyrics = Found::Off;
            return;
        }
        self.lyrics = Found::Loading;
        let (link, folder) = (self.link.clone(), self.store.0.join("lirik"));
        std::thread::spawn(move || link.send(News::Lyrics(t.key(), lyrics::find(&t, &folder))));
    }

    /// Mengambil cuaca bila sudah lama; aman dipanggil sering.
    fn ensure_weather(&mut self, force: bool) {
        let now = unix_ms() / 1000;
        let Some(p) = self.set.place.clone() else { return };
        let fresh = self.weather.as_ref().is_some_and(|w| now - w.at < 1800);
        if self.weather_busy || !force && (fresh || now - self.weather_tried < 180) {
            return;
        }
        (self.weather_busy, self.weather_tried) = (true, now);
        let link = self.link.clone();
        std::thread::spawn(move || {
            let r = weather::fetch(&p, now);
            link.send(News::Weather(p, r));
        });
    }

    fn find_cities(&mut self) {
        let name = self.fields.get(&FieldId::City).map_or(String::new(), |f| f.text.trim().to_owned());
        if name.chars().count() < 2 {
            self.cities = None;
            self.dirty = true;
            return;
        }
        let link = self.link.clone();
        std::thread::spawn(move || {
            let found = weather::cities(&name);
            link.send(News::Places(name, found));
        });
    }
}

/// Batas panjang satu catatan, dalam byte.
const MOST_TEXT: usize = 40_000;

fn note_text() -> Txt {
    Txt::new(14.0, BLUE).wrap().top()
}

#[cfg(test)]
#[test]
fn foto() {
    // Hanya bila diminta: HANZDECK_FOTO berisi folder tujuannya.
    let Some(to) = std::env::var_os("HANZDECK_FOTO") else { return };
    let data = std::env::temp_dir().join(format!("hanzdeck-foto-{}", std::process::id()));
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    photos(data.clone(), Path::new(&to)).unwrap();
    let _ = std::fs::remove_dir_all(data);
}

/// Menggambar semua halaman dengan data contoh ke berkas BMP, untuk memeriksa tampilan tanpa mengganggu layar.
#[cfg(test)]
fn photos(folder: PathBuf, to: &Path) -> windows::core::Result<()> {
    let mut a = App::quiet(folder)?;
    let _ = std::fs::create_dir_all(to);
    a.sample();
    let shot = |a: &mut App, name: &str| {
        a.step(f64::from(1u32 << 20));
        a.stats = sample_stats();
        for x in [&mut a.progress, &mut a.closed_w, &mut a.open_h, &mut a.fade, &mut a.slide, &mut a.glow] {
            *x = Anim::still(x.to());
        }
        let (k, p) = (1.5, a.progress.to());
        let h = if p > 0.0 { a.open_h.to() * COMPACT + 8.0 } else { CLOSED_HEIGHT };
        if let Ok(s) = Surface::new(1080, (h * k) as i32 + 72)
            && a.draw(&s, 9e9, p, k).is_ok()
        {
            let _ = std::fs::write(to.join(format!("{name}.bmp")), bmp(&s));
        }
    };
    shot(&mut a, "tutup-lirik");
    a.lyrics = Found::Missing;
    shot(&mut a, "tutup-lagu");
    (a.track, a.cover) = (None, None);
    shot(&mut a, "tutup");
    a.ctl.toggle_pin();
    for (page, name, _) in Page::NAV.into_iter().chain([(Page::Settings, "Pengaturan", "")]) {
        a.page = page;
        a.entered(0.0);
        shot(&mut a, &format!("buka-{}", name.to_lowercase().replace(' ', "-")));
    }
    a.sample();
    a.page = Page::Music;
    shot(&mut a, "lagu-musik");
    a.page = Page::Home;
    shot(&mut a, "lagu-beranda");
    a.page = Page::Control;
    shot(&mut a, "lagu-kontrol");
    a.power_menu = true;
    a.armed = Some((Daya::Restart, 9e9));
    shot(&mut a, "daya");
    a.page = Page::Timer;
    for (kind, name) in [(Clockwork::Pomodoro, "pomodoro"), (Clockwork::Stopwatch, "stopwatch")] {
        a.kind = kind;
        shot(&mut a, name);
    }
    (a.page, a.city) = (Page::Weather, true);
    a.cities = Some(vec![a.set.place.clone().unwrap_or_else(sample_place)]);
    shot(&mut a, "kota");
    a.alert = Some(Alert { icon: "\u{E823}", title: "Waktunya Magrib".into(), text: "18.08  ·  Jakarta".into() });
    a.alert_until = f64::MAX;
    shot(&mut a, "peringatan");
    a.alert = None;
    (a.set.look, a.city, a.page) = (Look::Light, false, Page::Tasks);
    a.th = Theme::new(true, a.set.accent);
    shot(&mut a, "terang");
    if let Some(ffmpeg) = std::env::var_os("HANZDECK_FFMPEG") {
        film(a, &ffmpeg, &to.join("demo.gif"));
    }
    Ok(())
}

/// Rekaman singkat untuk README: notch dibuka, beberapa halaman dilewati, lalu ditutup lagi.
#[cfg(test)]
fn film(mut a: App, ffmpeg: &std::ffi::OsStr, to: &Path) {
    use std::{io::Write, process::{Command, Stdio}};
    const FPS: f64 = 25.0;
    let (w, h, k) = (960, 470, 1.3);
    let mut run = Command::new(ffmpeg)
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", &format!("{w}x{h}"), "-r", "25", "-i", "-"])
        .args(["-vf", "split[a][b];[a]palettegen=max_colors=200:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle"])
        .arg(to)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    a.sample();
    a.ctl.close();
    (a.set.look, a.th, a.page, a.power_menu, a.kind, a.timers) = (Look::Dark, Theme::new(false, a.set.accent), Page::Home, false, Clockwork::Timer, Timers::default());
    a.set.last_page = Page::Home;
    for x in [&mut a.progress, &mut a.glow] {
        *x = Anim::still(0.0);
    }
    (a.was_open, a.fade, a.slide) = (false, Anim::still(1.0), Anim::still(0.0));
    let start = f64::from(1u32 << 21);
    let pages = [(3.2, Page::Control), (5.0, Page::Music), (7.2, Page::Tasks), (8.8, Page::Prayer), (10.6, Page::Weather)];
    let (mut next, surface) = (0, Surface::new(w, h).unwrap());
    for i in 0..(14.0 * FPS) as i32 {
        let t = i as f64 / FPS;
        let now = start + t * 1000.0;
        if let Some(track) = &mut a.track {
            (track.position, track.at) = (58_000 + (t * 1000.0) as i64, unix_ms());
        }
        if (1.4..12.6).contains(&t) != a.ctl.pinned {
            a.ctl.toggle_pin();
        }
        if pages.get(next).is_some_and(|p| t >= p.0) {
            a.page = pages[next].1;
            (a.fade, a.slide) = (Anim::from_to(now, 0.0, 1.0, 180.0), Anim::from_to(now, 28.0, 0.0, 240.0));
            next += 1;
        }
        a.step(now);
        a.stats = sample_stats();
        let p = a.progress.at(now);
        a.draw(&surface, now, p, k).unwrap();
        run.stdin.as_mut().unwrap().write_all(&on_wallpaper(&surface)).unwrap();
    }
    assert!(run.wait_with_output().unwrap().status.success());
}

#[cfg(test)]
fn sample_stats() -> Stats {
    Stats { battery: Some(82), plugged: false, saver: false, minutes_left: Some(312), cpu: Some(18), ram: 46, ram_used: 7.3, ram_total: 15.8 }
}

#[cfg(test)]
fn sample_place() -> Place {
    Place { name: "Jakarta".into(), lat: -6.2, lon: 106.8, zone: "Asia/Jakarta".into(), elevation: 8.0, region: "Indonesia".into() }
}

#[cfg(test)]
impl App {
    fn sample(&mut self) {
        let (unix, local) = (unix_ms(), clock::local());
        let pixels = (0..120 * 120u32).flat_map(|i| [(i % 120 + 90) as u8, 60, (i / 120 + 120) as u8, 255]).collect::<Vec<u8>>();
        let tone = media::tone(&pixels);
        self.cover = Some((Picture { w: 120, h: 120, pixels, id: 1 }, tone));
        self.track = Some(Track { app: "Pemutar".into(), title: "Judul Lagu Contoh".into(), artist: "Nama Artis".into(), album: "Album".into(), playing: true, can_seek: true, can_next: true, can_previous: true, length: 222_000, position: 61_000, at: unix, rate: 1.0 });
        self.lyrics = lyrics::Lyrics::lrc("[00:50.00]Baris yang sudah lewat\n[01:00.00]Baris yang sedang dinyanyikan\n[01:30.00]Baris berikutnya\n[01:40.00]Dan satu baris lagi").map_or(Found::Missing, Found::Ready);
        (self.volume, self.brightness, self.wifi, self.bluetooth, self.network) = (Some(0.62), Some(70), Some(true), Some(false), "Rumah".into());
        if self.tasks.items.is_empty() {
            for t in ["Rapat tim besok jam 10", "Bayar listrik hari ini", "Buang sampah setiap senin dan kamis jam 6", "Beli lampu meja"] {
                self.tasks.add(quick::read(t, local), local);
            }
            self.tasks.set_done(4, true, local);
            for t in ["Ide kado\nbuku, lampu meja", "Daftar belanja\nsusu\ntelur\nkopi\nroti tawar"] {
                let id = self.notes.add(local);
                self.notes.update(id, t, local);
            }
            self.set.place = Some(sample_place());
            self.timers.pomodoro.clock.start(unix - 9 * 60_000);
            self.timers.pomodoro.done = 2;
            self.timers.stopwatch.started = Some(unix - 83_400);
            self.timers.stopwatch.laps = vec![30_100, 61_700];
            // Contoh cuacanya digeser ke hari ini.
            let mut r = weather::read(include_bytes!("../tests/data/cuaca.json"), (clock::days(2026, 12, 23) * 86_400) + 16 * 3600 + 2700);
            if let Some(r) = &mut r {
                let by = (local - r.hours[0].at) / 3600 * 3600;
                r.hours.iter_mut().for_each(|h| h.at += by);
                let days = clock::day_of(local) * 86_400 - r.days[0].at;
                r.days.iter_mut().for_each(|d| d.at += days);
                r.at = unix / 1000;
            }
            self.weather = r;
        }
    }
}

#[cfg(test)]
fn bmp(s: &Surface) -> Vec<u8> {
    let px = on_wallpaper(s);
    let mut out = vec![b'B', b'M'];
    let n = |v: i32| v.to_le_bytes();
    out.extend([n(54 + px.len() as i32), n(0), n(54), n(40), n(s.w), n(-s.h)].concat());
    out.extend([1, 0, 32, 0]);
    out.extend([n(0), n(px.len() as i32), n(0), n(0), n(0), n(0)].concat());
    out.extend(px);
    out
}

/// Gambarnya di atas latar bergradasi, seperti di atas wallpaper.
#[cfg(test)]
fn on_wallpaper(s: &Surface) -> Vec<u8> {
    let corners = [[138.0, 74.0, 38.0], [196.0, 84.0, 92.0], [150.0, 110.0, 24.0], [150.0, 70.0, 176.0]];
    let mut out = s.pixels().to_vec();
    for (i, p) in out.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as i32 % s.w) as f32 / s.w as f32, (i as i32 / s.w) as f32 / s.h as f32);
        let clear = 1.0 - p[3] as f32 / 255.0;
        for c in 0..3 {
            let back = (corners[0][c] * (1.0 - x) + corners[1][c] * x) * (1.0 - y) + (corners[2][c] * (1.0 - x) + corners[3][c] * x) * y;
            p[c] = (p[c] as f32 + back * clear).min(255.0) as u8;
        }
        p[3] = 255;
    }
    out
}
