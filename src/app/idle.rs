//! Notch saat tertutup: tiga slot, kegiatan yang berlangsung, indikator, sapaan, dan mata.
use super::{App, LEAST_WIDTH};
use crate::{
    clock::{self, unix_ms},
    core::{chat::from_right, lyrics::Found},
    geom::{Rect, rect},
    gfx::{Face, Gfx, Txt},
    lang,
    motion::{Anim, Ease},
    pages,
    parts::water::Drink,
    settings::{EyeStyle, FullscreenMode, IdleSlot, NotchTrigger, StatusRing},
    theme::{Color, ORANGE, RED, Theme, WHITE, rgba},
    win::{live::BROWSERS, window},
};

/// Bentuk notch saat tertutup.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look {
    Full,
    Minimal,
    Thin,
    Hidden,
}

/// Lebar petir beserta jaraknya di depan angka baterai, dan jarak di sebelah cincin.
const BOLT: f32 = 14.0;
const RING_GAP: f32 = 7.0;
const THIN_WIDTH: f32 = 116.0;
const THIN_HEIGHT: f32 = 12.0;
const LYRIC_WIDTH: f32 = 240.0;
const LYRIC_LEAST: f32 = 150.0;
pub const LYRIC_MOST: f32 = 480.0;
/// Lama notch mengintip, milidetik.
const GLANCE: f64 = 6000.0;
/// Jarak antargambar selama barisnya menyala atau berjalan; geraknya pelan, jadi tidak perlu secepat layarnya.
const LINE_FRAME: f64 = 1000.0 / 30.0;
/// Panjang tepi lembut nyala lirik, dan kepekatan huruf yang belum dinyanyikan.
const SOFT: f32 = 26.0;
const UNSUNG: f32 = 0.36;
const GREET_AT: f64 = 500.0;
const GREET_END: f64 = 3100.0;

/// Pesan singkat, seperti volume atau pengisi daya.
#[derive(Clone, PartialEq, Debug)]
pub struct Hud {
    pub icon: &'static str,
    pub text: String,
    /// 0 sampai 1 untuk menampilkan bilah; None untuk teks.
    pub level: Option<f32>,
    pub value: String,
    pub warn: bool,
}

impl Hud {
    pub fn text(icon: &'static str, text: impl Into<String>) -> Hud {
        Hud { icon, text: text.into(), level: None, value: String::new(), warn: false }
    }
    pub fn level(icon: &'static str, level: f32) -> Hud {
        Hud { icon, text: String::new(), level: Some(level), value: format!("{:.0}%", level * 100.0), warn: false }
    }
    pub fn volume(level: f32, muted: bool) -> Hud {
        if muted { Hud { value: lang::t("Disenyapkan"), level: Some(0.0), ..Hud::text("\u{E74F}", "") } } else { Hud::level(pages::volume_icon(level), level) }
    }
    pub fn width(&self, g: &Gfx, t: Txt) -> f32 {
        if self.level.is_some() {
            return 272.0;
        }
        // Jarak di kiri dan kanan angkanya tetap ada walau angkanya kosong.
        16.0 + 16.0 + 10.0 + g.width(&self.text, t).min(280.0) + 12.0 + if self.value.is_empty() { 0.0 } else { g.width(&self.value, t) } + 16.0 + 4.0
    }
    /// Digambar di tengah kotak setinggi notch tertutup.
    pub fn paint(&self, g: &Gfx, th: &Theme, r: Rect) {
        let t = Txt::new(13.0, th.fg).bold().digits();
        let mut r = r.center(self.width(g, t).min(r.w), r.h);
        r.cut_left(16.0);
        g.text(self.icon, r.cut_left(16.0), Txt::icon(16.0, if self.warn { ORANGE } else { th.fg }).bold());
        r.cut_left(10.0);
        r.cut_right(16.0);
        if !self.value.is_empty() {
            let w = g.width(&self.value, t).max(if self.level.is_some() { 38.0 } else { 0.0 });
            g.text(&self.value, r.cut_right(w + 1.0), t.right());
            r.cut_right(12.0);
        }
        match self.level {
            Some(v) => {
                let bar = r.center(r.w, 6.0);
                g.fill(bar, 3.0, th.track);
                g.fill(rect(bar.x, bar.y, bar.w * v.clamp(0.0, 1.0), 6.0), 3.0, th.accent);
            }
            None => g.text(&self.text, r, t),
        }
    }
}

/// Kapan notch melebar atau terbuka sebentar sendiri.
#[derive(Default)]
pub struct Glancer {
    every: i32,
    next: f64,
    until: f64,
    pub on: bool,
}

impl Glancer {
    /// `every` dalam menit; 0 berarti tidak mengintip.
    pub fn update(&mut self, now: f64, every: i32) -> bool {
        let gap = every as f64 * 60_000.0;
        if every == 0 {
            (self.every, self.on) = (0, false);
        } else if every != self.every {
            (self.every, self.next, self.on) = (every, now + gap, false);
        } else if self.on && now >= self.until {
            (self.on, self.next) = (false, now + gap);
        } else if !self.on && now >= self.next {
            (self.on, self.until) = (true, now + GLANCE);
        }
        self.on
    }
}

/// Sepasang mata yang mengikuti mouse dan berkedip.
pub struct Eyes {
    sight: (f32, f32),
    mouse: (i32, i32),
    moved: f64,
    drawn: f64,
    blink: f64,
    wander: (f32, f32),
    wander_at: f64,
    wander_until: f64,
    seed: u32,
    pub next: f64,
    /// 1 berarti terpejam, selama kata sandi diketik.
    shut: Anim,
    shy: bool,
}

impl Default for Eyes {
    fn default() -> Self {
        Eyes { sight: (0.0, 0.0), mouse: (0, 0), moved: 0.0, drawn: 0.0, blink: 2000.0, wander: (0.0, 0.0), wander_at: 6000.0, wander_until: 0.0, seed: 0x1234_5678, next: 0.0, shut: Anim::still(0.0), shy: false }
    }
}

