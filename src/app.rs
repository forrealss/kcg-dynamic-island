//! Keadaan aplikasi, lingkaran utama, dan penggambaran notch.
use crate::{
    Act,
    Clockwork,
    Daya,
    Field,
    FieldId,
    Page,
    ScrollId,
    clock::{self, unix_ms},
    core::{lyrics, lyrics::Found, media::Track, notes::{Note, Notes}, prayer, quick, tasks::{Task, Tasks}, timers::{Phase, Plan, Timers}, weather, weather::Report, zones},
    field::Go,
    geom::{Rect, rect},
    lang,
    gfx::{Face, Gfx, Picture, Skin, Surface, Txt},
    motion::{Anim, Ease},
    news::{Link, News},
    notch::{Controller, PANEL_WIDTH, scale},
    pages,
    parts::{self, Call, Part},
    options::Options,
    settings::{AlertDuration, AlertSound, ControlModule, NotchBackdrop, NotchStyle, Place, PrayerSound, Settings, Store, WorshipMode},
    theme::{BLUE, Color, Theme},
    ui::{Drawn, Hit, Scrolled, Ui},
    win::{audio, brightness, icons, keys::{*}, media as player, night, radio::{self, Change}, shell, shell::Tray, sound::Sound, speech, system::{Reader, Stats}, tone, wallpaper, window::{self, Handle, Input, Monitor, Window}},
};
#[cfg(test)]
use crate::{core::media, settings::NotchTheme};
#[cfg(test)]
use std::path::Path;
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::Relaxed},
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

mod again;
// Foto pembanding dengan versi C#, yang hanya ada di Windows.
#[cfg(all(test, windows))]
mod banding;
#[cfg(all(test, windows))]
mod banding_desktop;
mod first;
mod idle;
mod shade;
pub use first::Launch;
pub use shade::{Board, View};
pub use idle::{LYRIC_MOST, Hud, Look};
pub use idle::Eyes;
use idle::Glancer;

/// Ruang tambahan di bawah dan samping untuk pantulan saat membuka.
const BOUNCE: f32 = 28.0;
const LEAST_WIDTH: f32 = 204.0;
pub const HEADER: f32 = 50.0;
const PEEK: f64 = 5000.0;

#[derive(Clone, Debug)]
pub struct Alert {
    pub icon: &'static str,
    pub title: String,
    pub text: String,
    pub warn: bool,
    /// None berarti nada pilihan pengguna.
    pub sound: Option<AlertSound>,
    /// Tombol di kartunya beserta perintahnya.
    pub actions: Vec<(String, Call)>,
    /// Yang dijalankan saat kartunya diklik.
    pub click: Option<Call>,
    /// Gambar yang menggantikan ikonnya.
    pub image: Option<Badge>,
    /// Dicatat di aktivitas hari ini.
    pub logged: bool,
    /// Penting: tampil empat kali lebih lama, dan ditandai terlewat bila tidak sempat dilihat.
    pub persistent: bool,
    /// Nadanya diulang selama pesannya belum ditanggapi.
    pub repeat_sound: bool,
    /// Ikonnya berdenyut, untuk hitungan waktu yang habis.
    pub pulse: bool,
    /// Tampil di halaman ini, bukan sebagai kartu; fiturnya yang menggambar `App::alert`.
    pub page: Option<Page>,
    /// Juga dikirim sebagai notifikasi Windows, yang tetap ada di pusat notifikasinya.
    pub desktop: bool,
    /// Nomor catatannya; diisi saat diumumkan.
    pub key: u64,
}

impl Alert {
    pub fn new(icon: &'static str, title: impl Into<String>, text: impl Into<String>) -> Alert {
        Alert { icon, title: title.into(), text: text.into(), warn: false, sound: None, actions: vec![], click: None, image: None, logged: true, persistent: false, repeat_sound: false, pulse: false, page: None, desktop: false, key: 0 }
    }
}

/// Gambar di kartu peringatan.
#[derive(Clone)]
pub enum Badge {
    /// Ikon aplikasi asalnya, menurut alamatnya.
    App(String),
    /// Gambar yang memenuhi lencananya, misalnya tangkapan layar.
    Shot(Arc<Picture>),
}
impl std::fmt::Debug for Badge {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(if matches!(self, Badge::App(_)) { "App" } else { "Shot" })
    }
}

pub enum Undo {
    Task(Task),
    Note(Note),
    Call(Call),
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
    pub look: Look,
    glancer: Glancer,
    eyes: Eyes,
    eyes_on: bool,
    sung: idle::Sung,
    hud: Option<(Hud, f64)>,
    /// Notch yang sedang digeser: letak kursor, geseran awal, dan apakah sudah bergerak.
    grab: Option<(i32, f32, bool)>,
    glass: Option<Picture>,
    glass_of: String,
    pub options: Option<Options>,
    pub parts: Vec<Option<Box<dyn Part>>>,
    /// Halaman semua fitur, juga milik fitur yang sedang bekerja dan karena itu tidak ada di daftarnya.
    pub part_pages: Vec<Page>,
    /// Perubahan setelan yang dibuat sebuah fitur, untuk dikabarkan kepadanya setelah perintahnya selesai.
    pub owed: Vec<(usize, Settings)>,
    /// Perintah untuk fitur yang sedang sibuk.
    pub later: Vec<Call>,
    /// Semua halaman sedang ditampilkan sebagai ubin.
    pub show_all: bool,
    /// Windows mengizinkan animasi.
    motion: bool,
    /// 1 berarti notch tertutup menyingkir ke atas bersama bar.
    tuck: Anim,
    /// Kapan peringatan yang berdenyut muncul.
    pulse: f64,
    /// Halaman yang dibuka atas permintaan, walau disembunyikan dari baris navigasi.
    guest: Option<Page>,
    /// Kolom ketik yang terakhir digambar.
    fields_at: Vec<Drawn>,
    rights: Vec<Hit>,
    shade: Option<shade::Shade>,
    /// Lebar halaman yang sedang digambar; panel samping bisa lebih sempit dari notch.
    pub wide: f32,
    /// Skala dan letak isinya selama panel samping yang diolah, bukan notch.
    view: Option<(f32, f32, f32)>,
    /// Petunjuk untuk yang sedang ditunjuk: daerahnya, teksnya, kapan muncul, dan apakah sudah tampil.
    tip: Option<(Rect, String, f64, bool)>,
    /// Jendela yang dipakai sebelum mengetik di notch.
    pub unsaved: bool,
    surface: Option<Surface>,

    progress: Anim,
    closed_w: Anim,
    closed_h: Anim,
    open_h: Anim,
    fade: Anim,
    slide: Anim,
    glow: Anim,
    glow_of: Color,
    was_open: bool,
    idle_seen: String,

    mouse: Option<(f32, f32)>,
    pressed: Option<Act>,
    /// Tempat tombol mouse mulai ditekan, selama belum menjadi seretan.
    pressed_at: Option<(f32, f32)>,
    /// Ubin Pusat Kontrol yang perangkatnya sedang diubah, dan keadaan Wi-Fi serta Bluetooth sebelum mode pesawat.
    pub turning: Vec<ControlModule>,
    grounded: (Option<bool>, Option<bool>),
    drag: Option<Drag>,
    /// Batang gulir yang sedang diseret, dan letak mouse di pegangannya.
    bar: Option<(ScrollId, f32)>,
    hits: Vec<Hit>,
    scrolled: Vec<Scrolled>,
    scrolls: HashMap<ScrollId, f32>,
    dirty: bool,
    /// Masih bergerak pada putaran sebelumnya.
    moved: bool,

    pub fields: HashMap<FieldId, Field>,
    pub focus: Option<FieldId>,
    typed: f64,
    previous: Handle,
    note_dirty: Option<f64>,

    news: Receiver<News>,
    link: Link,
    /// Mengabarkan jendela yang menjadi aktif ke semua fitur.
    _front: Option<window::ForegroundWatch>,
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
    pub hotspot: Option<bool>,
    /// Cahaya malam sistemnya; None bila tidak tersedia.
    pub night: Option<bool>,
    plugged: Option<bool>,
    warned: u8,
    adzan: Option<Sound>,
    /// Berganti setiap suara ibadahnya dihentikan, supaya yang masih menunggu giliran tidak menyusul berbunyi.
    spoken: Arc<AtomicU32>,
    paused_music: bool,

    pub kind: Clockwork,
    pub timers: Timers,
    pub tasks: Tasks,
    pub editing: Option<u64>,
    pub notes: Notes,
    pub note: u64,
    pub undo: Option<(String, Undo, f64)>,
    /// Sampai kapan tombol salin di Catatan bertanda centang.
    note_copied: Option<f64>,
    pub weather: Option<Report>,
    weather_of: Option<Place>,
    weather_tried: i64,
    pub weather_busy: bool,
    prayed: i64,
    pub alert: Option<Alert>,
    alert_until: f64,
    /// Mouse sudah sempat berada di atas peringatan yang sedang tampil.
    alert_seen: bool,
    alerts: VecDeque<Alert>,
    /// Kapan nada peringatannya diulang lagi, dan sudah berapa kali.
    again: (f64, u8),
    /// Peringatan yang tercatat hari ini, terbaru lebih dulu.
    pub today: Vec<parts::notices::Entry>,
    ticked: f64,
    quit: bool,
    /// Pengenalan pertama belum ditutup, jadi selain jendela itu belum ada yang berjalan.
    resting: bool,
    /// Pemilik dialog yang sedang dibuka, bila bukan jendela Pengaturan.
    owner: Handle,
}

impl App {
    pub fn new(folder: PathBuf, launch: Launch) -> crate::gfx::Result<App> {
        let first = !folder.join("pengaturan.json").exists();
        let mut a = App::quiet(folder)?;
        if first && let Some(r) = crate::win::home::region(&crate::win::home::code()) {
            crate::core::country::apply(&mut a.set, &crate::win::home::code(), &r);
        }
        a.welcome(first, launch);
        Ok(a)
    }
    /// Menyalakan notch beserta semua fiturnya. `introduced`: baru saja lewat pengenalan, jadi dilanjutkan dengan turnya.
    fn begin(&mut self, introduced: bool) {
        // Di tes tidak ada ikon, suara, atau pemantau yang dinyalakan.
        if cfg!(test) {
            return;
        }
        let a = self;
        a.tray = Some(Tray::new(a.win.hwnd));
        a.player = Some(player::start(a.link.clone()));
        a.audio = Some(audio::start(a.link.clone()));
        if a.set.hud_brightness {
            a.screen = Some(brightness::start(a.link.clone()));
        }
        radio::watch(a.link.clone());
        a._front = Some(window::ForegroundWatch::start());
        a.hear_keys();
        a.ctl.pinned = a.set.keep_open && !introduced;
        a.ctl.open = a.ctl.pinned;
        (a.look, a.dirty) = (Look::Full, true);
        a.win.show(true);
        let set = a.set.clone();
        let now = a.now();
        a.each_part(|p, a| p.settings_changed(a, &set, now));
    }

