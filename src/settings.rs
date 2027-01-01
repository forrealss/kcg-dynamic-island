//! Pengaturan. Nama dan nilainya sama dengan HanzDeck versi C#, jadi berkasnya bisa saling dipakai.
use crate::Page;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// Enum yang ditulis dengan namanya, beserta daftar semua nilainya.
macro_rules! choices {
    ($($(#[$m:meta])* $name:ident { $($v:ident),+ $(,)? })+) => { $(
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
        pub enum $name { $($v),+ }
        #[allow(dead_code)]
        impl $name { pub const ALL: &'static [$name] = &[$($name::$v),+]; }
    )+ };
}

choices! {
    NotchTheme { Windows, Dark, Light, Custom }
    NotchStyle { Attached, Floating }
    NotchBackdrop { Plain, Glass }
    SurfaceFill { Plain, Soft, Full }
    IdleSlot { Empty, Clock, Date, Battery, Cpu, Ram, Tasks, Water, Temperature, Gpu, GpuTemperature }
    StatusRing { None, Battery, Water, Tasks }
    EyeStyle { Glow, Classic }
    ClockStyle { Auto, Hours24, Hours12 }
    NotchTrigger { Hover, Click }
    /// Yang dilakukan notch selama aplikasi lain memakai layar penuh.
    FullscreenMode { Hide, Thin, Keep }
    PomodoroStyle { Blocks, Wheel }
    MusicStyle { Cover, Cassette }
    WorshipMode { Prayer, Custom }
    PrayerMethod { Kemenag, Jakim, Muis, MuslimWorldLeague, Egypt, Karachi, UmmAlQura, NorthAmerica, Turkey }
    PrayerStyle { Sky, Ring }
    AlertStyle { Card, Line }
    AlertDuration { Short, Normal, Long }
    AlertSound { None, Bell, Soft, Rise }
    PrayerSound { Tone, Takbir, File, None }
    ControlModule { Wifi, Bluetooth, Hotspot, Airplane, Mute, Quiet, DarkMode, Lock, Capture, Power, Display, Sound, Music, Cast, Project }
    ControlSize { Small, Medium, Large }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Place {
    #[serde(alias = "name")]
    pub name: String,
    #[serde(rename = "Latitude", alias = "lat")]
    pub lat: f64,
    #[serde(rename = "Longitude", alias = "lon")]
    pub lon: f64,
    /// Nama IANA, misalnya Asia/Jakarta.
    #[serde(rename = "TimeZone", alias = "zone", default)]
    pub zone: String,
    #[serde(alias = "elevation", default)]
    pub elevation: f64,
    #[serde(alias = "region", default)]
    pub region: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Shortcut {
    pub name: String,
    pub target: String,
    /// Ikon dari huruf ikon Windows; None berarti memakai ikon umum.
    #[serde(default)]
    pub glyph: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CustomTime {
    pub name: String,
    /// "05:30:00"
    pub at: String,
}

impl CustomTime {
    pub fn minutes(&self) -> i64 {
        let mut p = self.at.split(':').map(|n| n.parse::<i64>().unwrap_or(0));
        p.next().unwrap_or(0) * 60 + p.next().unwrap_or(0)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Settings {
    pub clock: ClockStyle,
    pub theme: NotchTheme,
    pub accent: String,
    pub style: NotchStyle,
    pub backdrop: NotchBackdrop,
    pub glass_blur: i32,
    pub glass_tint: i32,
    pub top_margin: i32,
    pub closed_height: i32,
    pub opacity_percent: i32,
    /// 0 mengikuti lebar layar.
    pub scale_percent: i32,
    pub surface_color: String,
    pub surface_color2: String,
    pub surface_fill: SurfaceFill,
    pub surface_grain: i32,
    /// Nama perangkat layar tempat notch berada; kosong berarti layar utama.
    pub notch_monitor: String,
    /// Geseran dari tengah layar, dalam piksel tanpa skala.
    pub notch_offset: i32,
    pub notch_locked: bool,
    pub notch_minimal: bool,
    pub peek_minutes: i32,
    pub thin_logo: bool,
    pub idle_eyes: bool,
    pub eye_style: EyeStyle,
    pub eyes_follow: bool,
    pub greeting: bool,
    pub keep_open: bool,
    pub left_slot: IdleSlot,
    pub center_slot: IdleSlot,
    pub right_slot: IdleSlot,
    pub ring: StatusRing,
    pub ring_percent: bool,
    pub trigger: NotchTrigger,
    pub remember_last_page: bool,
    pub last_page: Page,
    pub fullscreen: FullscreenMode,
    pub fullscreen_browsers: bool,
    pub thin_on_split: bool,
    pub glance_minutes: i32,
    pub nav_on_hover: bool,
    pub fast_animation: bool,
    pub compact_notch: bool,
    /// Halaman yang tampil, sesuai urutan.
    pub pages: Vec<Page>,
    /// Halaman yang sudah pernah dikenal berkas ini; halaman baru dari pembaruan ditambahkan sendiri.
    pub known_pages: Vec<Page>,
    pub show_music_in_bar: bool,
    pub lyrics_in_bar: bool,
    pub lyrics_glow: bool,
    pub music_style: MusicStyle,
    pub lyrics_online: bool,
    pub lyrics_offset_ms: i32,
    pub music_web_url: String,
    pub home_wide: bool,
    pub shortcuts: Vec<Shortcut>,
    pub show_timer_in_bar: bool,
    pub pomodoro_style: PomodoroStyle,
    pub pomodoro_focus: i32,
    pub pomodoro_short: i32,
    pub pomodoro_long: i32,
    pub pomodoro_long_every: i32,
    pub pomodoro_auto_next: bool,
    pub pomodoro_sound: bool,
    pub task_alerts: bool,
    pub task_morning_hour: i32,
    pub place: Option<Place>,
    pub weather_place: Option<Place>,
    pub fahrenheit: bool,
    pub worship: WorshipMode,
    pub prayer_method: PrayerMethod,
    pub hanafi_asr: bool,
    /// Koreksi menit untuk Imsak sampai Isya.
    pub prayer_corrections: Vec<i32>,
    pub hijri_correction: i32,
    pub prayer_style: PrayerStyle,
    pub custom_times: Vec<CustomTime>,
    pub prayer_alerts: bool,
    pub prayer_early_minutes: i32,
    pub prayer_in_bar: bool,
    pub prayer_sound: PrayerSound,
    pub prayer_sound_file: String,
    pub prayer_volume: i32,
    pub prayer_takbir_seconds: i32,
    pub prayer_pause_music: bool,
    pub control_modules: Vec<ControlModule>,
    pub known_modules: Vec<ControlModule>,
    pub control_size: ControlSize,
    pub control_opacity: i32,
    pub hud_volume: bool,
    pub hud_brightness: bool,
    pub hud_power: bool,
    pub hud_network: bool,
    pub hud_headset: bool,
    pub headset_pauses_music: bool,
    pub hud_caps_lock: bool,
    pub quiet_mode: bool,
    pub alert_sound: AlertSound,
    pub alert_volume: i32,
    pub alert_style: AlertStyle,
    pub alert_duration: AlertDuration,
    /// None berarti mengikuti layar.
    pub fps: Option<i32>,
    /// Setelan versi C# yang fiturnya belum ada di sini; disimpan kembali apa adanya.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

pub const ACCENTS: [(&str, &str); 5] = [("#34C759", "Hijau"), ("#0A84FF", "Biru"), ("#FF9F0A", "Jingga"), ("#FF6482", "Merah muda"), ("#BF5AF2", "Ungu")];
pub const SCALES: [i32; 5] = [0, 100, 115, 130, 150];
pub const RATES: [i32; 4] = [30, 60, 120, 144];
pub const GLANCES: [i32; 6] = [0, 5, 10, 15, 30, 60];

fn all_pages() -> Vec<Page> {
    Page::NAV.iter().map(|p| p.0).collect()
}

impl Default for Settings {
    fn default() -> Self {
        let shortcut = |n: &str, t: &str, g: &str| Shortcut { name: n.into(), target: t.into(), glyph: Some(g.into()) };
        Settings {
            clock: ClockStyle::Auto,
            theme: NotchTheme::Dark,
            accent: ACCENTS[0].0.into(),
            style: NotchStyle::Attached,
            backdrop: NotchBackdrop::Plain,
            glass_blur: 60,
            glass_tint: 45,
            top_margin: 8,
            closed_height: 34,
            opacity_percent: 100,
            scale_percent: 0,
            surface_color: "#16213A".into(),
            surface_color2: "#3A1C5C".into(),
            surface_fill: SurfaceFill::Plain,
            surface_grain: 0,
            notch_monitor: String::new(),
            notch_offset: 0,
            notch_locked: true,
            notch_minimal: false,
            peek_minutes: 0,
            thin_logo: true,
            idle_eyes: false,
            eye_style: EyeStyle::Glow,
            eyes_follow: true,
            greeting: true,
            keep_open: false,
            left_slot: IdleSlot::Clock,
            center_slot: IdleSlot::Empty,
            right_slot: IdleSlot::Battery,
            ring: StatusRing::None,
            ring_percent: false,
            trigger: NotchTrigger::Hover,
            remember_last_page: true,
            last_page: Page::Home,
            fullscreen: FullscreenMode::Hide,
            fullscreen_browsers: true,
            thin_on_split: false,
            glance_minutes: 0,
            nav_on_hover: false,
            fast_animation: false,
            compact_notch: true,
            pages: all_pages(),
            known_pages: all_pages(),
            show_music_in_bar: true,
            lyrics_in_bar: true,
            lyrics_glow: true,
            music_style: MusicStyle::Cover,
            lyrics_online: true,
            lyrics_offset_ms: 0,
            music_web_url: String::new(),
            home_wide: false,
            shortcuts: vec![shortcut("File", "explorer.exe", "\u{E8B7}"), shortcut("Kalkulator", "calc.exe", "\u{E8EF}"), shortcut("Windows", "ms-settings:", "\u{E770}")],
            show_timer_in_bar: true,
            pomodoro_style: PomodoroStyle::Blocks,
            pomodoro_focus: 25,
            pomodoro_short: 5,
            pomodoro_long: 15,
            pomodoro_long_every: 4,
            pomodoro_auto_next: true,
            pomodoro_sound: true,
            task_alerts: true,
            task_morning_hour: 8,
            place: None,
            weather_place: None,
            fahrenheit: false,
            worship: WorshipMode::Prayer,
            prayer_method: PrayerMethod::Kemenag,
            hanafi_asr: false,
            prayer_corrections: vec![0; 7],
            hijri_correction: 0,
            prayer_style: PrayerStyle::Sky,
            custom_times: vec![],
            prayer_alerts: true,
            prayer_early_minutes: 10,
            prayer_in_bar: true,
            prayer_sound: PrayerSound::Tone,
            prayer_sound_file: String::new(),
            prayer_volume: 70,
            prayer_takbir_seconds: 15,
            prayer_pause_music: true,
            control_modules: ControlModule::ALL.to_vec(),
            known_modules: ControlModule::ALL.to_vec(),
            control_size: ControlSize::Medium,
            control_opacity: 100,
            hud_volume: true,
            hud_brightness: true,
            hud_power: true,
            hud_network: true,
            hud_headset: true,
            headset_pauses_music: true,
            hud_caps_lock: true,
            quiet_mode: false,
            alert_sound: AlertSound::Bell,
            alert_volume: 60,
            alert_style: AlertStyle::Card,
            alert_duration: AlertDuration::Normal,
            fps: None,
            other: Map::new(),
        }
    }
}

pub fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn is_web(s: &str) -> bool {
    s.trim().split_once("://").is_some_and(|(k, rest)| (k.eq_ignore_ascii_case("http") || k.eq_ignore_ascii_case("https")) && rest.contains(|c: char| c.is_alphanumeric()) && !rest.contains(char::is_whitespace))
}

impl Settings {
    /// Menjaga semua nilai tetap wajar, apa pun isi berkasnya.
    pub fn normalize(mut self) -> Settings {
        let fit = |v: &mut i32, a: i32, b: i32| *v = (*v).clamp(a, b);
        let plain = Settings::default();
        fit(&mut self.top_margin, 0, 24);
        fit(&mut self.closed_height, 28, 44);
        fit(&mut self.opacity_percent, 40, 100);
        fit(&mut self.glass_blur, 0, 100);
        fit(&mut self.glass_tint, 20, 100);
        fit(&mut self.surface_grain, 0, 100);
        fit(&mut self.notch_offset, -4000, 4000);
        fit(&mut self.pomodoro_focus, 5, 120);
        fit(&mut self.pomodoro_short, 1, 60);
        fit(&mut self.pomodoro_long, 5, 90);
        fit(&mut self.pomodoro_long_every, 2, 8);
        fit(&mut self.alert_volume, 0, 100);
        fit(&mut self.task_morning_hour, 4, 20);
        fit(&mut self.hijri_correction, -2, 2);
        fit(&mut self.prayer_early_minutes, 0, 60);
        fit(&mut self.prayer_volume, 0, 100);
        fit(&mut self.prayer_takbir_seconds, 5, 60);
        fit(&mut self.control_opacity, 20, 100);
        fit(&mut self.lyrics_offset_ms, -5000, 5000);
        if !SCALES.contains(&self.scale_percent) {
            self.scale_percent = 0;
        }
        if !GLANCES.contains(&self.peek_minutes) {
            self.peek_minutes = 0;
        }
        if !GLANCES.contains(&self.glance_minutes) {
            self.glance_minutes = 0;
        }
        if self.fps.is_some_and(|f| !RATES.contains(&f)) {
            self.fps = None;
        }
        for (v, d) in [(&mut self.surface_color, plain.surface_color), (&mut self.surface_color2, plain.surface_color2)] {
            if !is_hex(v) {
                *v = d;
            }
        }
        if !ACCENTS.iter().any(|a| a.0.eq_ignore_ascii_case(&self.accent)) {
            self.accent = plain.accent;
        }
        self.shortcuts.retain(|s| !s.name.is_empty() && !s.target.is_empty());
        self.shortcuts.truncate(24);
        self.custom_times.retain(|t| !t.name.is_empty());
        self.custom_times.truncate(12);
        self.prayer_corrections.resize(7, 0);
        self.prayer_corrections.iter_mut().for_each(|m| *m = (*m).clamp(-30, 30));
        if !is_web(&self.music_web_url) {
            self.music_web_url.clear();
        }
        merge(&mut self.control_modules, &self.known_modules, ControlModule::ALL);
        self.known_modules = ControlModule::ALL.to_vec();
        merge(&mut self.pages, &self.known_pages, &all_pages());
        self.known_pages = all_pages();
        if self.pages.is_empty() {
            self.pages.push(Page::Home);
        }
        if !self.pages.contains(&self.last_page) {
            self.last_page = self.pages[0];
        }
        self
    }

    /// Setelan bawaan, tanpa membuang yang tidak mudah dibuat ulang.
    pub fn fresh(&self) -> Settings {
        Settings {
            clock: self.clock,
            place: self.place.clone(),
            weather_place: self.weather_place.clone(),
            custom_times: self.custom_times.clone(),
            worship: self.worship,
            other: self.other.clone(),
            ..Settings::default()
        }
        .normalize()
    }

    /// Membaca setelan satu per satu, jadi satu nilai yang tidak dikenal tidak membuang sisanya.
    pub fn read(text: &str) -> Option<Settings> {
        let Value::Object(file) = serde_json::from_str(text).ok()? else { return None };
        let file = if file.contains_key("look") { from_first_release(&file) } else { file };
        let Ok(Value::Object(mut now)) = serde_json::to_value(Settings::default()) else { return None };
        let mut good = Settings::default();
        for (key, value) in file {
            let before = now.insert(key.clone(), value);
            match serde_json::from_value::<Settings>(Value::Object(now.clone())) {
                Ok(s) => good = s,
                Err(_) => {
                    // Daftar seperti halaman bisa memuat nama yang belum ada di sini; yang dikenal tetap dipakai.
                    let kept = now.remove(&key).and_then(|v| match v {
                        Value::Array(all) => Some(Value::Array(all.into_iter().filter(|v| fits(&key, v)).collect())),
                        _ => None,
                    });
                    if let Some(v) = kept.or(before) {
                        now.insert(key, v);
                    }
                    if let Ok(s) = serde_json::from_value(Value::Object(now.clone())) {
                        good = s;
                    }
                }
            }
        }
        Some(good.normalize())
    }
}

/// Apakah satu isi daftar bisa dibaca untuk setelan ini.
fn fits(key: &str, v: &Value) -> bool {
    match key {
        "Pages" | "KnownPages" => serde_json::from_value::<Page>(v.clone()).is_ok(),
        "ControlModules" | "KnownModules" => serde_json::from_value::<ControlModule>(v.clone()).is_ok(),
        "Shortcuts" => serde_json::from_value::<Shortcut>(v.clone()).is_ok(),
        _ => false,
    }
}

/// Isi baru dari pembaruan ditaruh di sebelah yang mendahuluinya di urutan bawaan, bukan di ujung.
fn merge<T: Copy + PartialEq>(now: &mut Vec<T>, known: &[T], all: &[T]) {
    let mut once: Vec<T> = vec![];
    now.retain(|x| {
        let new = !once.contains(x);
        once.push(*x);
        new
    });
    for (i, x) in all.iter().enumerate() {
        if !known.contains(x) && !now.contains(x) {
            let at = all[..i].iter().rev().find_map(|p| now.iter().position(|n| n == p)).map_or(now.len(), |at| at + 1);
            now.insert(at, *x);
        }
    }
}

/// Setelan dari HanzDeck Rust 0.1.0, yang memakai nama sendiri.
fn from_first_release(old: &Map<String, Value>) -> Map<String, Value> {
    let mut new = Map::new();
    for (from, to) in [
        ("look", "Theme"),
        ("scale", "ScalePercent"),
        ("left", "LeftSlot"),
        ("right", "RightSlot"),
        ("last_page", "LastPage"),
        ("lyrics_online", "LyricsOnline"),
        ("lyrics_offset", "LyricsOffsetMs"),
        ("place", "Place"),
        ("prayer_alerts", "PrayerAlerts"),
        ("prayer_early", "PrayerEarlyMinutes"),
        ("hijri_correction", "HijriCorrection"),
        ("focus_minutes", "PomodoroFocus"),
        ("short_minutes", "PomodoroShort"),
        ("long_minutes", "PomodoroLong"),
    ] {
        if let Some(v) = old.get(from) {
            new.insert(to.into(), v.clone());
        }
    }
    let yes = |k: &str| old.get(k).and_then(Value::as_bool);
    if let Some(c) = old.get("accent").and_then(Value::as_u64) {
        new.insert("Accent".into(), json!(format!("#{c:06X}")));
    }
    if yes("by_click") == Some(true) {
        new.insert("Trigger".into(), json!("Click"));
    }
    if yes("hide_fullscreen") == Some(false) {
        new.insert("Fullscreen".into(), json!("Keep"));
    }
    new
}

/// Susunan siap pakai. Data, lokasi, dan pintasan pengguna tidak disentuh.
pub struct Preset {
    pub name: &'static str,
    pub note: &'static str,
    pub icon: (&'static str, &'static str),
    change: fn(&mut Settings),
}

fn first(pages: &mut Vec<Page>, order: &[Page]) {
    pages.retain(|p| !order.contains(p));
    pages.splice(0..0, order.iter().copied());
}

pub const PRESETS: [Preset; 4] = [
    Preset {
        name: "Minimalis",
        note: "Notch hanya menampilkan jam.",
        icon: ("\u{E916}", "#596579"),
        change: |s| (s.notch_minimal, s.thin_logo, s.nav_on_hover, s.show_music_in_bar, s.alert_style) = (true, false, true, false, AlertStyle::Line),
    },
    Preset {
        name: "Produktif",
        note: "Tugas, timer, dan catatan didahulukan. Cincin status menghitung tugas yang selesai.",
        icon: ("\u{E9D5}", "#168870"),
        change: |s| {
            (s.left_slot, s.center_slot, s.right_slot, s.ring, s.home_wide, s.task_alerts) = (IdleSlot::Clock, IdleSlot::Tasks, IdleSlot::Battery, StatusRing::Tasks, true, true);
            first(&mut s.pages, &[Page::Home, Page::Tasks, Page::Timer, Page::Notes]);
        },
    },
    Preset {
        name: "Ibadah",
        note: "Jadwal salat dan pengingatnya didahulukan.",
        icon: ("\u{E823}", "#8355BC"),
        change: |s| {
            (s.left_slot, s.right_slot, s.prayer_alerts, s.prayer_in_bar, s.prayer_pause_music) = (IdleSlot::Clock, IdleSlot::Date, true, true, true);
            if s.prayer_early_minutes == 0 {
                s.prayer_early_minutes = 10;
            }
            first(&mut s.pages, &[Page::Home, Page::Prayer, Page::Weather]);
        },
    },
    Preset {
        name: "PC ringan",
        note: "Animasi singkat 30 FPS, tanpa kaca buram dan hiasan bergerak.",
        icon: ("\u{EC0A}", "#CA662F"),
        change: |s| (s.fps, s.fast_animation, s.backdrop, s.lyrics_glow, s.idle_eyes) = (Some(30), true, NotchBackdrop::Plain, false, false),
    },
];

impl Preset {
    pub fn apply(&self, s: &mut Settings) {
        // Mulai dari keadaan yang sama, supaya hasilnya tidak bergantung pada susunan sebelumnya.
        let d = Settings::default();
        (s.notch_minimal, s.peek_minutes, s.thin_logo, s.idle_eyes, s.nav_on_hover, s.fast_animation, s.fps) = (false, 0, true, false, false, false, None);
        (s.left_slot, s.center_slot, s.right_slot, s.ring, s.ring_percent, s.home_wide) = (d.left_slot, d.center_slot, d.right_slot, StatusRing::None, false, false);
        (s.show_music_in_bar, s.alert_style, s.surface_fill, s.surface_grain, s.lyrics_glow) = (true, AlertStyle::Card, SurfaceFill::Plain, 0, true);
        s.pages = d.pages.into_iter().filter(|p| s.pages.contains(p)).collect();
        (self.change)(s);
        *s = s.clone().normalize();
    }
}

/// Setelan yang boleh ikut saat tata letak dibagikan: tanpa lokasi, jadwal kustom, dan berkas pribadi.
pub fn layout(s: &Settings) -> Option<String> {
    let mut v = serde_json::to_value(s).ok()?;
    let all = v.as_object_mut()?;
    for key in ["Place", "WeatherPlace", "CustomTimes", "Worship", "PrayerSoundFile", "MusicWebUrl", "LastPage", "NotchMonitor", "Calendars", "ChatInstructions", "ChatModels", "BackupFolder", "CaptureFolder", "WallpaperImage", "MutedApps"] {
        all.remove(key);
    }
    serde_json::to_string_pretty(&json!({ "HanzDeck": 1, "Settings": v })).ok()
}
/// Memakai tata letak dari berkas tanpa mengganti data pribadi yang sekarang.
pub fn use_layout(text: &str, now: &Settings) -> Option<Settings> {
    let v: Value = serde_json::from_str(text).ok()?;
    let given = v.get("HanzDeck").and(v.get("Settings"))?.as_object()?;
    let mut all = serde_json::to_value(now).ok()?;
    let to = all.as_object_mut()?;
    for (k, v) in given {
        to.insert(k.clone(), v.clone());
    }
    Settings::read(&all.to_string())
}

/// Folder data aplikasi.
#[derive(Clone)]
pub struct Store(pub PathBuf);

impl Store {
    pub fn settings(&self) -> Settings {
        let path = self.0.join("pengaturan.json");
        match std::fs::read_to_string(&path) {
            Ok(text) => Settings::read(&text).unwrap_or_else(|| {
                let _ = std::fs::rename(&path, path.with_extension("rusak"));
                Settings::default()
            }),
            Err(_) => Settings::default(),
        }
    }
    /// Berkas yang tidak bisa dibaca disisihkan, bukan ditimpa.
    pub fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let path = self.0.join(name);
        let Ok(text) = std::fs::read_to_string(&path) else { return T::default() };
        serde_json::from_str(&text).unwrap_or_else(|_| {
            let _ = std::fs::rename(&path, path.with_extension("rusak"));
            T::default()
        })
    }
    /// Ditulis ke berkas sementara dulu, supaya mati listrik di tengah jalan tidak menghapus data lama.
    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> bool {
        let _ = std::fs::create_dir_all(&self.0);
        let path = self.0.join(name);
        let draft = path.with_extension("baru");
        serde_json::to_string(value).is_ok_and(|text| write(&draft, &text).is_ok() && std::fs::rename(&draft, &path).is_ok())
    }
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simpan_baca_dan_berkas_rusak() {
        let dir = std::env::temp_dir().join(format!("hanzdeck-uji-{}", std::process::id()));
        let store = Store(dir.clone());
        let s = Settings { accent: "#BF5AF2".into(), last_page: Page::Notes, ..Default::default() };
        assert!(store.save("pengaturan.json", &s));
        assert_eq!(store.settings(), s);
        std::fs::write(dir.join("pengaturan.json"), "{rusak").unwrap();
        assert_eq!(store.settings(), Settings::default());
        assert!(dir.join("pengaturan.rusak").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn berkas_versi_csharp_terbaca_dan_sisanya_dipertahankan() {
        let s = Settings::read(
            r##"{"Theme":"Light","Accent":"#0A84FF","ClosedHeight":99,"Trigger":"Click","Fps":120,"Ring":"Aneh",
                "Pages":["Home","Calendar","Notes","Chat"],"KnownPages":["Home","Calendar","Notes","Chat","Control","Music","Timer","Tasks","Prayer","Weather","System"],
                "Place":{"Name":"Jakarta","Latitude":-6.2,"Longitude":106.8,"TimeZone":"Asia/Jakarta","Elevation":8,"Region":"Indonesia"},
                "DockOn":true,"DockSize":52}"##,
        )
        .unwrap();
        assert_eq!((s.theme, s.trigger, s.closed_height, s.fps, s.ring), (NotchTheme::Light, NotchTrigger::Click, 44, Some(120), StatusRing::None));
        assert_eq!(s.pages, [Page::Home, Page::Notes], "halaman yang belum ada dilewati, yang disembunyikan tetap tersembunyi");
        assert_eq!(s.place.as_ref().unwrap().zone, "Asia/Jakarta");
        let again = serde_json::to_value(&s).unwrap();
        assert_eq!((again["DockOn"].clone(), again["DockSize"].clone()), (json!(true), json!(52)));
    }

    #[test]
    fn setelan_rilis_pertama_ikut_terbawa() {
        let s = Settings::read(r#"{"look":"Light","accent":689407,"scale":130,"by_click":true,"left":"Date","right":"Ram","last_page":"Tasks","hide_fullscreen":false,"lyrics_offset":300,"place":{"name":"Solo","lat":-7.5,"lon":110.8,"zone":"Asia/Jakarta","elevation":95.0,"region":"Jawa Tengah"},"focus_minutes":50}"#).unwrap();
        assert_eq!((s.theme, s.accent.as_str(), s.scale_percent), (NotchTheme::Light, "#0A84FF", 130));
        assert_eq!((s.trigger, s.left_slot, s.right_slot, s.last_page), (NotchTrigger::Click, IdleSlot::Date, IdleSlot::Ram, Page::Tasks));
        assert_eq!((s.fullscreen, s.lyrics_offset_ms, s.pomodoro_focus), (FullscreenMode::Keep, 300, 50));
        assert_eq!(s.place.unwrap().name, "Solo");
    }

    #[test]
    fn susunan_siap_pakai_dan_tata_letak() {
        let mut s = Settings { place: Some(Place { name: "Solo".into(), lat: 0.0, lon: 0.0, zone: String::new(), elevation: 0.0, region: String::new() }), ..Default::default() };
        for p in &PRESETS {
            p.apply(&mut s);
        }
        PRESETS[1].apply(&mut s);
        assert_eq!((&s.pages[..4], s.fps, s.notch_minimal), (&[Page::Home, Page::Tasks, Page::Timer, Page::Notes][..], None, false), "tidak bergantung pada susunan sebelumnya");
        let text = layout(&s).unwrap();
        assert!(!text.contains("Solo"));
        let other = Settings { place: s.place.clone(), ..Default::default() };
        assert_eq!(use_layout(&text, &other).unwrap(), s);
        assert!(use_layout("{}", &other).is_none());
    }
}