const LID: f64 = 78.0;

impl Eyes {
    pub fn shut_for(&mut self, on: bool, now: f64, time: f64) {
        self.shy = on;
        self.shut.go(now, if on { 1.0 } else { 0.0 }, time, Ease::Smooth);
        self.next = now;
    }
    /// Memandang ke arah ini, untuk foto.
    #[cfg(test)]
    pub fn face(&mut self, x: f32, y: f32) {
        (self.sight, self.next, self.blink) = ((x, y), f64::MAX, f64::MAX);
    }
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32
    }
    /// Bukaan kelopak: 1 terbuka, hampir 0 saat berkedip.
    fn lid(&self, now: f64) -> f32 {
        let t = (now - self.blink) / LID;
        // Menutup cepat lalu mengendap, dan membuka dengan gerak yang sama secara terbalik.
        if (0.0..2.0).contains(&t) { 1.0 - 0.94 * (1.0 - (t as f32 - 1.0).abs().powi(3)) } else { 1.0 }
    }
    /// `here` letak matanya di layar. Mengembalikan benar bila perlu digambar lagi.
    fn look(&mut self, now: f64, here: (i32, i32), follows: bool) -> bool {
        if self.shy || self.shut.moving(now) {
            self.next = now + if self.shut.moving(now) { 16.0 } else { 140.0 };
            return self.shut.moving(now);
        }
        let passed = ((now - self.drawn) / 1000.0).min(0.2) as f32;
        self.drawn = now;
        let blinking = (0.0..LID * 2.0 + 40.0).contains(&(now - self.blink));
        if now >= self.blink + LID * 2.0 + 40.0 {
            // Sesekali berkedip dua kali, seperti mata sungguhan.
            self.blink = now + if self.random() < 0.2 { 160.0 } else { 2600.0 + self.random() as f64 * 4500.0 };
        }
        let mouse = window::cursor();
        if mouse != self.mouse {
            (self.mouse, self.moved, self.wander_at) = (mouse, now, now + 5000.0 + self.random() as f64 * 5000.0);
        }
        let still = now - self.moved > 1000.0;
        // Mouse yang lama diam membuatnya melihat-lihat sebentar.
        if (still || !follows) && now >= self.wander_at {
            self.wander = (self.random() * 1.7 - 0.85, self.random() * 1.1 - 0.35);
            self.wander_until = now + 900.0 + self.random() as f64 * 1300.0;
            self.wander_at = self.wander_until + 4000.0 + self.random() as f64 * 6000.0;
        }
        // Makin jauh mouse-nya makin penuh lirikannya, tetapi tidak pernah tersentak ke ujung.
        let toward = |d: i32, soft: f32| d as f32 / (d.abs() as f32 + soft);
        let goal = if now < self.wander_until && (still || !follows) {
            self.wander
        } else if follows {
            (toward(mouse.0 - here.0, 190.0), toward(mouse.1 - here.1, 170.0))
        } else {
            (0.0, 0.0)
        };
        let (dx, dy, share) = (goal.0 - self.sight.0, goal.1 - self.sight.1, 1.0 - (-passed / 0.075).exp());
        let settled = dx.abs() < 0.012 && dy.abs() < 0.012;
        if !settled {
            self.sight = (self.sight.0 + dx * share, self.sight.1 + dy * share);
        }
        self.next = now + if blinking { 16.0 } else if settled && still { 140.0 } else { 30.0 };
        !settled || blinking
    }

    fn paint(&self, g: &Gfx, th: &Theme, style: EyeStyle, mid: (f32, f32), now: f64) {
        let glow = style == EyeStyle::Glow;
        let ink = if glow && !th.light { WHITE } else { th.fg };
        let shut = self.shut.at(now);
        let (x, y, open) = (self.sight.0 * (1.0 - shut), self.sight.1 * (1.0 - shut), (self.lid(now) * (1.0 - shut * 1.15)).max(0.0));
        for side in [-1.0, 1.0] {
            // Mata yang lebih dekat ke arah pandang sedikit membesar, jadi wajahnya terasa menoleh.
            let near = 1.0 + side * x * 0.1;
            let at = if glow { (mid.0 + side * 12.0 + x * 9.0, mid.1 + y * 3.6) } else { (mid.0 + side * 9.0, mid.1) };
            if glow && !th.light {
                g.halo(at.0, at.1, 13.5 * near, 14.0 * (0.45 + 0.55 * open), [rgba(0x78BEFF, 150), rgba(0x50A0FF, 84), rgba(0x3C8CFF, 0)]);
            }
            if shut > 0.6 {
                // Kelopak tertutup sebagai lengkung ke bawah.
                let (half, drop) = (if glow { 5.6 } else { 5.4 }, ((shut - 0.6) / 0.4).clamp(0.0, 1.0));
                let points: Vec<_> = (0..=8).map(|i| i as f32 / 8.0).map(|t| (at.0 - half + 2.0 * half * t, at.1 + 2.0 * t * (1.0 - t) * 6.4 * drop)).collect();
                g.curve(&points, ink, 2.2);
                continue;
            }
            if glow {
                let (w, h) = (4.7 * near, (7.4 * near * open).max(0.8));
                g.fill(rect(at.0 - w, at.1 - h, w * 2.0, h * 2.0), 4.7, ink);
            } else {
                g.oval(at.0, at.1, 5.4, (6.6 * open).max(0.7), ink);
                if open > 0.4 {
                    g.oval(at.0 + x * 2.3, at.1 + y * 2.8, 2.7, 2.7 * open, th.surface);
                }
            }
        }
    }
}