    /// Tanpa ikon tray dan tanpa thread latar, juga untuk memotret tampilan.
    pub fn quiet(folder: PathBuf) -> crate::gfx::Result<App> {
        let store = Store(folder);
        let set = store.settings();
        clock::set_style(set.clock);
        // Di tes bahasanya dipilih tesnya sendiri.
        if !cfg!(test) {
            lang::set(lang::resolve(set.language));
        }
        let (to, news) = channel();
        let win = Window::new()?;
        let link = Link::new(to, win.hwnd);
        let light = shell::light();
        let (weather_of, weather) = store.load::<Option<(Place, Report)>>("cuaca.json").map_or((None, None), |(p, r)| (Some(p), Some(r)));
        let parts = parts::all(&store);
        let mut a = App {
            g: Gfx::new()?,
            win,
            tray: None,
            th: Theme::of(&set, light),
            ctl: Controller::new(set.trigger == crate::settings::NotchTrigger::Click),
            page: if set.remember_last_page { set.last_page } else { set.pages[0] },
            start: Instant::now(),
            mon: window::monitor(&set.notch_monitor),
            look: Look::Full,
            glancer: Glancer::default(),
            eyes: Eyes::default(),
            eyes_on: false,
            sung: Default::default(),
            hud: None,
            grab: None,
            glass: None,
            glass_of: String::new(),
            options: None,
            part_pages: parts.iter().flatten().filter_map(|p| p.page()).collect(),
            parts,
            owed: vec![],
            later: vec![],
            show_all: false,
            motion: cfg!(test) || window::animates(),
            tuck: Anim::still(0.0),
            pulse: f64::MIN,
            guest: None,
            fields_at: vec![],
            rights: vec![],
            shade: None,
            wide: PANEL_WIDTH,
            view: None,
            tip: None,
            unsaved: false,
            surface: None,
            progress: Anim::still(0.0),
            closed_w: Anim::still(LEAST_WIDTH),
            closed_h: Anim::still(set.closed_height as f32),
            open_h: Anim::still(208.0),
            fade: Anim::still(1.0),
            slide: Anim::still(0.0),
            glow: Anim::still(0.0),
            glow_of: crate::theme::BLACK,
            was_open: false,
            idle_seen: String::new(),
            mouse: None,
            pressed: None,
            pressed_at: None,
            turning: vec![],
            grounded: (None, None),
            drag: None,
            bar: None,
            hits: vec![],
            scrolled: vec![],
            scrolls: HashMap::new(),
            dirty: true,
            moved: false,
            fields: HashMap::new(),
            focus: None,
            typed: 0.0,
            previous: Handle::default(),
            note_dirty: None,
            news,
            link,
            _front: None,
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
            hotspot: None,
            night: None,
            plugged: None,
            warned: 100,
            adzan: None,
            spoken: Arc::default(),
            paused_music: false,
            kind: Clockwork::Timer,
            timers: store.load("waktu.json"),
            tasks: store.load("tugas.json"),
            editing: None,
            notes: store.load("catatan.json"),
            note: 0,
            undo: None,
            note_copied: None,
            weather: weather.filter(|_| weather_of.as_ref() == set.weather_place.as_ref().or(set.place.as_ref())),
            weather_of,
            weather_tried: 0,
            weather_busy: false,
            prayed: unix_ms() / 1000,
            alert: None,
            alert_until: 0.0,
            alert_seen: false,
            alerts: VecDeque::new(),
            again: (f64::MAX, 0),
            today: vec![],
            ticked: f64::MIN,
            quit: false,
            resting: false,
            owner: Handle::default(),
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
        a.open_h = Anim::still(pages::height(&a) + pages::spare(&a));
        Ok(a)
    }

    pub fn gfx(&self) -> &Gfx {
        &self.g
    }
    /// Sasaran gambar yang pernah dipakai jendela besar menyimpan memorinya; yang baru mulai dari kecil lagi.
    pub fn renew_gfx(&mut self) {
        if let Ok(g) = Gfx::new() {
            self.g = g;
            self.dirty = true;
        }
    }
    pub fn link(&self) -> Link {
        self.link.clone()
    }
    pub fn folder(&self) -> String {
        let _ = std::fs::create_dir_all(&self.store.0);
        self.store.0.display().to_string()
    }
    pub fn dpi(&self) -> f32 {
        self.mon.dpi
    }
    pub fn floating(&self) -> bool {
        self.set.style == NotchStyle::Floating
    }
    pub fn paint_closed(&self, g: &Gfx, r: Rect, now: f64) {
        self.paint_idle(g, r, now, &self.eyes);
    }
    pub fn close_notch(&mut self) {
        if !self.ctl.pinned {
            self.ctl.close();
        }
    }
    /// Menutup notch juga bila sedang disematkan, karena yang dipilih pengguna ada di luar notch.
    pub fn leave_notch(&mut self) {
        self.blur(true);
        self.ctl.close();
        self.dirty = true;
    }
    pub fn pinned(&self) -> bool {
        self.ctl.pinned
    }
    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1000.0
    }
    pub fn plan(&self) -> Plan {
        let s = &self.set;
        Plan { focus: s.pomodoro_focus as i64, short: s.pomodoro_short as i64, long: s.pomodoro_long as i64, every: s.pomodoro_long_every as u32, auto: s.pomodoro_auto_next }
    }
    /// Lama gerakan menurut pengaturan.
    pub fn ms(&self, length: f64) -> f64 {
        // Animasi yang dimatikan di Windows juga berlaku di sini.
        length * if !self.motion { 0.0 } else if self.set.fast_animation { 0.55 } else { 1.0 }
    }
    /// Selisih UTC di kota jadwal ibadah, dalam detik.
    pub fn place_offset(&self) -> i64 {
        let Some(p) = self.set.place.as_ref().filter(|_| self.set.worship == WorshipMode::Prayer) else { return clock::offset() };
        prayer::fixed_offset(&p.zone).or_else(|| zones::find(&p.zone).map(|z| z.offset(unix_ms() / 1000))).or_else(|| self.weather.as_ref().filter(|_| self.set.weather_place.is_none()).map(|w| w.offset)).unwrap_or_else(clock::offset)
    }
    pub fn worship_source(&self) -> Option<prayer::Source<'_>> {
        let s = &self.set;
        match s.worship {
            WorshipMode::Custom => Some(prayer::Source::Custom(&s.custom_times)),
            WorshipMode::Prayer => s.place.as_ref().map(|p| prayer::Source::Prayer(p, prayer::Rules { method: s.prayer_method, hanafi: s.hanafi_asr, corrections: &s.prayer_corrections })),
        }
    }
    pub fn worship(&self) -> Option<prayer::Around> {
        self.worship_source()?.around(unix_ms() / 1000, self.place_offset())
    }
    /// Kota untuk cuaca; bawaannya sama dengan kota salat.
    pub fn weather_city(&self) -> Option<&Place> {
        self.set.weather_place.as_ref().or(self.set.place.as_ref())
    }

    /// Mendengar tombol dari semua aplikasi hanya selama ada setelan yang memerlukannya.
    fn hear_keys(&self) {
        if self.resting {
            return;
        }
        let s = &self.set;
        window::hear_keys(self.win.hwnd, s.hud_caps_lock, s.space_preview || s.start_windows_key);
    }

    // ---------------------------------------------------------------- lingkaran utama

    pub fn run(&mut self) {
        let pace = window::Pace::new();
        while !self.quit {
            window::pump();
            while let Some(i) = window::next() {
                self.input(i);
            }
            if self.quit {
                break;
            }
            let now = self.now();
            self.step(now);
            let (moving, stale) = (self.moving(now), self.dirty);
            let fast = moving || self.parts.iter().flatten().any(|p| self.awake(p.name()) && p.moving(now));
            // Keadaan akhir setelah gerakannya selesai juga harus digambar, supaya jendelanya kembali kecil.
            if (self.dirty || moving || self.moved) && self.look != Look::Hidden {
                self.dirty = false;
                self.paint();
            }
            self.moved = moving;
            self.paint_options();
            self.tend_shade(stale, now);
            let fast = fast || self.shade_moving(now);
            let wait = if fast { 1000.0 / self.fps() - (self.now() - now) } else { self.wake(now) - self.now() };
            pace.wait(wait);
        }
        self.each_part(|p, a| p.quit(a));
        self.save_note();
        if let Some(s) = &self.screen {
            let _ = s.send(None);
        }
    }

    /// Bergerak secepat layarnya atau pilihan pengguna, dan paling cepat 60 saat hemat baterai.
    pub fn fps(&self) -> f64 {
        let wanted = self.set.fps.map_or(self.mon.hz as f64, f64::from);
        if self.stats.saver { wanted.min(60.0) } else { wanted }
    }

    fn moving(&self, now: f64) -> bool {
        [&self.tuck, &self.progress, &self.closed_h, &self.closed_w, &self.open_h, &self.fade, &self.slide, &self.glow].iter().any(|a| a.moving(now)) || now < self.pulse + PULSE.0 + PULSE.1 * 3.0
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
        if self.alert.is_some() {
            soon(self.alert_until);
        }
        if let Some(t) = self.note_copied {
            soon(t);
        }
        soon(self.again.0);
        if let Some(t) = self.tip.as_ref().filter(|t| !t.3) {
            soon(t.2);
        }
        if let Some((_, until)) = &self.hud {
            soon(*until);
        }
        if let Some(t) = self.options.as_ref().and_then(|o| o.wake(now)) {
            soon(t);
        }
        for p in self.parts.iter().flatten().filter(|p| self.awake(p.name())) {
            if let Some(t) = p.wake(self, now) {
                soon(t);
            }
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
        } else {
            if self.eyes_on {
                soon(self.eyes.next);
            }
            if now < 4000.0 {
                soon(now + 16.0); // selama sapaannya tampil
            }
            if let Some(t) = self.lyric_wake(now) {
                soon(t);
            }
            let shift = self.set.lyrics_offset_ms as i64;
            if let (Found::Ready(l), Some(t)) = (&self.lyrics, &self.track)
                && t.playing
                && let Some(next) = l.next_at(t.now(unix_ms()) + shift)
            {
                soon(now + ((next - t.now(unix_ms()) - shift) as f64 / t.rate).max(0.0) + 5.0);
            }
        }
        if let Some(left) = [self.timers.timer.ends, self.timers.pomodoro.clock.ends].into_iter().flatten().map(|e| e - unix_ms()).min() {
            soon(now + (left.rem_euclid(1000) + 2) as f64);
        }
        at.max(now)
    }

    /// Semua yang terjadi karena waktu berjalan.
    fn step(&mut self, now: f64) {
        if self.resting {
            return self.rest(now);
        }
        self.ctl.tick(now);
        if self.note_dirty.is_some_and(|t| now >= t) {
            self.save_note();
        }
        if self.alert.is_some() && now >= self.alert_until {
            // Jangan menghilang selagi dibaca.
            if self.mouse.is_some() {
                self.alert_until = now + 1500.0;
            } else {
                if let (false, Some(key)) = (self.alert_seen, self.alert.as_ref().map(|a| a.key)) {
                    self.miss(key);
                }
                self.next_alert(now);
            }
        }
        if now >= self.again.0 {
            let times = self.again.1 + 1;
            self.again = (if times >= 5 || self.hushed() { f64::MAX } else { now + 6000.0 }, times);
            tone::play(self.set.alert_sound, self.set.alert_volume);
        }
        // Yang menunggu karena peringatan sebelumnya ditinggalkan pindah halaman.
        if self.alert.is_none() && !self.alerts.is_empty() && !self.ctl.open && self.look != Look::Hidden && self.progress.at(now) <= 0.0 {
            self.next_alert(now);
        }
        if self.note_copied.is_some_and(|t| now >= t) {
            (self.note_copied, self.dirty) = (None, true);
        }
        if self.undo.as_ref().is_some_and(|u| now >= u.2) {
            self.undo = None;
            self.dirty = true;
        }
        if self.armed.as_ref().is_some_and(|a| now >= a.1 + 3000.0) {
            self.armed = None;
            self.dirty = true;
        }
        if self.hud.as_ref().is_some_and(|h| now >= h.1) {
            self.hud = None;
            self.dirty = true;
        }
        self.dirty |= self.tip.as_ref().is_some_and(|t| !t.3 && now >= t.2);
        self.each_part(|p, a| p.step(a, now));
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
        }
        self.refresh_idle(now);
        let height = match self.card() {
            Some(a) => pages::alert_height(&self.g, a, self.set.alert_style),
            None => pages::height(self) + pages::spare(self),
        };
        if height != self.open_h.to() {
            // Selagi mulai terbuka langsung memakai ukuran akhir, agar hanya ada satu gerakan.
            if self.progress.at(now) < 0.05 { self.open_h = Anim::still(height) } else { {
                let time = self.ms(240.0);
                self.open_h.go(now, height, time, Ease::Smooth)
            }}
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
        self.refresh_look(now);
        self.power(now);
        self.each_part(|p, a| p.second(a, now));
        self.refresh_glass();
        let (from, unix) = (self.prayed, unix_ms() / 1000);
        self.prayed = unix;
        // Lewat dari lima menit, misalnya karena laptop tidur, pengingatnya tidak lagi berguna.
        if unix - from < 300 {
            let (offset, early) = (self.place_offset(), self.set.prayer_early_minutes as i64);
            let due = self.worship_source().map_or(vec![], |s| s.due(offset, from, unix, early));
            for (time, soon) in due {
                self.call(time, soon, offset, now);
            }
        }
        if self.adzan.as_ref().is_some_and(Sound::over) {
            self.stop_adzan();
        }
        if self.ctl.open && self.page == Page::Weather || self.weather.is_some() && self.ctl.open && self.page == Page::Home {
            self.ensure_weather(false);
        }
    }

    /// Pengisi daya dipasang atau dilepas, dan baterai yang hampir habis.
    fn power(&mut self, now: f64) {
        let (s, before) = (self.stats, self.plugged.replace(self.stats.plugged));
        let Some(percent) = s.battery.filter(|_| self.set.hud_power) else { return };
        if before.is_some_and(|b| b != s.plugged) && !self.set.quiet_mode {
            let hud = if s.plugged { Hud::text("\u{E945}", lang::t("Mengisi daya")) } else { Hud::text("\u{E83F}", lang::t("Memakai baterai")) };
            self.show_hud(Hud { value: format!("{percent}%"), ..hud }, now);
        }
        // Sekali di 20% dan sekali di 10%, lalu diam sampai diisi lagi.
        if s.plugged || percent > 25 {
            self.warned = 100;
            return;
        }
        let limit = if percent <= 10 { 10 } else if percent <= 20 { 20 } else { 100 };
        if limit < self.warned {
            self.warned = limit;
            self.announce(Alert { warn: true, ..Alert::new("\u{E850}", lang::f("Baterai tinggal {0}%", &[&percent]), lang::t("Hubungkan pengisi daya.")) }, now);
        }
    }

    /// Waktu ibadah tiba, atau sebentar lagi tiba.
    fn call(&mut self, time: prayer::Time, soon: bool, offset: i64, now: f64) {
        let at = clock::hm(time.at + offset);
        let quiet = self.set.prayer_sound == PrayerSound::None;
        if soon {
            let title = lang::f("{0} menit lagi {1}", &[&self.set.prayer_early_minutes, &lang::t(&time.name)]);
            self.announce(Alert { sound: quiet.then_some(AlertSound::None), ..Alert::new("\u{E823}", title.clone(), at) }, now);
            return self.speak(&title, !quiet, false);
        }
        if !self.set.prayer_alerts {
            return;
        }
        let file = matches!(self.set.prayer_sound, PrayerSound::File | PrayerSound::Takbir) && std::path::Path::new(&self.set.prayer_sound_file).exists();
        let text = match &self.set.place {
            Some(p) if self.set.worship == WorshipMode::Prayer => format!("{at}  ·  {}", p.name),
            _ => at,
        };
        let title = lang::f("Waktunya {0}", &[&lang::t(&time.name)]);
        let actions = if file { vec![(lang::t("Hentikan suara"), ("app", "hentikan-suara", 0))] } else { vec![] };
        self.announce(Alert { sound: (quiet || file).then_some(AlertSound::None), actions, persistent: file, ..Alert::new("\u{E823}", title.clone(), text) }, now);
        self.speak(&title, self.set.prayer_sound == PrayerSound::Tone, file);
    }
    /// Mengucapkan pengingatnya bila diminta, lalu memutar azannya. `after_tone`: ada nada yang sedang berbunyi.
    fn speak(&mut self, text: &str, after_tone: bool, azan: bool) {
        self.stop_adzan();
        if self.hushed() {
            return;
        }
        if !self.set.prayer_voice {
            if azan {
                self.play_adzan();
            }
            return;
        }
        let (n, now, link) = (self.spoken.load(Relaxed), self.spoken.clone(), self.link.clone());
        let wait = Duration::from_millis(if after_tone { 1100 } else { 0 });
        speech::say_then(text, lang::code(), self.set.prayer_volume as f64 / 100.0, wait, move || now.load(Relaxed) == n, move || {
            if azan {
                link.send(News::Spoken(n));
            }
        });
    }
    fn play_adzan(&mut self) {
        let most = (self.set.prayer_sound == PrayerSound::Takbir).then_some(self.set.prayer_takbir_seconds as f64);
        self.adzan = Sound::play(&self.set.prayer_sound_file, self.set.prayer_volume as f64 / 100.0, most);
        if self.adzan.is_some() && self.set.prayer_pause_music && self.track.as_ref().is_some_and(|t| t.playing) {
            self.paused_music = true;
            self.play(player::Ask::Toggle);
        }
    }
    pub fn stop_adzan(&mut self) {
        self.spoken.fetch_add(1, Relaxed);
        if self.adzan.take().is_some() && std::mem::take(&mut self.paused_music) {
            self.play(player::Ask::Toggle);
        }
    }

    /// Timer dan Pomodoro yang habis.
    fn ring(&mut self, now: f64) {
        let (unix, plan) = (unix_ms(), self.plan());
        let timer = self.timers.timer.tick(unix);
        let phase = self.timers.pomodoro.tick(&plan, unix);
        if timer {
            let (desktop, minutes) = (self.set.pomodoro_desktop, (self.timers.timer.length + 30_000) / 60_000);
            let length = if minutes >= 60 && minutes % 60 == 0 { lang::f("{0} jam", &[&(minutes / 60)]) } else { lang::f("{0} menit", &[&minutes]) };
            let actions = vec![(lang::t("Tambah 5 menit"), ("app", "timer-tambah", 5))];
            self.announce(Alert { persistent: true, desktop, actions, pulse: true, ..Alert::new("\u{E916}", lang::t("Timer selesai"), lang::f("{0} sudah berlalu.", &[&length])) }, now);
        }
        if let Some(p) = phase {
            let text = match self.timers.pomodoro.phase {
                Phase::Focus => lang::f("Waktunya fokus {0} menit.", &[&plan.focus]),
                Phase::Short => lang::f("Jeda {0} menit.", &[&plan.short]),
                Phase::Long => lang::f("Jeda panjang {0} menit.", &[&plan.long]),
            };
            let title = lang::t(if p == Phase::Focus { "Sesi fokus selesai" } else { "Jeda selesai" });
            let sound = (!self.set.pomodoro_sound).then_some(AlertSound::None);
            let actions = if plan.auto { vec![] } else { vec![(lang::t("Mulai"), ("app", "pomodoro-mulai", 0))] };
            self.announce(Alert { sound, desktop: self.set.pomodoro_desktop, actions, pulse: true, ..Alert::new("\u{E916}", title, text) }, now);
        }
        if timer || phase.is_some() {
            self.store.save("waktu.json", &self.timers);
        }
    }

    /// Peringatan hanya dicatat: mode tenang, atau naskah prompter sedang berjalan.
    pub fn hushed(&self) -> bool {
        self.set.quiet_mode || self.part::<parts::prompter::Prompter>().is_some_and(|p| p.running())
    }
    /// Menawarkan pembatalan selama enam detik.
    pub fn offer_undo(&mut self, text: String, call: Call, now: f64) {
        self.undo = Some((text, Undo::Call(call), now + 6000.0));
        self.dirty = true;
    }
    pub fn announce(&mut self, mut a: Alert, now: f64) {
        let (hushed, hidden) = (self.hushed(), self.look == Look::Hidden);
        a.key = self.record(&a, hushed);
        // Dalam mode tenang, waktunya tetap berjalan tetapi tidak ada yang muncul atau berbunyi.
        if hushed {
            return;
        }
        if let (true, Some(t)) = (hidden || a.desktop, &self.tray) {
            t.tell(&a.title, &a.text);
        }
        // Selama layar penuh notch-nya tidak terlihat, jadi cukup Windows yang menampilkannya.
        if hidden {
            if a.repeat_sound {
                self.again = (now + 6000.0, 0);
            }
            tone::play(a.sound.unwrap_or(self.set.alert_sound), self.set.alert_volume);
            return self.miss(a.key);
        }
        self.alerts.push_back(a);
        if self.alert.is_none() {
            self.next_alert(now);
        }
    }
    /// Peringatan yang tampil sebagai kartu. Yang punya halaman sendiri digambar oleh halamannya.
    pub fn card(&self) -> Option<&Alert> {
        self.alert.as_ref().filter(|a| a.page.is_none())
    }
    fn next_alert(&mut self, now: f64) {
        self.alert = self.alerts.pop_front();
        self.again = (f64::MAX, 0);
        self.alert_seen = self.mouse.is_some();
        self.dirty = true;
        let Some((sound, persistent, repeat, page)) = self.alert.as_ref().map(|a| (a.sound, a.persistent, a.repeat_sound, a.page)) else {
            self.ctl.hold(self.focus.is_some(), now);
            if !self.ctl.pinned && self.mouse.is_none() {
                self.ctl.close();
            }
            return;
        };
        tone::play(sound.unwrap_or(self.set.alert_sound), self.set.alert_volume);
        self.blur(false);
        let long = match self.set.alert_duration {
            AlertDuration::Short => 4000.0,
            AlertDuration::Normal => 8000.0,
            AlertDuration::Long => 15_000.0,
        };
        self.alert_until = now + long * if persistent { 4.0 } else { 1.0 };
        self.pulse = if self.motion && self.alert.as_ref().is_some_and(|a| a.pulse) { now } else { f64::MIN };
        if repeat {
            self.again = (now + 6000.0, 0);
        }
        self.ctl.peek(now, 60_000.0);
        if let Some(page) = page {
            // Juga bila halamannya sedang tidak dipakai.
            (self.guest, self.show_all) = (Some(page), false);
            self.go(page);
        }
        self.ctl.hold(true, now);
    }

    fn opened(&mut self, now: f64) {
        self.was_open = self.ctl.open;
        let open = self.ctl.open;
        if open {
            self.tuck_notch(false, now);
        }
        let time = self.ms(if open { 420.0 } else { 280.0 });
        self.progress.go(now, if open { 1.0 } else { 0.0 }, time, if open { Ease::Springy } else { Ease::Smooth });
        self.dirty = true;
        if open {
            if !self.shown_pages().contains(&self.page) && self.guest != Some(self.page) {
                self.page = self.set.last_page;
            }
            self.entered(now);
        } else {
            self.blur(true);
            self.left_page();
            self.drag = None;
            self.pressed = None;
            // Waktu halaman ditutup, daftar hasil dan menu tidak perlu menunggu pengguna.
            (self.power_menu, self.armed, self.guest) = (false, None, None);
            // Dibuka lagi pada halaman pilihan pengguna, bukan yang sempat tampil sendiri.
            self.page = if self.set.remember_last_page { self.set.last_page } else { self.set.pages[0] };
        }
    }
    fn entered(&mut self, now: f64) {
        match self.page {
            Page::Control => {
                match &self.screen {
                    Some(s) => drop(s.send(None)),
                    None => self.screen = Some(brightness::start(self.link.clone())),
                }
                radio::run(self.link.clone(), None);
                self.ask_night(None);
                self.light = shell::light();
            }
            Page::Weather => self.ensure_weather(false),
            Page::Notes => {
                if self.notes.find(self.note).is_none() {
                    self.note = self.notes.items.first().map_or(0, |n| n.id);
                }
                self.load_note();
            }
            page => self.on_page(page, |p, a| p.opened(a, now)),
        }
    }
    fn on_page(&mut self, page: Page, f: impl FnOnce(&mut dyn Part, &mut App)) {
        if let Some(name) = self.page_part(page).map(|p| p.name()) {
            self.with_part(name, f);
        }
    }
    /// Menggambar ulang notch dan jendela Pengaturan.
    pub fn refresh(&mut self) {
        self.dirty = true;
        if let Some(o) = &mut self.options {
            o.stale();
        }
    }
    /// Membuka notch pada halaman ini, juga bila halamannya disembunyikan dari baris navigasi.
    pub fn open_page(&mut self, page: Page, now: f64) {
        if !self.has_page(page) {
            return;
        }
        if self.alert.is_some() {
            self.next_alert(now);
        }
        self.guest = Some(page);
        self.ctl.peek(now, 12_000.0);
        if self.look == Look::Hidden {
            self.refresh_look(now);
        }
        self.go(page);
        self.on_page(page, |p, a| p.selected(a, now));
    }
    /// Membuka sebentar tanpa diminta, misalnya karena ada kabar.
    pub fn peek_page(&mut self, page: Page, length: f64, now: f64) {
        if !self.ctl.open && self.alert.is_none() && self.look != Look::Hidden && self.shown_pages().contains(&page) {
            self.ctl.peek(now, length);
            self.page = page;
        }
    }
    /// Mouse sedang berada di atas notch.
    pub fn pointed(&self) -> bool {
        self.mouse.is_some()
    }
    /// Berkas sedang diseret di atas notch, atau baru keluar. Pesan mouse biasa tidak datang selama itu.
    pub fn hover(&mut self, inside: bool, now: f64) {
        if inside {
            self.ctl.entered(now);
        } else if self.mouse.is_none() {
            self.ctl.left(now);
        }
    }
    /// Seretannya dilepas di atas notch, jadi letak mouse-nya diikuti lagi.
    pub fn hover_ended(&mut self, now: f64) {
        self.mouse = Some(self.win.cursor());
        self.win.track(true);
        self.ctl.entered(now);
    }
    pub fn is_open(&self, page: Page) -> bool {
        self.ctl.open && self.page == page && self.card().is_none() || self.shade_page() == Some(page) || self.elsewhere() && self.page == page
    }
    /// Selama benar, notch tidak menutup sendiri.
    pub fn hold(&mut self, on: bool, now: f64) {
        self.ctl.hold(on, now);
    }
    /// Melepas `hold`, kecuali masih ada peringatan atau kolom ketik yang menahannya.
    pub fn release(&mut self, now: f64) {
        self.ctl.hold(self.alert.is_some() || self.focus.is_some(), now);
    }
    pub fn notch_open(&self) -> bool {
        self.ctl.open
    }
    pub fn hwnd(&self) -> Handle {
        self.win.hwnd
    }
    /// Menjalankan pilihan daya yang sudah disetujui.
    pub fn power_now(&mut self, d: Daya) {
        self.save_note();
        self.ctl.close();
        if cfg!(test) {
            return;
        }
        match d {
            Daya::Lock => shell::lock(),
            Daya::Sleep => shell::sleep(),
            Daya::SignOut => shell::sign_out(),
            Daya::Restart => shell::restart(),
            Daya::ShutDown => shell::shut_down(),
        }
    }
    /// Notch tertutup ikut menyingkir ke atas bersama bar yang bersembunyi.
    pub fn tuck_notch(&mut self, on: bool, now: f64) {
        let on = on && !self.ctl.open && self.look != Look::Hidden;
        let to = if on { 1.0 } else { 0.0 };
        if self.tuck.to() != to {
            self.tuck.go(now, to, self.ms(if on { 180.0 } else { 245.0 }), if on { Ease::Smooth } else { Ease::Springy });
            self.dirty = true;
        }
    }
    /// Notch-nya sedang dipakai atau memberi kabar, jadi bar di layar yang sama tetap tampil.
    pub fn keeps_bar(&self, now: f64) -> bool {
        self.look != Look::Hidden && (self.ctl.open || self.mouse.is_some() || self.grab.is_some() || self.hud.as_ref().is_some_and(|h| now < h.1) || self.greeting(now) || self.alert.is_some())
    }
    /// Menaruh jendela ini tepat di bawah notch, supaya notch-nya tidak tertutup.
    pub fn behind_notch(&self, hwnd: Handle) {
        window::place_below(hwnd, self.win.hwnd);
    }
    /// Notch tidak terlihat, misalnya karena ada aplikasi satu layar penuh.
    pub fn hidden(&self) -> bool {
        self.look == Look::Hidden
    }
    /// Mata notch terpejam selama kata sandi diketik.
    pub fn shut_eyes(&mut self, on: bool) {
        let now = self.now();
        self.eyes.shut_for(on, now, self.ms(if on { 170.0 } else { 260.0 }));
        self.dirty = true;
    }
    /// Saluran ke pengatur volume.
    pub fn audio_to(&self) -> Option<Sender<audio::Ask>> {
        self.audio.clone()
    }
    pub fn read_radios(&self) {
        radio::run(self.link.clone(), None);
        self.ask_night(None);
    }
    /// Membaca cahaya malam, setelah mengubahnya bila diminta. Terpisah dari radionya, yang bisa butuh beberapa detik untuk dibaca.
    fn ask_night(&self, to: Option<bool>) {
        let link = self.link.clone();
        if !cfg!(test) {
            std::thread::spawn(move || {
                let done = to.map(night::set);
                link.send(News::Night(night::on(), done));
            });
        }
    }
    /// Mengubah radio dari ubinnya. Ubinnya baru berganti setelah perangkatnya benar-benar berubah, dan tidak menerima klik selama itu.
    fn turn(&mut self, c: Change) {
        let module = pages::control::turned_by(c);
        if !self.turning.contains(&module) {
            self.turning.push(module);
            self.change_radio(c);
        }
    }
    /// Ubinnya menerima klik lagi, dan yang ditolak sistemnya dikabarkan.
    fn turned(&mut self, module: ControlModule, done: bool, now: f64) {
        self.turning.retain(|m| *m != module);
        if !done {
            let text = lang::f("Windows menolak mengubah {0}", &[&lang::t(pages::control::module_name(module))]);
            self.show_hud(Hud { warn: true, ..Hud::text("\u{E783}", text) }, now);
        }
    }
    pub fn change_radio(&self, c: Change) {
        // Tes tidak boleh menyentuh Wi-Fi dan Bluetooth komputer ini.
        if !cfg!(test) {
            radio::run(self.link.clone(), Some(c));
        }
    }
    /// Ada permainan, video, atau presentasi satu layar penuh.
    pub fn fullscreen(&self) -> bool {
        window::fullscreen(&self.mon).is_some()
    }
    pub fn monitor(&self) -> &Monitor {
        &self.mon
    }
    pub fn store(&self) -> &Store {
        &self.store
    }
    pub fn field(&self, id: FieldId) -> &str {
        self.fields.get(&id).map_or("", |f| &f.text)
    }
    pub fn set_field(&mut self, id: FieldId, text: &str) {
        self.fields.entry(id).or_default().set(text);
        self.dirty = true;
    }
    /// Menggambar ulang notch saja.
    pub fn redraw(&mut self) {
        self.dirty = true;
    }
    /// Geseran sebuah daftar sekarang, dan menggesernya dari dalam fitur.
    pub fn scrolled_to(&self, id: ScrollId) -> f32 {
        self.scrolls.get(&id).copied().unwrap_or(0.0)
    }
    /// Menggulir daftar yang batangnya sedang diseret ke letak mouse.
    fn drag_bar(&mut self, y: f32) {
        let Some((id, held)) = self.bar else { return };
        let Some(s) = self.scrolled.iter().find(|s| s.id == id && s.bar > 0.0) else { return };
        let at = (y - held - s.area.y) / (s.area.h - s.bar).max(1.0) * s.most;
        self.scroll_to(id, at.clamp(0.0, s.most));
    }
    pub fn scroll_to(&mut self, id: ScrollId, at: f32) {
        self.scrolls.insert(id, at);
        self.dirty = true;
    }
    pub fn media(&self, a: player::Ask) {
        self.play(a);
    }
    fn left_page(&mut self) {
        let now = self.now();
        self.show_all = false;
        self.on_page(self.page, |p, a| p.closed(a, now));
        if self.page == Page::Notes {
            self.save_note();
            let pinned: Vec<u64> = self.notes.items.iter().map(|n| n.id).filter(|id| self.note_on_desk(*id)).collect();
            self.notes.tidy(|id| pinned.contains(&id));
        }
        if self.page == Page::Tasks {
            quick::forget();
        }
    }

    // ---------------------------------------------------------------- menggambar

    /// Skala notch dalam piksel layar.
    pub fn k(&self) -> f32 {
        scale(self.set.scale_percent as u32, self.mon.w as f32 / self.mon.dpi) * self.mon.dpi
    }
    pub fn closed_height(&self) -> f32 {
        crate::notch::closed_height(&self.set, self.mon.primary, self.k() / self.mon.dpi)
    }
    /// Isi panel sedikit dikecilkan bila diringkas.
    fn compact(&self) -> f32 {
        if self.set.compact_notch { 0.88 } else { 1.0 }
    }
    /// Jarak dari tepi atas layar untuk gaya melayang.
    fn top(&self) -> f32 {
        if self.set.style == NotchStyle::Floating { self.set.top_margin as f32 } else { 0.0 }
    }
    /// Geseran dari tengah layar yang masih menyisakan tempat untuk panelnya.
    pub fn offset(&self, wanted: f32) -> f32 {
        let most = ((self.mon.w as f32 / self.mon.dpi - PANEL_WIDTH * self.k() / self.mon.dpi) / 2.0).max(0.0);
        if wanted.abs() < 12.0 { 0.0 } else { wanted.clamp(-most, most) }
    }
    /// Titik tengah notch di layar, dalam piksel.
    fn middle(&self) -> i32 {
        let wanted = self.grab.map_or(self.set.notch_offset as f32, |g| if g.2 { g.1 + (window::cursor().0 - g.0) as f32 / self.mon.dpi } else { g.1 });
        self.mon.left + self.mon.w / 2 + (self.offset(wanted) * self.mon.dpi).round() as i32
    }

    fn paint(&mut self) {
        let now = self.now();
        let (p, k, c, top) = (self.progress.at(now), self.k(), self.compact(), self.top());
        let small = !self.ctl.open && p <= 0.0;
        let (w, h) = if small {
            (self.closed_w.to().max(self.closed_w.at(now)) + 20.0, self.closed_h.to().max(self.closed_h.at(now)))
        } else {
            (PANEL_WIDTH + 40.0, self.open_h.at(now).max(self.open_h.to()) * c + BOUNCE)
        };
        let (pw, ph) = ((w * k).ceil() as i32, ((h + top) * k).ceil() as i32);
        if self.surface.as_ref().is_none_or(|s| s.w != pw || s.h != ph) {
            self.surface = None; // yang lama dilepas dulu, supaya tidak ada dua sekaligus
            self.surface = Surface::new(pw, ph).ok();
        }
        let Some(surface) = self.surface.take() else { return };
        if self.draw(&surface, now, p, k).is_err() {
            // Sasaran gambarnya hilang, misalnya setelah layar berganti: dibuat ulang.
            if let Ok(g) = Gfx::new() {
                self.g = g;
            }
            self.dirty = true;
        } else {
            self.win.present(&surface, self.middle() - pw / 2, self.mon.roof);
        }
        self.surface = Some(surface);
    }

    /// Tiga denyut pelan setelah notch selesai terbuka, supaya peringatannya terlihat dari ujung mata.
    fn beat(&self, now: f64) -> f32 {
        let at = (now - self.pulse - PULSE.0) / PULSE.1;
        if (0.0..3.0).contains(&at) { 1.0 + 0.015 * (1.0 - (at * std::f64::consts::TAU).cos()) as f32 } else { 1.0 }
    }
    fn draw(&mut self, s: &Surface, now: f64, p: f32, k: f32) -> crate::gfx::Result<()> {
        self.draw_once(s, now, p, k)?;
        // Batang gulir yang baru muncul atau hilang mengubah lebar isinya.
        if self.g.resized.take() { self.draw_once(s, now, p, k) } else { Ok(()) }
    }
    fn draw_once(&mut self, s: &Surface, now: f64, p: f32, k: f32) -> crate::gfx::Result<()> {
        let k = k * self.beat(now);
        // Huruf buramnya dilukis ke gambar tersendiri, jadi disiapkan sebelum notch-nya mulai dilukis.
        if self.page == Page::Music && p > 0.0 {
            self.prepare_lyrics(k * self.compact(), self.now());
        }
        let g = &self.g;
        g.begin(s)?;
        let away = self.tuck.at(now) * (self.top() + self.closed_h.at(now).max(64.0) + 3.0);
        let (c, top, mid) = (self.compact(), self.top() - away, s.w as f32 / 2.0);
        let (cw, ch, oh) = (self.closed_w.at(now), self.closed_h.at(now), self.open_h.at(now) * c);
        let width = (cw + (PANEL_WIDTH * c - cw) * p).max(0.0);
        // Tingginya sedikit menyusul lebarnya, jadi notch terasa mengalir turun, bukan sekadar membesar.
        let grow = if p > 0.0 && p < 1.0 { p.powf(1.3) } else { p };
        let height = (ch + (oh - ch) * grow).max(0.0);
        let glow = self.glow.at(now);
        let shape = rect(-width / 2.0, 0.0, width, height);
        g.place(k, mid, top * k);
        let skin = self.skin((glow > 0.0).then(|| self.glow_of.fade(glow)));
        g.notch(shape, p, &skin);

        let closed = (1.0 - p * 4.0).clamp(0.0, 1.0);
        if closed > 0.0 {
            g.clip(shape);
            g.alpha.set(closed);
            let (w, h) = (self.closed_w.to(), self.closed_h.to());
            self.paint_idle(g, rect(-w / 2.0, 0.0, w, h), now, &self.eyes);
            g.unclip();
        }
        let shown = ((p - 0.55) / 0.45).clamp(0.0, 1.0);
        let (mut out, mut fields, mut rights, mut tip) = ((vec![], vec![]), vec![], vec![], None);
        if shown > 0.0 {
            // Isinya ikut tumbuh dari tepi atas bersama bentuknya.
            let z = k * c * (0.92 + 0.08 * p.clamp(0.0, 1.0));
            let (ox, oy, tall) = (mid - PANEL_WIDTH / 2.0 * z, top * k, self.open_h.to());
            g.place(k, mid, oy);
            g.clip(shape);
            g.place(z, ox, oy);
            g.alpha.set(shown);
            let mouse = self.mouse.filter(|_| self.ctl.open && self.drag.is_none()).map(|(x, y)| ((x - ox) / z, (y - oy) / z));
            let th = match &self.cover {
                Some((_, c)) if glow > 0.5 => self.th.tinted(*c),
                _ => self.th,
            };
            // Seperti versi C#, letak dan tinggi isinya dibulatkan ke piksel layar sebelum notch-nya diperkecil. Foto C# dibuat di skala 1.
            let mut ui = Ui::new(g, th, mouse, self.pressed.clone(), &self.scrolls).rounded(if cfg!(test) { 1.0 } else { self.dpi() });
            if let Some(a) = self.card() {
                let image = match &a.image {
                    Some(Badge::App(target)) => icons::get(&self.link, "app", target, 56),
                    Some(Badge::Shot(p)) => Some(p.clone()),
                    None => None,
                };
                pages::alert(&mut ui, a, image.as_deref(), self.set.alert_style, rect(0.0, 0.0, PANEL_WIDTH, tall));
            } else {
                pages::header(self, &mut ui);
                if let Some(t) = self.part::<parts::tour::Tour>() {
                    t.point_out(self, &ui, now);
                }
                g.alpha.set(shown * self.fade.at(now));
                g.place(z, ox + self.slide.at(now) * z, oy);
                pages::paint(self, &mut ui, rect(0.0, HEADER, PANEL_WIDTH, tall - HEADER - pages::spare(self)));
                if let Some((text, ..)) = &self.undo {
                    pages::undo(&mut ui, text, rect(0.0, tall - 65.3, PANEL_WIDTH, 41.3));
                }
            }
            // Waktunya dihitung sejak mouse masuk ke daerah itu, bukan sejak gambar terakhir.
            tip = ui.tip.take().filter(|_| self.pressed.is_none()).map(|(r, text, wait)| {
                let at = self.tip.as_ref().filter(|t| (t.0, &t.1) == (r, &text)).map_or(now + wait, |t| t.2);
                (r, text, at, now >= at)
            });
            if let (Some((_, text, _, true)), Some(m)) = (&tip, ui.mouse) {
                pages::tip(&ui, text, m, rect(0.0, 0.0, PANEL_WIDTH, tall));
            }
            out = (ui.hits, ui.scrolled);
            (fields, rights) = (ui.fields, ui.rights);
            // Indikator melayang di atas notch yang terbuka.
            if let Some((h, _)) = self.hud.as_ref().filter(|h| now < h.1) {
                g.place(z, ox, oy);
                let w = h.width(g, Txt::new(13.0, self.th.fg).bold());
                let pill = rect((PANEL_WIDTH - w) / 2.0, 8.0, w, 34.0);
                g.fill(pill, 16.0, self.th.panel);
                h.paint(g, &self.th, pill);
            }
            g.place(k, mid, oy);
            g.unclip();
        }
        g.end()?;
        (self.hits, self.scrolled) = out;
        (self.fields_at, self.rights, self.tip) = (fields, rights, tip);
        Ok(())
    }

    /// Warna, butiran, dan kaca notch menurut pengaturan. Letak kacanya dihitung dari titik tengah atas notch.
    pub fn skin(&self, glow: Option<Color>) -> Skin<'_> {
        let s = &self.set;
        let k = self.k();
        let glass = self.glass.as_ref().filter(|_| s.backdrop == NotchBackdrop::Glass).map(|g| {
            let left = (self.mon.left - self.middle()) as f32 / k;
            let up = (self.mon.roof - self.mon.top) as f32 / k;
            (g, rect(left, -self.top() - up, self.mon.w as f32 / k, self.mon.h as f32 / k))
        });
        let share = match &glass {
            Some((g, _)) => self.th.tint_over(wallpaper::tone(g), s.glass_tint as f32 / 100.0),
            None => s.opacity_percent as f32 / 100.0,
        };
        Skin { floating: s.style == NotchStyle::Floating, closed: self.closed_height(), top: self.th.surface.fade(share), bottom: self.th.bottom.fade(share), glow: glow.map(|c| c.fade(share * if glass.is_some() { 0.85 } else { 1.0 })), grain: s.surface_grain, glass }
    }

    /// Menyiapkan wallpaper yang diburamkan bila gaya kaca dipakai dan wallpapernya berganti.
    fn refresh_glass(&mut self) {
        if self.set.backdrop != NotchBackdrop::Glass {
            (self.glass, self.glass_of) = (None, String::new());
            return;
        }
        let path = wallpaper::path();
        let blur = self.set.glass_blur;
        let key = format!("{path}|{blur}|{:?}", std::fs::metadata(&path).and_then(|m| m.modified()).ok());
        if key != self.glass_of {
            self.glass_of = key.clone();
            let (link, size) = (self.link.clone(), (self.mon.w, self.mon.h));
            std::thread::spawn(move || {
                crate::win::com_shared();
                let picture = wallpaper::blurred(&path, size, blur);
                link.send(News::Glass(key, picture));
            });
        }
    }

    /// Selama liriknya tampil, latar notch mengikuti warna sampul lagunya.
    fn glows(&mut self, now: f64) {
        let shown = if self.ctl.open { self.page == Page::Music && self.alert.is_none() && self.track.is_some() && !self.show_all } else { self.has_song(now) };
        let want = if shown && self.cover.is_some() && self.set.lyrics_glow { 1.0 } else { 0.0 };
        if let (true, Some((_, c))) = (want > 0.0, &self.cover) {
            self.glow_of = self.th.glow(*c);
        }
        if want != self.glow.to() {
            let time = self.ms(420.0);
            self.glow.go(now, want, time, Ease::Smooth);
            self.dirty = true;
        }
    }

    // ---------------------------------------------------------------- masukan

    /// Skala dan tepi kiri panel, untuk menerjemahkan posisi mouse.
    fn panel(&self) -> (f32, f32) {
        let (k, c) = (self.k(), self.compact());
        let w = ((PANEL_WIDTH + 40.0) * k).ceil();
        (k * c, w / 2.0 - PANEL_WIDTH / 2.0 * k * c)
    }
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        if let Some((z, ox, oy)) = self.view {
            return ((x - ox) / z, (y - oy) / z);
        }
        let (z, ox) = self.panel();
        ((x - ox) / z, (y - self.top() * self.k()) / z)
    }
    /// Yang digambar terakhir bisa diklik: notch terbuka, atau ini panel samping.
    fn live(&self) -> bool {
        self.ctl.open || self.elsewhere()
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
                    self.alert_seen = true;
                }
                self.win.track(true);
                self.mouse = Some((x, y));
                self.dirty |= self.ctl.open;
                if let Some(g) = &mut self.grab {
                    g.2 |= (window::cursor().0 - g.0).abs() >= 6;
                    self.dirty |= g.2;
                    return;
                }
                if let (Some(Act::Part(name, what, n)), Some((px, py))) = (self.pressed.clone(), self.pressed_at)
                    && (x - px).abs().max((y - py).abs()) >= window::drag_distance()
                {
                    self.pressed_at = None;
                    let mut taken = false;
                    self.with_part(name, |p, a| taken = p.dragged(a, what, n, now));
                    if taken {
                        // Tombolnya dilepas entah di mana; bila masih di sini, gerakan berikutnya mengabarkannya.
                        self.pressed = None;
                        return self.leave(self.now());
                    }
                }
                let m = self.at(x, y);
                // Baris atasnya bisa digeser selama posisinya tidak dikunci.
                let top = self.ctl.open && !self.set.notch_locked && self.card().is_none() && m.1 <= HEADER;
                window::cursor_over(self.hwnd(), if top { window::Shape::Sideways } else { self.cursor_at(m) });
                if self.bar.is_some() {
                    self.drag_bar(m.1);
                } else if let Some(d) = &mut self.drag {
                    d.value = Ui::slide_at(d.area, m.0);
                    self.slid();
                } else if let (Some(Act::Focus(id)), true) = (self.pressed.clone(), self.focus.is_some()) {
                    self.point(id, m, true);
                }
            }
            Input::Right(x, y) => {
                let m = self.at(x as f32, y as f32);
                if let Some(h) = self.rights.iter().rev().find(|h| h.area.has(m)).cloned().filter(|_| self.live()) {
                    self.act(h.act);
                } else if let Some(Act::Focus(id)) = self.hit(m).filter(|_| self.live() && !self.elsewhere()).map(|h| h.act) {
                    self.field_menu(id, m);
                }
            }
            Input::Leave => self.leave(now),
            Input::Down(x, y) => {
                let m = self.at(x as f32, y as f32);
                let hit = self.hit(m).filter(|_| self.live());
                self.pressed = hit.as_ref().map(|h| h.act.clone());
                self.pressed_at = Some((x as f32, y as f32));
                self.dirty = true;
                let Some(h) = hit else {
                    self.blur(true);
                    if !self.elsewhere() && !self.set.notch_locked && self.card().is_none() && (!self.ctl.open || m.1 <= HEADER) {
                        self.grab = Some((window::cursor().0, self.offset(self.set.notch_offset as f32), false));
                    }
                    return;
                };
                match h.act {
                    Act::Bar(id) => self.bar = Some((id, m.1 - h.area.y)),
                    Act::Volume | Act::Brightness | Act::Seek | Act::PartSlide(..) => {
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
                if let Some(g) = self.grab
                    && g.2
                {
                    self.set.notch_offset = self.offset(g.1 + (window::cursor().0 - g.0) as f32 / self.mon.dpi).round() as i32;
                    self.grab = None;
                    self.save();
                    return;
                }
                self.grab = None;
                if self.bar.take().is_some() {
                    return;
                }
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
                let hit = self.hit(self.at(x as f32, y as f32)).filter(|_| self.live());
                match (pressed, hit) {
                    (Some(a), Some(h)) if h.act == a => self.act(a),
                    (None, _) if !self.elsewhere() => self.ctl.clicked(now),
                    _ => {}
                }
            }
            Input::Wheel(by) => self.wheel(by),
            Input::Key(k) => self.key(VIRTUAL_KEY(k)),
            Input::Char(c) => self.char(c),
            Input::Blur if self.edit_menu_open() => {}
            Input::Blur => self.blur(false),
            Input::Pane(p) => self.options_input(p),
            Input::Foreground(hwnd) => {
                self.shade_left(hwnd, now);
                self.each_part(|p, a| p.foreground(a, hwnd, now));
            }
            Input::Shell(what, hwnd) => self.each_part(|p, a| p.shell(a, what, hwnd, now)),
            Input::Explorer => self.each_part(|p, a| p.explorer(a, now)),
            Input::Layer(id, pane) => {
                let mut done = self.menu_input(id, pane) || self.shade_input(id, pane, now);
                self.each_part(|p, a| done = done || p.layer(a, id, pane, now));
            }
            Input::Caps => {
                if self.set.hud_caps_lock {
                    self.show_hud(Hud::text("\u{E84B}", lang::t(if window::caps_on() { "Caps Lock aktif" } else { "Caps Lock mati" })), now);
                }
            }
            Input::Hotkey(n) => self.order(("pintasan", "tekan", n as i64)),
            Input::Raw(key, down) => self.each_part(|p, a| p.raw_key(a, key, down, now)),
            Input::Look => {
                self.motion = window::animates();
                if let Some(t) = &mut self.tray {
                    t.paint();
                }
                if self.light != shell::light() {
                    self.restyle();
                }
                self.refresh_glass();
                self.each_part(|p, a| p.display(a, now));
            }
            Input::Display => {
                self.mon = window::monitor(&self.set.notch_monitor);
                self.surface = None;
                self.dirty = true;
                if let Some(t) = &self.tray {
                    t.again();
                }
                self.each_part(|p, a| p.display(a, now));
            }
            Input::News => {
                while let Ok(n) = self.news.try_recv() {
                    self.heard(n, now);
                }
            }
            Input::Show => self.reveal(now),
            Input::Tray(window::TRAY_LEFT) => self.ctl.toggle_pin(),
            Input::Tray(window::TRAY_RIGHT) => parts::tray::open(self),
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
        let Some((x, y)) = self.mouse.filter(|_| self.live()) else { return };
        let (m, now, mut done) = (self.at(x, y), self.now(), false);
        self.on_page(self.page, |p, a| done = p.wheel(a, m, by, now));
        if done {
            self.dirty = true;
            return;
        }
        if let Some(s) = self.scrolled.iter().rev().find(|s| s.area.has(m)) {
            let at = self.scrolls.entry(s.id).or_default();
            *at = (*at - by * 48.0).clamp(0.0, s.most);
            self.dirty = true;
            return;
        }
        match self.hit(m).map(|h| h.act) {
            Some(Act::Volume) => self.set_volume(self.volume.unwrap_or(0.0) + by * 0.02),
            Some(Act::Brightness) => self.set_brightness(self.brightness.unwrap_or(0) as f32 / 100.0 + by * 0.02),
            Some(Act::Focus(id)) if self.lines(id) => {
                let (room, size) = (self.room(id), self.box_of(id).size);
                if let Some(f) = self.fields.get_mut(&id) {
                    let most = self.g.measure(&f.text, Txt { size, ..note_text() }, room.w).1 - room.h;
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
            Act::PartSlide(name, what) => self.order((name, what, (v * 10_000.0).round() as i64)),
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
    pub fn set_volume(&mut self, v: f32) {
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

    fn box_of(&self, id: FieldId) -> Drawn {
        self.fields_at.iter().find(|f| f.id == id).copied().unwrap_or(Drawn { id, area: rect(0.0, 0.0, 300.0, 40.0), lines: false, size: 14.0, pad: 15.5, rise: 0.0, tail: 0.0, face: Face::Display })
    }
    /// Kolomnya berbaris banyak.
    fn lines(&self, id: FieldId) -> bool {
        self.box_of(id).lines
    }
    /// Daerah teks di dalam kolomnya.
    fn room(&self, id: FieldId) -> Rect {
        self.box_of(id).room()
    }
    fn layout(&self, id: FieldId) -> Option<crate::gfx::Layout> {
        let (f, d) = (self.fields.get(&id)?, self.box_of(id));
        let text = if secret(id) { f.masked().text } else { f.text.clone() };
        self.g.layout(&text, &Txt { size: d.size, face: d.face, ..note_text() }, if d.lines { self.room(id).w } else { 100_000.0 }, 100_000.0).ok()
    }

    pub fn focus_on(&mut self, id: FieldId) {
        self.typed = self.now();
        let here = !self.elsewhere();
        if self.focus.is_none() && here {
            self.previous = window::foreground();
            self.win.typing(true);
        }
        self.focus = Some(id);
        self.fields.entry(id).or_default();
        let now = self.now();
        if here {
            self.ctl.hold(true, now);
        }
        self.dirty = true;
    }
    pub fn blur(&mut self, back: bool) {
        if self.focus.take().is_none() {
            return;
        }
        self.dirty = true;
        if self.elsewhere() {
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
        let (room, lines) = (self.room(id), self.lines(id));
        let Some(l) = self.layout(id) else { return };
        let Some(f) = self.fields.get_mut(&id) else { return };
        let (x, y) = if lines { (m.0 - room.x, m.1 - room.y + f.shift) } else { (m.0 - room.x + f.shift, 5.0) };
        if secret(id) {
            let mut m = f.masked();
            m.point(&l, x, y, extend);
            f.follow_mask(&m);
        } else {
            f.point(&l, x, y, extend);
        }
        self.typed = self.now();
    }

    fn key(&mut self, k: VIRTUAL_KEY) {
        let Some(id) = self.focus else { return };
        let (ctrl, shift) = (window::held(VK_CONTROL), window::held(VK_SHIFT));
        let lines = self.lines(id);
        if let FieldId::Part(name) = id {
            let (now, mut done) = (self.now(), false);
            self.with_part(name.split('.').next().unwrap_or(name), |p, a| done = p.key(a, id, k.0, now));
            if done {
                self.dirty = true;
                return;
            }
        }
        if k == VK_ESCAPE {
            self.blur(true);
            if self.editing.take().is_some() {
                self.fields.entry(FieldId::Task).or_default().set("");
            } else if matches!(id, FieldId::Part(_)) {
                self.leave_notch();
            }
            return;
        }
        if k == VK_RETURN && !lines {
            match id {
                FieldId::Part(name) => {
                    let now = self.now();
                    self.with_part(name.split('.').next().unwrap_or(name), |p, a| p.submit(a, id, now));
                }
                FieldId::Task => self.save_task(),
                _ => {}
            }
            return;
        }
        let layout = if k == VK_UP || k == VK_DOWN { self.layout(id) } else { None };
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
            VK_RETURN => return self.insert(id, "\n"),
            VK_A if ctrl => f.all(),
            VK_C | VK_X | VK_V if ctrl => return self.clip_field(k),
            _ => return,
        }
        let changed = f.text.len() != before;
        self.edited(id, changed);
    }
    /// Menyalin, memotong, atau menempel di kolom yang sedang diketik.
    fn clip_field(&mut self, k: VIRTUAL_KEY) {
        let (Some(id), hwnd) = (self.focus, self.win.hwnd) else { return };
        if k == VK_V {
            return self.insert(id, &shell::paste(hwnd));
        }
        let f = self.fields.entry(id).or_default();
        if secret(id) || f.chosen().is_empty() {
            return;
        }
        shell::copy(hwnd, f.chosen());
        if k == VK_X {
            f.insert("", MOST_TEXT);
        }
        self.edited(id, k == VK_X);
    }
    /// Menaruh kursor di titik yang diklik kanan; benar bila ada yang terpilih dan boleh disalin.
    fn aim_menu(&mut self, id: FieldId, m: (f32, f32)) -> bool {
        self.focus_on(id);
        let marks = self.fields[&id].marks();
        self.point(id, m, false);
        let f = self.fields.entry(id).or_default();
        f.keep(marks);
        !secret(id) && !f.chosen().is_empty()
    }
    fn field_menu(&mut self, id: FieldId, m: (f32, f32)) {
        let copies = self.aim_menu(id, m);
        self.open_edit_menu(self.th, copies, move |a, k| {
            a.focus_on(id);
            a.clip_field(k);
        });
    }
    /// Menu kolom teksnya tertutup. Bila fokusnya pindah ke jendela lain, kolomnya ikut ditinggalkan.
    pub fn edit_menu_closed(&mut self) {
        let front = window::foreground();
        if cfg!(test) {
            return;
        }
        if front != self.win.hwnd {
            self.blur(false);
        }
        if self.options.as_ref().is_some_and(|o| o.left(front)) {
            self.options_input(window::Pane::Blur);
        }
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
        self.insert(id, &text);
    }

    /// Menyisipkan teks sebanyak yang masih muat di kolomnya.
    fn insert(&mut self, id: FieldId, text: &str) {
        let (lines, mut most) = (self.lines(id), None);
        if let FieldId::Part(name) = id {
            self.with_part(name.split('.').next().unwrap_or(name), |p, _| most = p.most(id));
        }
        let text = if lines { text.to_owned() } else { text.replace('\n', " ") };
        let f = self.fields.entry(id).or_default();
        match most {
            // Batas dari fiturnya dihitung dalam huruf, karena banyaknya juga diperlihatkan ke pengguna.
            Some(most) => {
                let room = most.saturating_sub(f.text.chars().count() - f.chosen().chars().count());
                f.insert(&text.chars().take(room).collect::<String>(), usize::MAX);
            }
            None => f.insert(&text, if lines { MOST_TEXT } else { 300 }),
        }
        self.edited(id, true);
    }

    /// Setelah kursornya bergerak atau isinya berubah.
    fn edited(&mut self, id: FieldId, changed: bool) {
        let now = self.now();
        self.typed = now;
        self.dirty = true;
        let (room, layout) = (self.room(id), self.layout(id));
        let lines = self.lines(id);
        if let (Some(l), Some(f)) = (layout, self.fields.get_mut(&id)) {
            if secret(id) {
                let mut m = f.masked();
                m.follow(&l, room.w, room.h, lines);
                f.follow_mask(&m);
            } else {
                f.follow(&l, room.w, room.h, lines);
            }
        }
        if changed {
            match id {
                FieldId::Note => self.note_dirty = Some(now + 600.0),
                FieldId::Part(name) => self.with_part(name.split('.').next().unwrap_or(name), |p, a| p.edited(a, id, now)),
                FieldId::Task => {}
            }
        }
    }
    /// Menggambar kolom ketik dengan isi dan fokusnya yang sekarang.
    pub fn paint_field(&self, ui: &mut Ui, r: Rect, id: FieldId, hint: &str, lines: bool) {
        let plain = Field::default();
        let f = self.fields.get(&id).unwrap_or(&plain);
        let hidden = f.masked();
        ui.field(r, id, if secret(id) { &hidden } else { f }, hint, self.focus == Some(id), self.caret_on(), lines);
    }
    /// Kolom satu baris dengan ukuran huruf dan jarak tepi sendiri.
    pub fn paint_field_sized(&self, ui: &mut Ui, r: Rect, id: FieldId, hint: &str, size: f32, pad: f32) {
        let plain = Field::default();
        let f = self.fields.get(&id).unwrap_or(&plain);
        let hidden = f.masked();
        ui.field_at(Drawn { id, area: r, lines: false, size, pad, rise: 0.0, tail: 0.0, face: Face::Display }, if secret(id) { &hidden } else { f }, hint, self.focus == Some(id), self.caret_on());
    }
    /// Kolom satu baris tanpa latar dan bingkai, untuk jendela yang isinya memang hanya kolom itu.
    pub fn paint_field_bare(&self, ui: &mut Ui, r: Rect, id: FieldId, hint: &str, size: f32) {
        let (plain, ink) = (Field::default(), ui.th.fg);
        let f = self.fields.get(&id).unwrap_or(&plain);
        ui.field_text(Drawn { id, area: r, lines: false, size, pad: 3.5, rise: 0.0, tail: 0.0, face: Face::Display }, f, hint, self.focus == Some(id), self.caret_on().then_some(ink));
    }
    /// Kolom berbaris banyak; `rise` jarak tulisannya dari tepi atas, `tail` ruang tambahan di kanan.
    pub fn paint_lines(&self, ui: &mut Ui, area: Rect, id: FieldId, hint: &str, rise: f32, tail: f32) {
        let empty = Field::default();
        let f = self.fields.get(&id).unwrap_or(&empty);
        ui.field_at(Drawn { id, area, lines: true, size: 14.0, pad: 15.5, rise, tail, face: Face::Display }, f, hint, self.focus == Some(id), self.caret_on());
    }
    /// Kolom satu baris dengan tombol kirim di dalamnya, yang muncul begitu ada isinya; Enter sama saja.
    pub fn paint_entry(&self, ui: &mut Ui, r: Rect, id: FieldId, hint: &str, send: Act) {
        let empty = Field::default();
        let f = self.fields.get(&id).unwrap_or(&empty);
        ui.field_at(Drawn { id, area: r, lines: false, size: 14.0, pad: 15.5, rise: 0.0, tail: 30.0, face: Face::Display }, f, hint, self.focus == Some(id), self.caret_on());
        if !f.text.is_empty() {
            let (b, accent) = (rect(r.right() - 38.0, r.cy() - 15.0, 34.0, 30.0), ui.th.accent);
            ui.icon_button(b, "\u{E710}", 15.0, accent, &lang::t("Tambah"), send, true);
        }
    }
    /// Isi kolom ini, bila pernah diketik, dan apakah sedang diketik.
    pub fn field_of(&self, id: FieldId) -> Option<&Field> {
        self.fields.get(&id)
    }
    pub fn focused(&self, id: FieldId) -> bool {
        self.focus == Some(id)
    }
    /// Catatannya baru saja disalin.
    pub fn just_copied(&self) -> bool {
        self.note_copied.is_some()
    }
    pub fn caret_on(&self) -> bool {
        ((self.now() - self.typed) / 530.0) as i64 % 2 == 0
    }

    // ---------------------------------------------------------------- perintah

    pub fn go(&mut self, to: Page) {
        if self.show_all && to == self.page {
            (self.show_all, self.dirty) = (false, true);
        }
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
        self.power_menu = false;
        self.scrolls.retain(|id, _| *id == ScrollId::Nav);
        self.show_tab();
        self.entered(now);
        self.dirty = true;
    }
    /// Menggulir baris ikonnya secukupnya sampai tab halaman yang dibuka terlihat, dengan sisa tempat di kedua sisinya.
    fn show_tab(&mut self) {
        let nav = pages::nav(self);
        let at = self.scrolled_to(ScrollId::Nav);
        let (from, to) = (nav.tab.0 - 44.0, nav.tab.1 + 44.0);
        let at = if from < at { from } else if to > at + nav.room { to - nav.room } else { at };
        self.scrolls.insert(ScrollId::Nav, at.clamp(0.0, (nav.whole - nav.room).max(0.0)));
    }
    pub fn save(&mut self) {
        self.unsaved = !self.store.save("pengaturan.json", &self.set);
    }
    /// Menerapkan pengaturan yang baru berubah ke semua bagian.
    pub fn restyle(&mut self) {
        let now = self.now();
        self.light = shell::light();
        clock::set_style(self.set.clock);
        self.th = Theme::of(&self.set, self.light);
        if self.ctl.by_click != self.by_click() {
            self.ctl.close();
            self.ctl.by_click = self.by_click();
        }
        self.mon = window::monitor(&self.set.notch_monitor);
        self.hear_keys();
        let plan = self.plan();
        self.timers.pomodoro.prepare(&plan);
        if !self.shown_pages().contains(&self.page) && self.guest != Some(self.page) {
            self.page = self.set.pages[0];
        }
        self.surface = None;
        self.idle_seen.clear();
        self.dirty = true;
        if self.tray.is_some() {
            self.refresh_look(now);
        }
        if self.tray.is_some() || self.resting {
            self.refresh_glass();
        }
        self.save();
        if let Some(o) = &mut self.options {
            o.stale();
        }
    }
    /// Mengganti pengaturan, misalnya dari jendela Pengaturan.
    pub fn use_settings(&mut self, next: Settings) {
        let before = std::mem::replace(&mut self.set, next.normalize());
        if before.language != self.set.language {
            lang::set(lang::resolve(self.set.language));
        }
        self.restyle();
        let now = self.now();
        for i in 0..self.parts.len() {
            match self.parts[i].take() {
                Some(mut p) => {
                    if self.awake(p.name()) {
                        p.settings_changed(self, &before, now);
                    }
                    self.parts[i] = Some(p);
                }
                None => self.owed.push((i, before.clone())),
            }
        }
        if before.lyrics_online != self.set.lyrics_online {
            self.find_lyrics();
        }
        if before.weather_place != self.set.weather_place || before.place != self.set.place {
            self.weather = None;
            self.ensure_weather(true);
        }
        if before.hud_brightness != self.set.hud_brightness && self.screen.is_none() && self.tray.is_some() {
            self.screen = Some(brightness::start(self.link.clone()));
        }
    }

    pub fn act(&mut self, a: Act) {
        let (now, unix, local) = (self.now(), unix_ms(), clock::local());
        self.dirty = true;
        match a {
            Act::Nav(p) => {
                // Meninggalkan halaman yang sedang berbunyi berarti pesannya sudah dilihat; notch tetap terbuka.
                if self.alert.as_ref().is_some_and(|a| a.page.is_some_and(|r| r != p)) {
                    (self.alert, self.again) = (None, (f64::MAX, 0));
                    self.ctl.hold(false, now);
                }
                self.guest = Some(p);
                self.go(p);
                // Hanya halaman yang dipilih sendiri yang diingat, bukan yang terbuka lewat pintasan.
                if self.set.last_page != p && self.set.pages.contains(&p) {
                    self.set.last_page = p;
                    self.save();
                }
                self.on_page(p, |p, a| p.selected(a, now));
            }
            Act::Settings => self.open_options(None),
            Act::Launch(target) => {
                shell::open(&target);
                self.ctl.close();
            }
            Act::Pin => self.ctl.toggle_pin(),
            Act::AllPages(on) => {
                self.blur(true);
                self.show_all = on;
            }
            Act::Part(name, what, n) => self.order((name, what, n)),
            Act::Answer(i) => {
                let call = self.alert.as_ref().and_then(|a| a.actions.get(i)).map(|a| a.1);
                self.next_alert(now);
                if let Some(c) = call {
                    self.order(c);
                }
            }
            Act::Dismiss => {
                let click = self.alert.as_ref().and_then(|a| a.click);
                self.next_alert(now);
                if let Some(c) = click {
                    self.order(c);
                }
            }
            Act::WebPlayer => shell::open(&self.set.music_web_url),
            Act::Focus(_) | Act::Bar(_) | Act::Seek | Act::Volume | Act::Brightness | Act::PartSlide(..) => {}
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
            Act::LyricAt(ms) => self.play(player::Ask::Seek((ms - self.set.lyrics_offset_ms as i64).max(0))),
            Act::LyricShift(by) => {
                self.set.lyrics_offset_ms = (self.set.lyrics_offset_ms + by).clamp(-5000, 5000);
                self.save();
            }
            Act::LyricRetry => self.find_lyrics(),

            Act::Mute => {
                self.muted = !self.muted;
                if let Some(a) = &self.audio {
                    let _ = a.send(audio::Ask::Mute(self.muted));
                }
            }
            Act::Wifi(on) => self.turn(Change::Wifi(on)),
            Act::Bluetooth(on) => self.turn(Change::Bluetooth(on)),
            Act::Airplane(true) => {
                self.grounded = (self.wifi, self.bluetooth);
                let off = |on: Option<bool>| (on == Some(true)).then_some(false);
                self.turn(Change::Airplane { wifi: off(self.wifi), bluetooth: off(self.bluetooth) });
            }
            Act::Airplane(false) => {
                // Yang dinyalakan lagi hanya yang tadinya menyala, atau semuanya bila tidak diketahui.
                let (w, b) = self.grounded;
                let unknown = w != Some(true) && b != Some(true);
                let on = |now: Option<bool>, before: Option<bool>| (now.is_some() && (unknown || before == Some(true))).then_some(true);
                self.turn(Change::Airplane { wifi: on(self.wifi, w), bluetooth: on(self.bluetooth, b) });
            }
            Act::Hotspot(on) => self.turn(Change::Hotspot(on)),
            Act::Night(on) => {
                if !self.turning.contains(&ControlModule::NightLight) {
                    self.turning.push(ControlModule::NightLight);
                    self.ask_night(Some(on));
                }
            }
            Act::Quiet(on) => {
                self.set.quiet_mode = on;
                self.save();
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
                self.power_now(d);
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
                let text = t.editable();
                self.fields.entry(FieldId::Task).or_default().set(&text);
                self.focus_on(FieldId::Task);
            }
            Act::RemoveTask(id) => {
                if let Some(t) = self.tasks.remove(id) {
                    self.undo = Some((lang::f("Dihapus: {0}", &[&t.title]), Undo::Task(t), now + 6000.0));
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
                    Some((_, Undo::Call(c), _)) => self.order(c),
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
            Act::CopyNote => {
                let text = self.field(FieldId::Note).to_owned();
                if !text.is_empty() && self.copy(&text) {
                    self.note_copied = Some(now + 1600.0);
                }
            }
            Act::RemoveNote => {
                self.save_note();
                if let Some(n) = self.notes.remove(self.note) {
                    if !n.blank() {
                        self.undo = Some((lang::f("Dihapus: {0}", &[&n.title()]), Undo::Note(n), now + 6000.0));
                    }
                    self.blur(true);
                    self.note = self.notes.items.first().map_or(0, |n| n.id);
                    self.load_note();
                    self.store.save("catatan.json", &self.notes);
                }
            }

            Act::Refresh => self.ensure_weather(true),

        }
    }

    /// Mengubah timernya dari luar halamannya, misalnya dari tombol di peringatan.
    pub fn run_timer(&mut self, change: impl FnOnce(&mut Timers, i64)) {
        change(&mut self.timers, unix_ms());
        self.store.save("waktu.json", &self.timers);
        self.dirty = true;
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

    pub fn save_task(&mut self) {
        let local = clock::local();
        let f = self.fields.entry(FieldId::Task).or_default();
        if f.text.trim().is_empty() {
            return;
        }
        let q = quick::task(&f.text, local);
        f.set("");
        match self.editing.take() {
            Some(id) => self.tasks.update(id, q, local),
            None => drop(self.tasks.add(q, local)),
        }
        self.store.save("tugas.json", &self.tasks);
        self.dirty = true;
    }

    /// Menambah tugas dari luar halamannya, misalnya dari Spotlight.
    pub fn add_task(&mut self, q: quick::QuickTask) {
        self.tasks.add(q, clock::local());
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

    /// Menyimpan tulisan dari luar halaman Catatan, misalnya dari widget. Catatan yang belum ada dibuat bila ada isinya;
    /// hasilnya nomor catatannya.
    pub fn keep_note(&mut self, id: u64, text: &str) -> u64 {
        let now = clock::local();
        let id = if self.notes.find(id).is_some() {
            id
        } else if text.trim().is_empty() {
            return id;
        } else {
            self.notes.add(now)
        };
        if self.notes.update(id, text, now) {
            self.store.save("catatan.json", &self.notes);
            if self.note == id {
                self.load_note();
            }
            self.dirty = true;
        }
        id
    }

    // ---------------------------------------------------------------- kabar dari latar

    fn heard(&mut self, n: News, now: f64) {
        self.dirty |= self.ctl.open;
        match n {
            News::Do(f) => f(self),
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
                    self.g.forget_pictures();
                }
            }
            News::Volume { level, muted, by_user } => {
                // Jangan melawan tangan pengguna yang sedang menggeser.
                if self.drag.is_none() {
                    (self.volume, self.muted) = (level, muted);
                }
                if let (true, true, true, Some(v)) = (by_user, self.set.hud_volume, self.drag.is_none(), level) {
                    self.show_hud(Hud::volume(v, muted), now);
                }
            }
            News::Brightness(b, outside) => {
                if self.drag.is_none() {
                    if let (true, true, Some(b)) = (outside, self.set.hud_brightness, b.filter(|_| b != self.brightness)) {
                        self.show_hud(Hud::level("\u{E706}", b as f32 / 100.0), now);
                    }
                    self.brightness = b;
                }
            }
            News::Radios { wifi, bluetooth, network, hotspot, turned } => {
                (self.wifi, self.bluetooth, self.network, self.hotspot) = (wifi, bluetooth, network, hotspot);
                if let Some((change, done)) = turned {
                    self.turned(pages::control::turned_by(change), done, now);
                }
            }
            News::Night(on, done) => {
                self.night = on;
                if let Some(done) = done {
                    self.turned(ControlModule::NightLight, done, now);
                }
            }
            News::Network(n) => {
                if self.set.hud_network && !self.set.quiet_mode {
                    let hud = match n {
                        Some(n) => Hud::text(if n.wifi { "\u{E701}" } else { "\u{E839}" }, lang::f("Tersambung ke {0}", &[&n.name])),
                        None => Hud { warn: true, ..Hud::text("\u{F384}", lang::t("Internet terputus")) },
                    };
                    self.show_hud(hud, now);
                }
            }
            News::Headset(on) => {
                let paused = !on && self.set.headset_pauses_music && self.track.as_ref().is_some_and(|t| t.playing);
                if paused {
                    self.play(player::Ask::Toggle);
                }
                if self.set.hud_headset {
                    self.show_hud(Hud::text("\u{E7F6}", lang::t(if on { "Headset terhubung" } else if paused { "Headset dilepas, musik dijeda" } else { "Headset dilepas" })), now);
                }
            }
            News::Part(name, news) => {
                self.with_part(name, |p, a| p.heard(a, news, now));
                self.refresh();
            }
            News::Glass(key, picture) => {
                if key == self.glass_of {
                    self.glass = picture;
                    self.dirty = true;
                }
            }
            News::Lyrics(key, found) => {
                if self.track.as_ref().is_some_and(|t| t.key() == key) {
                    self.lyrics = found;
                }
            }
            News::Weather(p, r) => {
                self.weather_busy = false;
                if self.weather_city() == Some(&p) {
                    if let Some(r) = r {
                        self.store.save("cuaca.json", &Some((&p, &r)));
                        self.weather = Some(r);
                        self.weather_of = Some(p);
                    }
                } else {
                    self.ensure_weather(true);
                }
            }
            News::Spoken(n) => {
                if n == self.spoken.load(Relaxed) {
                    self.play_adzan();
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
    pub fn ensure_weather(&mut self, force: bool) {
        let now = unix_ms() / 1000;
        let Some(p) = self.weather_city().cloned() else { return };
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

}

/// Jeda sebelum denyut pertama, dan lama satu denyut.
const PULSE: (f64, f64) = (450.0, 600.0);
/// Batas panjang satu catatan, dalam byte.
const MOST_TEXT: usize = 40_000;

/// Kolom kata sandi: isinya digambar sebagai bulatan dan tidak bisa disalin.
fn secret(id: FieldId) -> bool {
    matches!(id, FieldId::Part(n) if n.ends_with(".sandi"))
}
fn note_text() -> Txt {
    Txt::new(14.0, BLUE).wrap().top()
}

#[cfg(test)]
#[test]
fn nada_peringatan_diulang_sampai_lima_kali() {
    let mut a = App::trial("nada");
    a.announce(Alert { repeat_sound: true, persistent: true, ..Alert::new("", "Waktunya minum", "") }, 0.0);
    assert_eq!(a.again, (6000.0, 0));
    for i in 1..=5 {
        a.step(i as f64 * 6001.0);
        assert_eq!(a.again.1, i);
    }
    assert!(a.again.0 == f64::MAX && a.alert.is_some());
    a.act(Act::Dismiss);
    assert!(a.alert.is_none() && a.again == (f64::MAX, 0));
    let _ = std::fs::remove_dir_all(a.folder());
}

/// Pindah halaman berarti pesannya sudah dilihat; yang berikutnya menunggu notch tertutup, seperti versi C#.
#[cfg(test)]
#[test]
fn peringatan_di_halamannya_ditinggalkan() {
    let mut a = App::trial("pindah-halaman");
    a.announce(Alert { page: Some(Page::Reminders), persistent: true, ..Alert::new("", "Minum obat", "") }, 0.0);
    a.announce(Alert::new("", "Berikutnya", ""), 0.0);
    assert!(a.page == Page::Reminders && a.card().is_none() && a.ctl.open);
    a.act(Act::Nav(Page::Home));
    assert!(a.alert.is_none() && a.alerts.len() == 1 && a.ctl.open && a.page == Page::Home);
    a.ctl.close();
    for i in 1..=8 {
        a.step(i as f64 * 100.0);
    }
    assert!(a.card().is_some_and(|x| x.title == "Berikutnya"));
    let _ = std::fs::remove_dir_all(a.folder());
}

/// Diukur dari gambarnya: isi halaman berjarak sama dari tepi bawah notch seperti dari tepi kiri dan kanannya.
#[cfg(test)]
#[test]
fn jarak_bawah_notch_sama_dengan_sampingnya() {
    const WIDE: i32 = PANEL_WIDTH as i32;
    let mut a = App::trial("jarak");
    a.set.compact_notch = false;
    a.sample();
    a.ctl.toggle_pin();
    for page in [Page::Home, Page::Today, Page::Control, Page::Timer, Page::Calendar, Page::Prayer, Page::Weather, Page::Notifications, Page::Reminders, Page::Money] {
        a.page = page;
        a.step(f64::from(1u32 << 20));
        for x in [&mut a.progress, &mut a.open_h, &mut a.fade, &mut a.slide, &mut a.glow] {
            *x = Anim::still(x.to());
        }
        let tall = a.open_h.to() as i32;
        let s = Surface::new(WIDE, tall).unwrap();
        a.draw(&s, 9e9, 1.0, 1.0).unwrap();
        // Isinya: yang lebih terang daripada hitamnya notch, di bawah baris navigasi.
        let (px, mut left, mut right, mut below) = (s.pixels(), WIDE, WIDE, tall);
        for (x, y) in (HEADER as i32..tall).flat_map(|y| (0..WIDE).map(move |x| (x, y))) {
            if px[((y * WIDE + x) * 4) as usize..][..3].iter().any(|c| *c > 8) {
                (left, right, below) = (left.min(x), right.min(WIDE - 1 - x), tall - 1 - y);
            }
        }
        assert!((left.min(right) - 3..=left.max(right) + 3).contains(&below), "{page:?}: kiri {left}, kanan {right}, bawah {below}");
    }
    let _ = std::fs::remove_dir_all(a.folder());
}

#[cfg(test)]
#[test]
fn foto() {
    // Hanya bila diminta: KCGNOTCH_FOTO berisi folder tujuannya.
    let Some(to) = std::env::var_os("KCGNOTCH_FOTO") else { return };
    let data = std::env::temp_dir().join(format!("kcgnotch-foto-{}", std::process::id()));
    crate::win::sharp();
    crate::win::com_alone();
    // KCGNOTCH_BAHASA memotret dalam bahasa lain, misalnya "ru".
    let _bahasa = std::env::var("KCGNOTCH_BAHASA").ok().and_then(|c| lang::AVAILABLE.iter().find(|l| l.1 == c)).map(|l| lang::only(l.1));
    photos(data.clone(), Path::new(&to)).unwrap();
    let _ = std::fs::remove_dir_all(data);
}

/// Menggambar semua halaman dengan data contoh ke berkas BMP, untuk memeriksa tampilan tanpa mengganggu layar.
#[cfg(test)]
fn photos(folder: PathBuf, to: &Path) -> crate::gfx::Result<()> {
    let mut a = App::quiet(folder)?;
    let _ = std::fs::create_dir_all(to);
    clock::set_style(crate::settings::ClockStyle::Hours24);
    a.sample();
    let shot = |a: &mut App, name: &str| {
        a.show_tab();
        a.step(f64::from(1u32 << 20));
        a.stats = sample_stats();
        for x in [&mut a.progress, &mut a.closed_h, &mut a.closed_w, &mut a.open_h, &mut a.fade, &mut a.slide, &mut a.glow] {
            *x = Anim::still(x.to());
        }
        let (k, p) = (1.5, a.progress.to());
        let h = if p > 0.0 { a.open_h.to() * 0.88 + 8.0 } else { a.closed_h.to() };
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
    for (page, name, _) in Page::NAV.into_iter().filter(|n| a.has_page(n.0)).collect::<Vec<_>>() {
        a.page = page;
        a.entered(0.0);
        shot(&mut a, &format!("buka-{}", name.to_lowercase().replace(' ', "-")));
    }
    sample_tools(&mut a);
    for (page, name) in [(Page::Prompter, "prompter-naskah"), (Page::Color, "warna-menyala")] {
        a.page = page;
        shot(&mut a, name);
    }
    sensor_photos(&mut a, to, &shot);
    for (page, name) in [(Page::Control, "samping-kontrol"), (Page::Weather, "samping-cuaca")] {
        if let Some(s) = a.shade_photo(page) {
            let _ = std::fs::write(to.join(format!("{name}.bmp")), bmp(&s));
        }
    }
    use crate::settings::ControlModule as M;
    a.set_field(FieldId::Part("daftar.sandi"), "contoh123");
    a.page = Page::Control;
    for (m, name) in [(M::Wifi, "wifi"), (M::Bluetooth, "bluetooth"), (M::Sound, "suara"), (M::Project, "proyeksi")] {
        if let Some(l) = a.part_mut::<parts::links::Links>() {
            l.sample(m);
        }
        shot(&mut a, &format!("daftar-{name}"));
    }
    a.order(("daftar", "kembali", 0));
    a.show_all = true;
    shot(&mut a, "semua-halaman");
    a.show_all = false;
    parts::photos(&mut a, &shot, &|s, name| drop(std::fs::write(to.join(format!("{name}.bmp")), bmp(s))));
    for (light, color, name) in [(false, "", "gelap"), (true, "", "terang"), (false, "aksen", "aksen")] {
        a.set.theme = if light { NotchTheme::Light } else { NotchTheme::Dark };
        (a.th, a.set.bar_color) = (Theme::of(&a.set, light), color.into());
        a.set.bar_right = vec![crate::settings::BarItem::Weather, crate::settings::BarItem::Cpu, crate::settings::BarItem::Ram, crate::settings::BarItem::Network, crate::settings::BarItem::Tray, crate::settings::BarItem::Language, crate::settings::BarItem::Bluetooth, crate::settings::BarItem::Wifi, crate::settings::BarItem::Volume, crate::settings::BarItem::Battery, crate::settings::BarItem::Search, crate::settings::BarItem::Control, crate::settings::BarItem::Clock];
        if let Some(s) = parts::bar::Bar::photo(&mut a) {
            let _ = std::fs::write(to.join(format!("bar-{name}.bmp")), bmp(&s));
        }
    }
    (a.set.theme, a.set.bar_color) = (NotchTheme::Dark, String::new());
    a.th = Theme::of(&a.set, false);
    a.set.bar_right = Settings::default().bar_right;
    for (muted, name) in [(false, "bar-panggilan"), (true, "bar-panggilan-mati")] {
        a.with::<parts::calls::Calls>(|c, _| c.sample(muted));
        if let Some(s) = parts::bar::Bar::photo(&mut a) {
            let _ = std::fs::write(to.join(format!("{name}.bmp")), bmp(&s));
        }
        if let Some(s) = parts::bar::Bar::calls_photo(&mut a) {
            let _ = std::fs::write(to.join(format!("{name}-menu.bmp")), bmp(&s));
        }
    }
    a.with::<parts::calls::Calls>(|c, _| c.now = Default::default());
    {
        use crate::settings::{LyricsBack as Back, LyricsInk as Ink};
        a.sample();
        for (back, ink, full, locked, name) in [(Back::None, Ink::White, false, false, "huruf"), (Back::Song, Ink::White, false, false, "lagu"), (Back::Glass, Ink::Cover, false, true, "kaca"), (Back::Song, Ink::White, true, false, "penuh")] {
            (a.set.lyrics_back, a.set.lyrics_ink, a.set.floating_lyrics_locked, a.set.floating_lyrics) = (back, ink, locked, true);
            let mut made = None;
            a.with::<parts::lyric::Lyric>(|l, a| made = l.photo(a, full));
            if let Some(s) = made {
                let _ = std::fs::write(to.join(format!("lirik-{name}.bmp")), bmp(&s));
            }
        }
        a.page = Page::Music;
        shot(&mut a, "lirik-halaman");
        if let Some(s) = parts::desk::photo(&mut a) {
            let _ = std::fs::write(to.join("widget-desktop.bmp"), bmp(&s));
        }
        if let Some(s) = parts::places::Places::photo(&mut a) {
            let _ = std::fs::write(to.join("pilih-kota.bmp"), bmp(&s));
        }
        if let Some(s) = parts::standby::photo(&a) {
            let _ = std::fs::write(to.join("siaga.bmp"), bmp(&s));
        }
        (a.set.floating_lyrics, a.set.lyrics_full, a.set.floating_lyrics_locked) = (false, false, false);
    }
    for (right, name) in [(false, "kiri"), (true, "kanan")] {
        if let Some(s) = parts::stage::Stage::photo(&mut a, right) {
            let _ = std::fs::write(to.join(format!("jajar-{name}.bmp")), bmp(&s));
        }
    }
    for (name, page, set) in parts::chat::page::SHOTS.iter().chain(&parts::translate::SHOTS).chain(&parts::coding::SHOTS) {
        set(&mut a);
        a.page = *page;
        shot(&mut a, name);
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
    a.alert = Some(Alert::new("\u{E823}", "Waktunya Magrib", "18.08  ·  Jakarta"));
    a.alert_until = f64::MAX;
    shot(&mut a, "peringatan");
    a.alert = None;
    (a.set.theme, a.page) = (NotchTheme::Light, Page::Tasks);
    a.th = Theme::of(&a.set, true);
    shot(&mut a, "terang");
    gaya(&mut a, to);
    a.set.theme = NotchTheme::Dark;
    a.th = Theme::of(&a.set, false);
    for (theme, suffix) in [(NotchTheme::Dark, ""), (NotchTheme::Light, "-terang")] {
        a.set.theme = theme;
        a.th = Theme::of(&a.set, false);
        parts::wallpaper::sample(&mut a);
        for (i, name) in crate::options::SECTIONS.iter().map(|s| s.title).enumerate() {
            if let (true, Some(s)) = (suffix.is_empty() || i < 3, a.option_photo(i)) {
                let _ = std::fs::write(to.join(format!("atur-{}{suffix}.bmp", name.to_lowercase().replace(' ', "-"))), bmp(&s));
            }
        }
    }
    a.sample();
    for (theme, suffix) in [(NotchTheme::Dark, ""), (NotchTheme::Light, "-terang")] {
        a.set.theme = theme;
        a.th = Theme::of(&a.set, false);
        if let Some(s) = parts::widget_art::sheet(&a) {
            let _ = std::fs::write(to.join(format!("widget-semua{suffix}.bmp")), bmp(&s));
        }
    }
    // Bagian yang panjang difoto juga setelah digulir, dengan kalender contoh.
    a.with::<parts::calendar::Calendar>(|c, a| c.sample(a));
    for (i, name) in crate::options::SECTIONS.iter().map(|s| s.title).enumerate().filter(|s| ["Umum", "Beranda", "Harian", "Kalender"].contains(&s.1)) {
        for (scroll, end) in [(0.0, "contoh"), (1e6, "bawah")] {
            if let Some(s) = a.option_photo_at(i, scroll) {
                let _ = std::fs::write(to.join(format!("atur-{}-{end}.bmp", name.to_lowercase())), bmp(&s));
            }
        }
    }
    a.options = None;
    if let Some(ffmpeg) = std::env::var_os("KCGNOTCH_FFMPEG") {
        film(a, &ffmpeg, &to.join("demo.gif"));
    }
    Ok(())
}

/// Naskah dan gambar kamera karangan.
#[cfg(test)]
fn sample_tools(a: &mut App) {
    if let Some(p) = a.part_mut::<parts::prompter::Prompter>() {
        p.sample();
    }
    a.with_part("warna", |p, a| {
        if let Some(c) = (p as &mut dyn std::any::Any).downcast_mut::<parts::color::ColorCamera>() {
            c.sample(a);
        }
    });
}

/// Halaman Sistem dalam keadaan lain, ajakan membaca kipas, dan panel beban dari bar atas.
#[cfg(test)]
fn sensor_photos(a: &mut App, to: &Path, shot: &dyn Fn(&mut App, &str)) {
    use crate::{core::hardware::HardwareState, settings::IdleSlot};
    let states: [(&str, fn(&mut HardwareState)); 3] = [
        ("sistem-tanpa-kipas", |h| h.own_fans.clear()),
        ("sistem-panas", |h| (h.temperature, h.gpus[0].temperature, h.gpus[0].load) = (Some(97), Some(95), Some(100))),
        ("sistem-tanpa-sensor", |h| *h = HardwareState::default()),
    ];
    a.page = Page::System;
    for (name, change) in states {
        a.sample();
        if let Some(s) = a.part_mut::<parts::sensor::Sensors>() {
            s.with_hardware(change);
        }
        shot(a, name);
    }
    a.sample();
    a.with_part("sensor", |p, a| {
        if let Some(s) = (p as &mut dyn std::any::Any).downcast_mut::<parts::sensor::Sensors>() {
            s.offer(a, f64::from(1u32 << 20));
        }
    });
    shot(a, "ajakan-kipas");
    (a.alert, a.track, a.cover) = (None, None, None);
    let (slots, timers) = ((a.set.left_slot, a.set.center_slot, a.set.right_slot), std::mem::take(&mut a.timers));
    (a.set.left_slot, a.set.center_slot, a.set.right_slot) = (IdleSlot::Temperature, IdleSlot::Gpu, IdleSlot::GpuTemperature);
    a.ctl.toggle_pin();
    shot(a, "tutup-sensor");
    a.ctl.toggle_pin();
    ((a.set.left_slot, a.set.center_slot, a.set.right_slot), a.timers) = (slots, timers);
    if let Some(s) = a.shade_photo(Page::System) {
        let _ = std::fs::write(to.join("samping-sistem.bmp"), bmp(&s));
    }
    for (name, s) in parts::load::photos(a) {
        let _ = std::fs::write(to.join(format!("{name}.bmp")), bmp(&s));
    }
}

/// Gaya notch yang hanya muncul setelah pengaturannya diubah.
#[cfg(test)]
fn gaya(a: &mut App, to: &Path) {
    use crate::settings::*;
    let base = Settings { place: a.set.place.clone(), ..Default::default() };
    let changes: [(&str, bool, Page, fn(&mut App)); 16] = [
        ("melayang", false, Page::Home, |a| (a.set.style, a.set.ring, a.set.ring_percent) = (NotchStyle::Floating, StatusRing::Battery, true)),
        ("melayang-buka", true, Page::Home, |a| (a.set.style, a.set.home_wide) = (NotchStyle::Floating, true)),
        ("gradasi", true, Page::Timer, |a| (a.set.theme, a.set.surface_fill, a.set.surface_grain, a.set.pomodoro_style, a.kind) = (NotchTheme::Custom, SurfaceFill::Full, 60, PomodoroStyle::Wheel, Clockwork::Pomodoro)),
        ("kaca", true, Page::Prayer, |a| {
            a.set.prayer_style = PrayerStyle::Ring;
            a.sample_glass();
        }),
        ("status-ai", false, Page::Home, |a| parts::coding::sample(a, false)),
        ("status-ai-izin", false, Page::Home, |a| parts::coding::sample(a, true)),
        ("mata", false, Page::Home, |a| {
            parts::coding::sample_off(a, false);
            a.set.idle_eyes = true;
        }),
        ("mata-klasik", false, Page::Home, |a| (a.set.idle_eyes, a.set.eye_style) = (true, EyeStyle::Classic)),
        ("mata-terpejam", false, Page::Home, |a| {
            a.set.idle_eyes = true;
            a.shut_eyes(true);
        }),
        ("minimal", false, Page::Home, |a| (a.set.notch_minimal, a.look) = (true, Look::Minimal)),
        ("tipis", false, Page::Home, |a| a.look = Look::Thin),
        ("hud-volume", false, Page::Home, |a| a.hud = Some((Hud::volume(0.62, false), f64::MAX))),
        ("hud-teks", true, Page::Home, |a| a.hud = Some((Hud::text("\u{E701}", "Tersambung ke Rumah"), f64::MAX))),
        ("baris", true, Page::Home, |a| {
            a.set.alert_style = AlertStyle::Line;
            (a.alert, a.alert_until) = (Some(Alert::new("\u{E916}", "Fokus selesai", "Sekarang: jeda pendek, 5 menit")), f64::MAX);
        }),
        ("air", false, Page::Home, |a| (a.set.right_slot, a.set.ring, a.set.ring_percent) = (IdleSlot::Water, StatusRing::Water, true)),
        ("kaset", true, Page::Music, |a| a.set.music_style = MusicStyle::Cassette),
    ];
    for (name, open, page, change) in changes {
        (a.set, a.look, a.hud, a.alert, a.page) = (base.clone(), Look::Full, None, None, page);
        (a.track, a.cover, a.timers.timer, a.power_menu) = (None, None, Default::default(), false);
        if page == Page::Music {
            a.sample();
        }
        let keep = a.timers.clone();
        if !open {
            a.timers = Timers::default();
        }
        change(a);
        a.th = Theme::of(&a.set, false);
        if a.ctl.pinned != open {
            a.ctl.toggle_pin();
        }
        a.step(f64::from(1u32 << 20));
        a.stats = sample_stats();
        a.step(f64::from(1u32 << 20));
        for x in [&mut a.progress, &mut a.closed_h, &mut a.closed_w, &mut a.open_h, &mut a.fade, &mut a.slide, &mut a.glow] {
            *x = Anim::still(x.to());
        }
        let p = a.progress.to();
        let h = if p > 0.0 { a.open_h.to() * 0.88 } else { a.closed_h.to() } + a.top();
        if let Ok(s) = Surface::new(1080, (h * 1.5) as i32 + 60)
            && a.draw(&s, 2e9, p, 1.5).is_ok()
        {
            let _ = std::fs::write(to.join(format!("gaya-{name}.bmp")), bmp(&s));
        }
        a.timers = keep;
    }
    (a.set, a.look, a.hud, a.alert, a.glass) = (base, Look::Full, None, None, None);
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
    a.set.theme = NotchTheme::Dark;
    (a.th, a.page, a.power_menu, a.kind, a.timers) = (Theme::of(&a.set, false), Page::Home, false, Clockwork::Timer, Timers::default());
    a.set.last_page = Page::Home;
    for x in [&mut a.progress, &mut a.glow] {
        *x = Anim::still(0.0);
    }
    (a.was_open, a.fade, a.slide) = (false, Anim::still(1.0), Anim::still(0.0));
    let start = f64::from(1u32 << 21);
    let pages = [(3.0, Page::Today), (4.8, Page::Control), (6.4, Page::Music), (8.8, Page::Calendar), (10.8, Page::Prayer), (12.4, Page::Weather), (14.0, Page::System)];
    let (mut next, surface) = (0, Surface::new(w, h).unwrap());
    for i in 0..(17.0 * FPS) as i32 {
        let t = i as f64 / FPS;
        let now = start + t * 1000.0;
        if let Some(track) = &mut a.track {
            (track.position, track.at) = (58_000 + (t * 1000.0) as i64, unix_ms());
        }
        if (1.4..15.8).contains(&t) != a.ctl.pinned {
            a.ctl.toggle_pin();
        }
        if pages.get(next).is_some_and(|p| t >= p.0) {
            a.page = pages[next].1;
            a.show_tab();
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
pub fn sample_stats() -> Stats {
    Stats { battery: Some(82), plugged: false, saver: false, minutes_left: Some(312), cpu: Some(18), ram: 46, ram_used: 7.3, ram_total: 15.8 }
}

/// Sampul contoh versi C#: gradasi miring 60 derajat dengan satu lingkaran.
#[cfg(test)]
pub fn sample_cover() -> Vec<u8> {
    (0..300 * 300)
        .flat_map(|i| {
            let (x, y) = ((i % 300) as f32 + 0.5, (i / 300) as f32 + 0.5);
            let k = (x / 300.0 * 0.5 + y / 300.0 * 0.866_025).clamp(0.0, 1.0);
            let inside = (62.5 - (x - 190.0).hypot(y - 120.0)).clamp(0.0, 1.0);
            let c = [(0x4A, 0x8C, 0x8B), (0x6A, 0x3A, 0xD9), (0xE8, 0x2D, 0xF7)].map(|(a, b, disc)| {
                let back = a as f32 + (b as f32 - a as f32) * k;
                (back + (disc as f32 - back) * inside).round() as u8
            });
            [c[0], c[1], c[2], 255]
        })
        .collect()
}

#[cfg(test)]
fn sample_place() -> Place {
    Place { name: "Jakarta".into(), lat: -6.1754, lon: 106.8272, zone: "Asia/Jakarta".into(), elevation: 8.0, region: "Indonesia".into() }
}

#[cfg(test)]
impl App {
    /// Menaruh mouse di titik panel ini, untuk memotret yang hanya muncul saat ditunjuk.
    pub fn aim(&mut self, at: Option<(f32, f32)>) {
        let z = 1.5 * self.compact();
        self.mouse = at.map(|(x, y)| (540.0 - PANEL_WIDTH / 2.0 * z + x * z, self.top() * 1.5 + y * z));
        self.tip = None;
    }
    /// Petunjuk yang sedang ditunggu langsung tampil.
    pub fn hurry(&mut self) {
        if let Some(t) = &mut self.tip {
            t.2 = 0.0;
        }
    }
    /// Untuk menguji fitur: folder data sementara, tanpa nada peringatan.
    pub fn trial(name: &str) -> App {
        let folder = std::env::temp_dir().join(format!("kcgnotch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut a = App::quiet(folder).unwrap();
        a.set.alert_volume = 0;
        a
    }
    /// Pesan singkat yang sedang tampil.
    pub fn told(&self) -> Option<&Hud> {
        self.hud.as_ref().map(|h| &h.0)
    }
    /// Gaya kaca dengan gambar buatan, supaya wallpaper pemilik komputernya tidak ikut terfoto.
    pub fn sample_glass(&mut self) {
        let pixels = (0..160 * 100u32).flat_map(|i| [(i / 160 * 2 + 40) as u8, (i % 160) as u8, (200 - i / 160) as u8, 255]).collect();
        (self.set.backdrop, self.glass) = (NotchBackdrop::Glass, Some(Picture { w: 160, h: 100, pixels, id: 77 }));
    }
    /// Memutar lingkaran utama sampai `done`, termasuk kabar dari thread latar.
    pub fn until(&mut self, what: &str, done: impl Fn(&App) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < Duration::from_secs(8), "{what}");
            let now = self.now();
            while let Ok(n) = self.news.try_recv() {
                self.heard(n, now);
            }
            self.each_part(|p, a| p.step(a, now));
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    /// Data contoh yang sama dengan `SampleData` di versi C#, supaya tampilannya bisa dibandingkan langsung.
    pub fn sample(&mut self) {
        let (unix, local) = (unix_ms(), clock::local());
        let pixels = sample_cover();
        let tone = media::tone(&pixels);
        self.cover = Some((Picture { w: 300, h: 300, pixels, id: 1 }, tone));
        self.track = Some(Track { app: "Spotify".into(), title: "Lagu Contoh yang Judulnya Cukup Panjang".into(), artist: "Penyanyi Contoh".into(), album: "Album Contoh".into(), playing: true, can_seek: true, can_next: true, can_previous: true, length: 245_000, position: 83_000, at: unix, rate: 1.0 });
        self.lyrics = lyrics::Lyrics::lrc("[01:10.00]Baris lirik sebelumnya\n[01:20.00]Ini baris yang sedang dinyanyikan\n[02:50.00]Lalu ini baris berikutnya").map_or(Found::Missing, Found::Ready);
        (self.volume, self.brightness, self.wifi, self.bluetooth, self.hotspot, self.night, self.network) = (Some(0.64), Some(70), Some(true), Some(false), Some(false), Some(true), "Rumah 5G".into());
        if self.tasks.items.is_empty() {
            // Isinya selalu bahasa Indonesia, apa pun bahasa tampilannya.
            let _bahasa = lang::only("id");
            let today = clock::day_of(local);
            let day = |n: i64| {
                let (y, m, d) = clock::date(today + n);
                format!("{d}/{m}/{y}")
            };
            self.tasks.add(quick::QuickTask { title: "Kirim proposal ke klien".into(), start: None, due: Some(local - 3 * 3600), all_day: false, repeat: None }, local);
            for t in ["rapat tim 23.55", "bayar listrik besok", "buang sampah setiap senin dan kamis jam 6 pagi", "servis motor sabtu 09.00-11.00", &format!("liburan ke Yogyakarta {} - {}", day(1), day(4)), "Cari ide kado"] {
                self.tasks.add(quick::task(t, local), local);
            }
            let done = self.tasks.add(quick::task("Balas email Rani", local), local);
            self.tasks.set_done(done, true, local);
            for (t, ago) in [("Ide konten: rekam cara merapikan meja kerja", 9), ("Belanja mingguan\n\nBeras 5 kg\nTelur\nSusu dan roti\nSabun cuci piring\n\nCek harga minyak dulu sebelum ke pasar.", 1), ("Nomor ruang rapat\nMelati 021, Kenanga 034", 0)] {
                let id = self.notes.add(local - ago * 86_400);
                self.notes.update(id, t, local - ago * 86_400);
            }
            self.set.place = Some(sample_place());
            self.timers.pomodoro.clock.start(unix - 516_000);
            self.timers.pomodoro.done = 2;
            (self.timers.stopwatch.before, self.timers.stopwatch.laps) = (95_400, vec![31_200, 64_800]);
            use weather::{Daily, Hour, Report, Sky::*};
            let skies = [Partly, Cloudy, Drizzle, Rain, Storm, Fog, Clear, Snow];
            self.weather = Some(Report {
                at: unix / 1000,
                offset: 25_200,
                temp: 28.4,
                feels: 32.1,
                humidity: 84,
                wind: 9.0,
                sky: Partly,
                day: true,
                hours: (0..24).map(|i| Hour { at: local.div_euclid(3600) * 3600 + i * 3600, temp: (28 - i % 5) as f64, sky: skies[i as usize % 8], day: i % 2 == 0, rain: i * 13 % 90 }).collect(),
                days: (0..7).map(|i| Daily { at: (today + i) * 86_400, most: (32 - i % 3) as f64, least: (24 - i % 2) as f64, sky: skies[(i as usize + 1) % 8], rain: i * 17 % 95 }).collect(),
            });
        }
        parts::samples(self);
        if let Some(s) = self.part_mut::<parts::sensor::Sensors>() {
            s.sample();
        }
    }
}

#[test]
fn pengingat_ibadah_diucapkan_dulu_baru_azannya() {
    let mut a = App::trial("ibadah");
    let file = a.store.0.join("azan.mp3");
    std::fs::create_dir_all(&a.store.0).unwrap();
    std::fs::write(&file, "bukan rekaman sungguhan").unwrap();
    (a.set.prayer_sound, a.set.prayer_voice, a.set.prayer_early_minutes) = (PrayerSound::File, true, 10);
    a.set.prayer_sound_file = file.to_string_lossy().into();
    let time = || prayer::Time { name: "Magrib".into(), at: 64_800, alerts: true };
    // Kabarnya sengaja tidak diteruskan, supaya tidak ada yang berbunyi saat menguji.
    let spoken = |a: &App| a.news.try_iter().filter_map(|n| if let News::Spoken(n) = n { Some(n) } else { None }).collect::<Vec<_>>();

    a.call(time(), true, 0, 0.0);
    assert_eq!(a.alert.take().unwrap().title, "10 menit lagi Magrib");
    assert!(spoken(&a).is_empty(), "pengingat awal tidak disusul azan");

    a.call(time(), false, 0, 0.0);
    let alert = a.alert.take().unwrap();
    assert_eq!((alert.title.as_str(), alert.sound), ("Waktunya Magrib", Some(AlertSound::None)));
    let turn = spoken(&a);
    assert_eq!(turn, [a.spoken.load(Relaxed)]);
    a.order(alert.actions[0].1);
    assert_ne!(turn, [a.spoken.load(Relaxed)], "yang dihentikan selagi diucapkan tidak menyusul berbunyi");
    a.heard(News::Spoken(turn[0]), 0.0);
    assert!(a.adzan.is_none());

    a.set.quiet_mode = true;
    a.call(time(), false, 0, 0.0);
    assert!(a.alert.is_none() && spoken(&a).is_empty(), "mode tenang");
    let _ = std::fs::remove_dir_all(a.folder());
}

#[test]
fn ketikan_berhenti_di_batasnya_dan_esc_menutup_notch() {
    let mut a = App::trial("batas");
    let id = FieldId::Part("terjemah.kotak");
    a.open_page(Page::Translate, 0.0);
    a.focus_on(id);
    a.insert(id, &"x".repeat(3999));
    a.insert(id, "éé");
    assert_eq!(a.field(id).chars().count(), 4000);
    a.insert(id, "lagi");
    assert!(a.field(id).ends_with("xé"));
    a.fields.get_mut(&id).unwrap().all();
    a.insert(id, "baru");
    assert_eq!(a.field(id), "baru", "yang dipilih digantikan");
    a.key(VK_ESCAPE);
    assert!(a.focus.is_none() && !a.ctl.open);
    let _ = std::fs::remove_dir_all(a.folder());
}

#[cfg(test)]
pub fn bmp(s: &Surface) -> Vec<u8> {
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