struct Activity {
    /// Kosong berarti sampul lagu.
    icon: &'static str,
    text: String,
    sings: bool,
    /// Titik status sesi AI, sendirian atau di sebelah kegiatan lain.
    dot: Option<Color>,
}

/// Kegiatan yang hanya berupa titik dan teksnya.
const ONLY_DOT: &str = " ";

impl Activity {
    /// Ruang untuk titik, lalu sampul atau ikon, di kiri teksnya.
    fn lead(&self) -> f32 {
        let dot = if self.dot.is_some() { 15.0 } else { 0.0 };
        dot + if self.icon == ONLY_DOT { 0.0 } else if self.icon.is_empty() { 28.0 } else { 20.0 }
    }
}

/// Baris lirik di notch tertutup: naik saat berganti, menyala bertahap selagi dinyanyikan, dan berjalan ke samping bila tidak muat.
#[derive(Default)]
pub(super) struct Sung {
    text: String,
    key: String,
    /// Sudah berapa lama dinyanyikan saat terakhir disamakan, perkiraan lama menyanyikannya, dan laju lagunya.
    at: f64,
    long: f64,
    rate: f64,
    since: f64,
    /// Kapan barisnya mulai tampil; kapan, berapa lama, dan sejauh apa berjalan ke samping.
    shown: f64,
    walk: (f64, f64, f32),
    drawn: f64,
}
impl Sung {
    fn now(&self, now: f64) -> f64 {
        self.at + (now - self.since) * self.rate
    }
    /// Bagian yang sudah menyala, 0 sampai 1.
    fn done(&self, now: f64) -> f32 {
        if self.long <= 0.0 { 1.0 } else { (self.now(now) / self.long).clamp(0.0, 1.0) as f32 }
    }
    fn moving(&self, now: f64) -> bool {
        let age = now - self.shown;
        age < 240.0 || self.done(now) < 1.0 || self.walk.2 > 0.0 && age < self.walk.0 + self.walk.1 + LINE_FRAME
    }
}

/// Isi notch tertutup pada satu saat.
struct Parts {
    left: String,
    right: String,
    center: String,
    activity: Option<Activity>,
    /// Nilai cincin, baterai lemah, dan petir.
    ring: Option<(f32, bool, bool)>,
    eyes: bool,
    /// Banyaknya pengingat yang terlewat; kosong bila tidak ada.
    missed: String,
}

impl App {
    pub fn greeting(&self, now: f64) -> bool {
        self.set.greeting && !self.resting && (GREET_AT..GREET_END).contains(&now) && !self.ctl.open
    }

    /// Isi biasanya sedang digantikan pesan singkat atau sapaan.
    pub fn replaced(&self, now: f64) -> bool {
        self.hud.as_ref().is_some_and(|h| now < h.1) || self.greeting(now)
    }

    /// Menentukan bentuk notch menurut layar penuh, layar terbagi, dan intipan berkala.
    pub fn refresh_look(&mut self, now: f64) {
        let s = &self.set;
        let full = if s.fullscreen == FullscreenMode::Keep { None } else { window::fullscreen(&self.mon) };
        let special = full.is_some_and(|name| s.fullscreen_browsers || !BROWSERS.contains(&name.as_str()));
        let split = s.thin_on_split && !special && window::split(&self.mon);
        let base = match s.fullscreen {
            // Halaman yang diminta pengguna tetap tampil di atas aplikasi layar penuh sampai ditutup.
            FullscreenMode::Hide if special && self.guest.is_none() => Look::Hidden,
            FullscreenMode::Thin if special => Look::Thin,
            _ if split => Look::Thin,
            _ if s.notch_minimal => Look::Minimal,
            _ => Look::Full,
        };
        let every = match base {
            Look::Hidden => 0,
            Look::Thin => s.glance_minutes,
            _ => s.peek_minutes,
        };
        let before = self.glancer.on;
        let glancing = self.glancer.update(now, every);
        // Notch biasa sudah memperlihatkan semua isinya, jadi yang diintip halaman pertamanya.
        if glancing && !before && base == Look::Full && !self.ctl.open {
            self.ctl.peek(now, GLANCE);
            self.page = self.set.pages[0];
        }
        let look = if glancing && matches!(base, Look::Thin | Look::Minimal) { Look::Full } else { base };
        if look == self.look {
            return;
        }
        let was = std::mem::replace(&mut self.look, look);
        self.dirty = true;
        self.idle_seen.clear();
        if look == Look::Hidden {
            // Peringatan yang sedang tampil ikut hilang sebelum sempat dilihat.
            if let (false, Some(key)) = (self.alert_seen, self.alert.as_ref().map(|a| a.key)) {
                self.miss(key);
            }
            self.ctl.close();
            self.surface = None;
        }
        if (look == Look::Hidden) != (was == Look::Hidden) {
            self.win.show(look != Look::Hidden);
            if look != Look::Hidden && self.alert.is_none() && !self.alerts.is_empty() {
                self.next_alert(now);
            }
        }
    }

    fn slot(&self, slot: IdleSlot, local: i64) -> String {
        match slot {
            IdleSlot::Clock => clock::hm(local),
            IdleSlot::Date => clock::short_date(local),
            IdleSlot::Battery => self.stats.battery.map_or(String::new(), |b| format!("{b}%")),
            IdleSlot::Cpu => self.stats.cpu.map_or(String::new(), |c| format!("CPU {c}%")),
            IdleSlot::Ram => format!("RAM {}%", self.stats.ram),
            IdleSlot::Temperature | IdleSlot::Gpu | IdleSlot::GpuTemperature => self.part::<crate::parts::sensor::Sensors>().map_or(String::new(), |s| {
                s.want();
                s.hardware().slot(slot)
            }),
            IdleSlot::Tasks => lang::f("{0} tugas", &[&self.tasks.left_today(local)]),
            IdleSlot::Water => self.part::<Drink>().map_or(String::new(), |d| format!("{} {}%", lang::t("Air"), (d.progress(&self.set) * 100.0) as i32)),
            _ => String::new(),
        }
    }

    /// Selama kata sandi diketik, mata yang terpejam menggantikan kegiatan dan isi apa pun di bagian tengah.
    fn shying(&self) -> bool {
        self.set.idle_eyes && self.look == Look::Full && self.eyes.shy
    }

    fn activity(&self) -> Option<Activity> {
        if self.shying() {
            return None;
        }
        let (s, unix) = (&self.set, unix_ms());
        let music = self.track.as_ref().filter(|t| t.playing && s.show_music_in_bar);
        let note = if self.cover.is_some() { "" } else { "\u{E8D6}" };
        // Sesi AI yang butuh jawaban mengalahkan semuanya; selain itu cukup berupa titik selama ada kegiatan lain.
        let light = self.parts.iter().flatten().find_map(|p| p.light(self));
        let dot = light.as_ref().map(|l| l.0);
        let alone = |l: (Color, String, bool)| Activity { icon: ONLY_DOT, text: l.1, sings: false, dot: Some(l.0) };
        if let Some(l) = light.clone().filter(|l| l.2) {
            return Some(alone(l));
        }
        if let (true, Some(t), Found::Ready(l)) = (s.lyrics_in_bar, music, &self.lyrics) {
            let at = t.now(unix) + s.lyrics_offset_ms as i64;
            let line = l.preview(at, t.length).map_or(t.title.as_str(), |i| if l.lines[i].1.is_empty() { "♪" } else { &l.lines[i].1 });
            return Some(Activity { icon: note, text: if l.synced { line.to_owned() } else { format!("≈ {line}") }, sings: true, dot });
        }
        let plain = |icon, text| Some(Activity { icon, text, sings: false, dot: None });
        if let Some(n) = self.part::<crate::parts::update::Update>().and_then(|u| u.percent()) {
            return plain("\u{E896}", crate::lang::f("Mengunduh {0}%", &[&n]));
        }
        if let Some(t) = self.timers.running_text(unix).filter(|_| s.show_timer_in_bar) {
            return plain("\u{E916}", t);
        }
        if let Some((icon, text)) = self.parts.iter().flatten().find_map(|p| p.activity(self)) {
            return plain(icon, text);
        }
        if s.prayer_in_bar
            && let Some(a) = self.worship()
            && let (at, now) = (a.times[a.next].at, unix / 1000)
            && at - now < 900
        {
            return plain("\u{E823}", format!("{} {}", lang::t(&a.times[a.next].name), clock::left(at - now)));
        }
        music.map(|t| Activity { icon: note, text: t.title.clone(), sings: false, dot }).or_else(|| light.map(alone))
    }

    fn parts(&self) -> Parts {
        let (s, local) = (&self.set, clock::local());
        let full = self.look == Look::Full;
        let activity = if full { self.activity() } else { None };
        let center = if self.shying() { String::new() } else if full { self.slot(s.center_slot, local) } else { clock::hm(local) };
        let ring = match s.ring {
            StatusRing::Battery => self.stats.battery.map(|b| (b as f32 / 100.0, self.stats.low(), self.stats.plugged)),
            StatusRing::Tasks => Some((self.tasks.progress(local), false, false)),
            StatusRing::Water => self.part::<Drink>().map(|d| (d.progress(s), false, false)),
            _ => None,
        };
        Parts {
            left: if full { self.slot(s.left_slot, local) } else { String::new() },
            right: if full { self.slot(s.right_slot, local) } else { String::new() },
            eyes: s.idle_eyes && full && activity.is_none() && center.is_empty(),
            ring: ring.filter(|_| full),
            missed: match self.missed() {
                0 => String::new(),
                _ if !full => String::new(),
                n if n > 9 => "9+".into(),
                n => n.to_string(),
            },
            center,
            activity,
        }
    }

    fn text_style(&self) -> Txt {
        Txt::new(13.0, self.th.fg).bold().digits()
    }
    fn side_width(&self, g: &Gfx, p: &Parts, right: bool) -> f32 {
        let t = self.text_style();
        let (text, slot) = if right { (&p.right, self.set.right_slot) } else { (&p.left, self.set.left_slot) };
        let mut w = if text.is_empty() { 0.0 } else { g.width(text, t) + if self.bolt(slot) { BOLT } else { 0.0 } };
        if right && !p.missed.is_empty() {
            w += 8.0 + self.pill_width(g, p);
        }
        if !right {
            // Jarak di sebelah cincinnya tetap ada walau cincinnya dimatikan.
            w += RING_GAP;
            if let Some((v, ..)) = p.ring {
                w += 16.0 + if self.set.ring_percent { g.width(&format!("{:.0}%", v * 100.0), t) + 8.0 } else { 0.0 };
            }
        }
        w + 14.0
    }
    /// Lebar lencana jumlah pengingat yang terlewat.
    fn pill_width(&self, g: &Gfx, p: &Parts) -> f32 {
        (g.width(&p.missed, self.pill_style()) + 8.0).max(16.0)
    }
    fn pill_style(&self) -> Txt {
        Txt::new(10.5, self.th.on_accent).bold().center()
    }
    fn bolt(&self, slot: IdleSlot) -> bool {
        slot == IdleSlot::Battery && self.stats.plugged && self.stats.battery.is_some()
    }

    /// Lebar isinya sekarang, tanpa pesan singkat dan sapaan.
    pub fn idle_width(&self) -> f32 {
        self.measure_idle(&self.g, &self.parts()).0
    }

    /// Lebar yang dibutuhkan, lebar tiap sisi, dan lebar teks tengahnya.
    fn measure_idle(&self, g: &Gfx, p: &Parts) -> (f32, f32, f32) {
        let t = self.text_style();
        let side = self.side_width(g, p, false).max(self.side_width(g, p, true));
        if self.look != Look::Full {
            let w = g.width(&p.center, t);
            return ((w + 28.0 + if self.set.thin_logo { 23.0 } else { 0.0 }).max(84.0), 0.0, w);
        }
        let extra = if p.activity.is_some() && !p.center.is_empty() { g.width(&p.center, t) + 12.0 + if self.bolt(self.set.center_slot) { BOLT } else { 0.0 } } else { 0.0 };
        let (mut text, lead) = match &p.activity {
            Some(a) if a.sings => (LYRIC_WIDTH, a.lead()),
            Some(a) => (g.width(&a.text, t).min(260.0), a.lead()),
            None if p.eyes => (if self.set.eye_style == EyeStyle::Glow { 66.0 } else { 40.0 }, 0.0),
            None if p.center.is_empty() => return ((2.0 * side + 24.0).max(LEAST_WIDTH).ceil(), side, 0.0),
            None => (g.width(&p.center, t) + if self.bolt(self.set.center_slot) { BOLT } else { 0.0 }, 0.0),
        };
        let middle = |text: f32| 28.0 + lead + text + extra;
        if p.activity.as_ref().is_some_and(|a| a.sings) {
            text -= (2.0 * side + middle(text) - LYRIC_MOST).clamp(0.0, LYRIC_WIDTH - LYRIC_LEAST).floor();
        }
        ((2.0 * side + middle(text)).max(LEAST_WIDTH).ceil(), side, text)
    }

    /// Menghitung ulang isi, lebar, dan tinggi notch tertutup; digambar lagi hanya bila berubah.
    pub(super) fn refresh_idle(&mut self, now: f64) {
        let normal = self.closed_height();
        let greeting = self.greeting(now);
        let (p, hud) = (self.parts(), self.hud.as_ref().filter(|h| now < h.1).map(|h| h.0.clone()));
        let (width, height) = if let Some(h) = &hud {
            (h.width(&self.g, self.text_style()).max(LEAST_WIDTH).ceil(), normal)
        } else if greeting {
            ((self.g.width(&lang::t("Halo"), self.hello()) + 60.0).max(LEAST_WIDTH).ceil(), normal)
        } else if self.look == Look::Thin {
            (THIN_WIDTH, THIN_HEIGHT)
        } else {
            (self.measure_idle(&self.g, &p).0, normal)
        };
        let seen = format!("{greeting}|{hud:?}|{}", self.sign(&p));
        if seen != self.idle_seen {
            (self.idle_seen, self.dirty) = (seen, true);
        }
        let time = self.ms(260.0);
        self.closed_w.go(now, width, time, Ease::Smooth);
        self.closed_h.go(now, height, time, Ease::Smooth);
        if greeting {
            self.dirty = true;
        }
        // Selama tertutup pesan singkat, notch terbuka, atau animasi Windows mati, matanya diam.
        self.eyes_on = p.eyes && hud.is_none() && !self.ctl.open && self.motion;
        if self.eyes_on && now >= self.eyes.next {
            let (k, mid) = (self.k(), self.middle());
            let here = (mid, self.mon.roof + ((self.top() + normal / 2.0) * k) as i32);
            self.dirty |= self.eyes.look(now, here, self.set.eyes_follow);
        }
        if !self.ctl.open && p.activity.as_ref().is_some_and(|a| a.sings) && self.sings(now) {
            self.follow_song(self.measure_idle(&self.g, &p).2, now);
        }
    }

    /// Semua yang tampil di notch tertutup, untuk mengetahui apakah ada yang berganti.
    fn sign(&self, p: &Parts) -> String {
        let act = p.activity.as_ref().map(|a| (a.icon, a.text.as_str(), a.dot));
        format!("{:?}|{}|{}|{}|{act:?}|{:?}|{}|{}|{}|{}", self.look, p.left, p.center, p.right, p.ring, self.stats.plugged, self.cover.as_ref().map_or(0, |c| c.0.id), p.missed, p.eyes)
    }
    /// Yang sedang tampil di contoh notch, misalnya di Pengaturan, berikut yang bisa berganti tanpa mengubah setelannya.
    pub fn sample_sign(&self) -> String {
        format!("{}|{}|{}|{:?}", self.sign(&self.parts()), self.glass_id(), self.motion, (self.mon.w, self.mon.dpi))
    }
    /// Mata sedang menempati bagian tengahnya.
    pub fn shows_eyes(&self) -> bool {
        self.parts().eyes
    }
    /// Mata di contoh notch melirik dari letaknya sendiri di layar, dan terpejam bersama mata yang asli. Benar bila perlu digambar lagi.
    pub fn glance_from(&self, eyes: &mut Eyes, here: (i32, i32), now: f64) -> bool {
        (eyes.shut, eyes.shy) = (self.eyes.shut, self.eyes.shy);
        self.motion && now >= eyes.next && eyes.look(now, here, self.set.eyes_follow)
    }

    /// Tulisan sapaannya.
    pub fn hello(&self) -> Txt {
        Txt { face: Face::Script, ..Txt::new(17.0, self.th.fg) }.bold()
    }

    /// Mengikuti lagunya: baris mana yang dinyanyikan dan sudah sampai mana. `room` lebar tempatnya.
    fn follow_song(&mut self, room: f32, now: f64) {
        let (unix, glow) = (unix_ms(), self.set.lyrics_glow && self.motion);
        let (Some(t), Found::Ready(l)) = (&self.track, &self.lyrics) else { return };
        let position = t.now(unix) + self.set.lyrics_offset_ms as i64;
        let index = l.preview(position, t.length);
        // Sebelum baris pertama, judulnya memperkenalkan lagunya.
        let words = index.map_or(t.title.as_str(), |i| if l.lines[i].1.is_empty() { "♪" } else { &l.lines[i].1 });
        let text = if l.synced { words.to_owned() } else { format!("≈ {words}") };
        let key = format!("{}|{}|{index:?}|{text}", t.app, t.title);
        let long = index.filter(|_| glow).map_or(0, |i| l.sung_for(i)) as f64;
        let at = index.map_or(0, |i| position - l.lines[i].0) as f64;
        let wait = l.next_at(position).map(|n| (n - position) as f64);
        let rate = t.rate.max(0.0);
        let s = &mut self.sung;
        let fresh = s.key != key;
        // Laporan posisi yang sedikit bergeser tidak perlu membuat nyalanya tersentak.
        if fresh || (long, rate) != (s.long, s.rate) || long > 0.0 && (s.now(now) - at).abs() >= 180.0 {
            (s.at, s.long, s.rate, s.since) = (at, long, rate, now);
            self.dirty = true;
        }
        if fresh {
            let over = self.g.width(&text, lyric_style(&self.th)) - room;
            s.walk = (0.0, 0.0, 0.0);
            if over > 0.0 && self.motion {
                let span = wait.unwrap_or(5000.0).clamp(900.0, 9000.0);
                // Yang sedang menyala tetap di sekitar tengah kotaknya.
                let (left, whole) = ((long - at) / rate.max(0.1), (room + over) as f64);
                let (reach, end) = (room as f64 * 0.55 / whole, room as f64 * 0.8 / whole);
                let (start, length) = if long > 0.0 && left > 900.0 { (left * reach, left * (1.0 - reach - (1.0 - end) * 0.3).max(0.2)) } else { (span * 0.2, span * 0.55) };
                s.walk = (start, length, over + 2.0);
            }
            (s.key, s.text, s.shown, self.dirty) = (key, text, now, true);
        }
        if s.moving(now) && now - s.drawn >= LINE_FRAME - 1.0 {
            (s.drawn, self.dirty) = (now, true);
        }
    }
    /// Kapan baris liriknya perlu digambar lagi.
    pub(super) fn lyric_wake(&self, now: f64) -> Option<f64> {
        (self.sings(now) && self.sung.moving(now)).then_some(self.sung.drawn + LINE_FRAME)
    }
    fn paint_sung(&self, g: &Gfx, room: Rect, now: f64) {
        let (s, t) = (&self.sung, lyric_style(&self.th));
        let wide = g.width(&s.text, t);
        let fits = wide <= room.w || self.motion;
        let Ok(l) = g.layout(&s.text, &t, if fits { wide + 1.0 } else { room.w }, 17.3) else { return };
        let (age, over) = (if self.motion { now - s.shown } else { 1e9 }, wide - room.w);
        let ease = |share: f64| 1.0 - (1.0 - share.clamp(0.0, 1.0)).powi(3) as f32;
        let walked = if s.walk.2 > 0.0 { ((age - s.walk.0) / s.walk.1.max(1.0)).clamp(0.0, 1.0) as f32 * s.walk.2 } else { 0.0 };
        let x = room.x + (-over / 2.0).max(0.0) - walked;
        let y = room.cy() - 9.0 + 7.0 * (1.0 - ease(age / 220.0));
        let (alpha, done) = (g.alpha.get(), s.done(now));
        g.alpha.set(alpha * (age / 180.0).clamp(0.0, 1.0) as f32);
        g.clip(room.center(room.w, 22.0));
        if done >= 1.0 {
            g.draw(&l, x, y, t.color);
        } else if from_right(&s.text) {
            g.sung_back(&l, x, y, t.color, wide - done * (wide + SOFT), SOFT, UNSUNG);
        } else {
            g.sung(&l, x, y, t.color, -SOFT + done * (wide + SOFT), SOFT, UNSUNG);
        }
        g.unclip();
        g.alpha.set(alpha);
    }

    /// `r` kotak notch tertutup seukuran tujuannya.
    pub fn paint_idle(&self, g: &Gfx, r: Rect, now: f64, eyes: &Eyes) {
        let (th, t) = (&self.th, self.text_style());
        if let Some((h, _)) = self.hud.as_ref().filter(|h| now < h.1) {
            return h.paint(g, th, r);
        }
        if self.greeting(now) {
            // Terbuka dari kiri, seperti sedang ditulis.
            let hello = lang::t("Halo");
            let w = g.width(&hello, self.hello());
            let share = (((now - GREET_AT - 120.0) / 900.0).clamp(0.0, 1.0)) as f32;
            let eased = if share < 0.5 { 4.0 * share.powi(3) } else { 1.0 - (2.0 - 2.0 * share).powi(3) / 2.0 };
            let at = rect(r.cx() - w / 2.0, r.y, w + 4.0, r.h);
            g.clip(rect(at.x, at.y, at.w * eased, at.h));
            g.text(&hello, at, self.hello());
            return g.unclip();
        }
        if self.look == Look::Thin {
            if self.set.thin_logo {
                g.logo(r.cx() - 6.5, r.cy() - 6.5, 13.0, th.accent);
            }
            return;
        }
        let p = self.parts();
        let (_, side, text) = self.measure_idle(g, &p);
        if self.look == Look::Minimal {
            let lead = if self.set.thin_logo { 23.0 } else { 0.0 };
            let x = r.cx() - (text + lead) / 2.0;
            if lead > 0.0 {
                g.logo(x, r.cy() - 7.5, 15.0, th.accent);
            }
            return g.text(&p.center, rect(x + lead, r.y, text + 2.0, r.h), t);
        }

        let write = |text: &str, slot: IdleSlot, mut x: f32| {
            if self.bolt(slot) && !text.is_empty() {
                g.text("\u{E945}", rect(x, r.y, 11.0, r.h), Txt::icon(11.0, th.accent_text).bold());
                x += BOLT;
            }
            let low = slot == IdleSlot::Battery && self.stats.low();
            g.text(text, rect(x, r.y, 400.0, r.h), if low { Txt { color: RED, ..t } } else { t });
        };
        let mut x = r.x + 14.0;
        if let Some((v, low, bolt)) = p.ring {
            let at = rect(x, r.cy() - 8.0, 16.0, 16.0);
            g.ring(at, v, if low { RED } else { th.accent }, th.track);
            if bolt {
                g.text("\u{E945}", at, Txt::icon(8.0, th.fg));
            }
            x += 16.0;
        }
        x += RING_GAP;
        if let Some((v, ..)) = p.ring {
            if self.set.ring_percent {
                let s = format!("{:.0}%", v * 100.0);
                write(&s, IdleSlot::Empty, x - 1.0);
                x += g.width(&s, t) + 8.0;
            }
        }
        write(&p.left, self.set.left_slot, x);
        write(&p.right, self.set.right_slot, r.right() - self.side_width(g, &p, true));
        if !p.missed.is_empty() {
            let w = self.pill_width(g, &p);
            let pill = rect(r.right() - 14.0 - w, r.cy() - 8.0, w, 16.0);
            g.fill(pill, 8.0, th.accent);
            g.text(&p.missed, pill, self.pill_style());
        }

        let mid = rect(r.x + side + 14.0, r.y, (r.w - 2.0 * side - 28.0).max(0.0), r.h);
        if p.eyes {
            return eyes.paint(g, th, self.set.eye_style, (mid.cx(), mid.cy()), now);
        }
        let Some(a) = &p.activity else { return write(&p.center, self.set.center_slot, mid.cx() - text / 2.0) };
        let lead = a.lead();
        let extra = if p.center.is_empty() { 0.0 } else { g.width(&p.center, t) + 12.0 + if self.bolt(self.set.center_slot) { BOLT } else { 0.0 } };
        let x = mid.cx() - (lead + text + extra) / 2.0;
        if let Some(c) = a.dot {
            g.dot(x + 4.0, r.cy() + 0.5, 4.0, c);
        }
        let next = x + if a.dot.is_some() { 15.0 } else { 0.0 };
        if let (true, Some((pic, _))) = (a.icon.is_empty(), &self.cover) {
            g.picture(pic, rect(next, r.cy() - 10.0, 20.0, 20.0), 5.0);
        } else if a.icon != ONLY_DOT {
            g.text(a.icon, rect(next, r.y + 1.0, 14.0, r.h), Txt::icon(13.0, th.fg));
        }
        if a.sings {
            self.paint_sung(g, rect(x + lead, r.y, text, r.h), now);
        } else {
            g.text(&a.text, rect(x + lead, r.y, text + 1.0, r.h), t.digits());
        }
        if extra > 0.0 {
            write(&p.center, self.set.center_slot, x + lead + text + 12.0);
        }
    }

    /// Lirik sedang menempati bagian tengahnya.
    pub(super) fn sings(&self, now: f64) -> bool {
        self.hud.as_ref().is_none_or(|h| now >= h.1) && self.has_song(now)
    }
    /// Sama, walau sedang tertutup pesan singkat; warna sampulnya tetap di tempatnya.
    pub(super) fn has_song(&self, now: f64) -> bool {
        self.look == Look::Full && !self.greeting(now) && self.activity().is_some_and(|a| a.sings)
    }

    pub fn show_hud(&mut self, h: Hud, now: f64) {
        self.hud = Some((h, now + 1600.0));
        self.dirty = true;
    }

    /// Cara membuka notch menurut pengaturan.
    pub(super) fn by_click(&self) -> bool {
        self.set.trigger == NotchTrigger::Click
    }
}

fn lyric_style(th: &Theme) -> Txt {
    Txt { weight: 700, ..Txt::new(13.0, th.fg) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mengintip_berkala() {
        let mut g = Glancer::default();
        assert!(!g.update(0.0, 5));
        assert!(!g.update(299_999.0, 5));
        assert!(g.update(300_000.0, 5) && g.update(305_999.0, 5));
        assert!(!g.update(306_000.0, 5));
        assert!(g.update(606_000.0, 5));
        assert!(!g.update(606_001.0, 0));
        assert!(!g.update(900_000.0, 5), "menyalakannya lagi mulai dari awal");
    }
}

#[cfg(test)]
mod song {
    use super::*;

    #[test]
    fn baris_lirik_menyala_bertahap_lalu_berhenti_menggambar() {
        let mut a = App::trial("lirik-tertutup");
        (a.motion, a.look) = (true, Look::Full);
        a.sample();
        a.timers = Default::default();
        let now = 10_000.0;
        a.refresh_idle(now);
        assert_eq!(a.sung.text, "Ini baris yang sedang dinyanyikan");
        let done = a.sung.done(now);
        assert!(done > 0.0 && done < 1.0, "baru dinyanyikan sebagian: {done}");
        assert!(a.sung.done(now + 500.0) > done && a.lyric_wake(now).is_some_and(|t| t <= now + LINE_FRAME));
        assert!(!a.sung.moving(now + 60_000.0), "setelah menyala penuh tidak digambar terus");
        a.set.lyrics_glow = false;
        a.refresh_idle(now + 10.0);
        assert_eq!(a.sung.done(now + 10.0), 1.0, "tanpa karaoke langsung menyala penuh");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn baris_yang_tidak_muat_berjalan_ke_samping() {
        let mut a = App::trial("lirik-panjang");
        (a.motion, a.look) = (true, Look::Full);
        a.sample();
        a.follow_song(100.0, 10_000.0);
        let (start, length, far) = a.sung.walk;
        assert!(start > 0.0 && length > 0.0 && far > 50.0, "{:?}", a.sung.walk);
        a.follow_song(400.0, 10_050.0);
        assert_eq!(a.sung.walk.2, far, "selama barisnya sama, jalannya tidak dihitung ulang");
        let _ = std::fs::remove_dir_all(a.folder());
    }
}

#[cfg(test)]
mod shy {
    use super::*;

    #[test]
    fn mode_pesawat_mengingat_yang_tadinya_menyala() {
        use crate::{Act, news::News, parts::trial, settings::ControlModule, win::radio::Change};
        trial("pesawat", |a| {
            (a.wifi, a.bluetooth) = (Some(true), Some(false));
            a.act(Act::Airplane(true));
            assert_eq!((a.wifi, &a.turning[..]), (Some(true), &[ControlModule::Airplane][..]), "ubinnya baru berganti setelah radionya benar-benar mati");
            a.act(Act::Airplane(true));
            assert_eq!(a.turning.len(), 1, "klik berikutnya diabaikan selama masih diubah");
            let heard = |a: &mut App, wifi, c, done| a.heard(News::Radios { wifi: Some(wifi), bluetooth: Some(false), network: String::new(), hotspot: None, turned: Some((c, done)) }, 0.0);
            heard(a, false, Change::Airplane { wifi: Some(false), bluetooth: None }, true);
            assert!(a.turning.is_empty() && a.wifi == Some(false) && a.hud.is_none());
            a.act(Act::Wifi(true));
            heard(a, false, Change::Wifi(true), false);
            assert!(a.hud.as_ref().is_some_and(|h| h.0.warn && h.0.text.contains("Wi-Fi")), "ditolak Windows");
            // Cahaya malam punya jalurnya sendiri, dan tidak terganggu radio yang masih dibaca.
            (a.hud, a.night) = (None, Some(false));
            a.act(Act::Night(true));
            a.act(Act::Night(true));
            assert_eq!(a.turning, [ControlModule::NightLight]);
            heard(a, true, Change::Wifi(true), true);
            assert_eq!((a.night, a.turning.len()), (Some(false), 1));
            a.heard(News::Night(Some(true), Some(true)), 0.0);
            assert!(a.night == Some(true) && a.turning.is_empty() && a.hud.is_none());
            a.heard(News::Night(Some(true), Some(false)), 0.0);
            assert!(a.hud.as_ref().is_some_and(|h| h.0.warn));
        });
    }

    #[test]
    fn mata_terpejam_lalu_terbuka_lagi() {
        let mut e = Eyes::default();
        e.shut_for(true, 1000.0, 170.0);
        assert!(e.look(1050.0, (0, 0), true) && e.shut.at(1050.0) > 0.0, "sedang menutup");
        assert!(!e.look(1200.0, (0, 0), true) && e.shut.at(1200.0) == 1.0, "tetap terpejam tanpa menggambar terus");
        e.shut_for(false, 2000.0, 260.0);
        assert!(e.look(2010.0, (0, 0), true) && e.shut.at(2300.0) == 0.0);
    }

    #[test]
    fn kedipnya_menutup_cepat_lalu_membuka_dengan_gerak_yang_sama() {
        let e = Eyes { blink: 1000.0, ..Default::default() };
        for (age, open) in [(-1.0, 1.0), (0.0, 1.0), (39.0, 0.1775), (78.0, 0.06), (117.0, 0.1775), (156.0, 1.0)] {
            assert!((e.lid(1000.0 + age) - open).abs() < 1e-3, "{age} md: {}", e.lid(1000.0 + age));
        }
    }

    #[test]
    fn mata_terpejam_menggantikan_isi_tengah_selama_kata_sandi() {
        crate::parts::trial("mata-sandi", |a| {
            a.sample();
            a.timers = Default::default();
            (a.look, a.set.idle_eyes, a.set.center_slot) = (Look::Full, true, IdleSlot::Date);
            let filled = |a: &App| a.parts().activity.is_some() && !a.parts().center.is_empty() && !a.shows_eyes() && a.has_song(10_000.0);
            assert!(filled(a), "lagu dan tanggalnya tampil, jadi tidak ada tempat untuk matanya");
            a.shut_eyes(true);
            assert!(a.shows_eyes() && a.parts().activity.is_none() && a.parts().center.is_empty() && !a.has_song(10_000.0));
            a.look = Look::Minimal;
            assert!(!a.shows_eyes() && !a.parts().center.is_empty(), "notch minimal tetap berisi jam");
            (a.look, a.set.idle_eyes) = (Look::Full, false);
            assert!(filled(a), "matanya memang tidak dipakai");
            a.set.idle_eyes = true;
            a.shut_eyes(false);
            assert!(filled(a), "isinya kembali");
            (a.track, a.set.center_slot) = (None, IdleSlot::Empty);
            crate::parts::coding::sample_off(a, false);
            assert!(a.shows_eyes(), "tanpa kegiatan dan isi, matanya yang tampil");
        });
    }

    #[test]
    fn mata_hanya_bergerak_selagi_terlihat() {
        crate::parts::trial("mata-diam", |a| {
            (a.look, a.set.idle_eyes, a.set.center_slot) = (Look::Full, true, IdleSlot::Empty);
            crate::parts::coding::sample_off(a, false);
            // Selama bergerak, giliran berikutnya tidak boleh tertinggal di masa lalu: lingkaran utamanya akan berputar tanpa henti.
            let moves = |a: &mut App, now: f64| {
                a.refresh_idle(now);
                assert!(!a.eyes_on || a.eyes.next > now, "{now}: {}", a.eyes.next);
                a.eyes_on
            };
            assert!(moves(a, 10_000.0));
            a.hud = Some((Hud::text("", "Pesan"), f64::MAX));
            assert!(!moves(a, 20_000.0), "tertutup pesan singkat");
            a.hud = None;
            a.motion = false;
            assert!(!moves(a, 30_000.0), "animasi Windows dimatikan");
            a.motion = true;
            a.ctl.toggle_pin();
            assert!(a.ctl.open && !moves(a, 40_000.0), "notch terbuka");
            a.ctl.toggle_pin();
            a.ctl.close();
            assert!(moves(a, 50_000.0));
        });
    }
}
