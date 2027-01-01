//! Pengaturan. Nama dan nilainya sama dengan HanzDeck versi C#, jadi berkasnya bisa saling dipakai.
use crate::{Page, core::{keycombo, widgets}};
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
    AppLanguage { Windows, Indonesian, Malay, English, Arabic, Russian, Spanish, Portuguese, Turkish, Polish }
    PartTheme { Same, Dark, Light }
    LyricsBack { None, Glass, Solid, Song }
    LyricsInk { White, Accent, Cover }
    LyricsHeader { Hover, Always, Never }
    ShelfStyle { Bento, Classic }
    WaterStyle { Ring, Classic }
    DayOfWeek { Sunday, Monday, Tuesday, Wednesday, Thursday, Friday, Saturday }
    ChatProvider { Claude, OpenAi, Gemini, OpenRouter }
    WidgetKind { Overview, Clock, Date, Weather, Water, Prayer, Music, Tasks, Note, Battery, Gallery, Calendar, Timer, System, WorldClock, Shortcuts, Moon }
    WidgetSize { Small, Wide, Tall, Large }
    WallpaperKind { Gradient, Abstract, Photo, Pattern }
    WallpaperRotation { Off, Hourly, Daily }
    DockKind { App, Group, Separator, Start, Search, Control, Notes, Player, Downloads, Desktop, Trash }
    DockPlace { Left, Center, Right }
    DockLayout { Modern, Taskbar }
    DockMaterial { Glass, Flat }
    /// Jendela maksimal berhenti di atas Dock, berada di belakangnya, atau menutupinya.
    DockSpace { Reserve, Over, Under }
    DockHiding { Never, WhenCovered, Always }
    DockSystem { Off, Wide, Always }
    StartLogo { Lekuk, Windows, Grid, Image }
    StartStyle { Classic, Drawer }
    StartPlace { Auto, Left, Center, Right }
    StartSize { Small, Medium, Large }
    BarItem { Logo, AppName, Search, Assistant, Weather, Cpu, Ram, Network, Tray, Language, Bluetooth, Wifi, Volume, Battery, Notifications, Control, Clock, Temperature, Gpu, Fan }
    StageSide { Left, Right }
    HotkeyAction { PinNotch, AskAi, Capture, CaptureFull, CaptureArea, Search, ControlCenter, Launcher, Shelf, PowerMenu, LockScreen, Prompter, ReadText, Translate, Today, LyricsLock }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CalendarSource {
    pub id: String,
    pub name: String,
    /// Diimpor dari berkas, bukan alamat langganan.
    pub is_file: bool,
    pub color: i32,
    #[serde(default = "yes")]
    pub enabled: bool,
}
fn yes() -> bool {
    true
}

/// Model pilihan pengguna untuk satu penyedia AI.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChatPick {
    pub provider: ChatProvider,
    pub id: String,
    pub name: String,
}

/// Letaknya dihitung dari sudut kiri atas area kerja layarnya, tanpa skala.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Widget {
    pub id: String,
    pub kind: WidgetKind,
    pub size: WidgetSize,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub monitor: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub note: u64,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub cities: Vec<Place>,
    #[serde(default)]
    pub items: Vec<Shortcut>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DockItem {
    pub kind: DockKind,
    pub name: String,
    pub target: String,
    pub icon: String,
    pub arguments: String,
    pub id: String,
    pub program: String,
    pub items: Vec<DockItem>,
}

impl Default for DockItem {
    fn default() -> Self {
        DockItem { kind: DockKind::App, name: String::new(), target: String::new(), icon: String::new(), arguments: String::new(), id: String::new(), program: String::new(), items: vec![] }
    }
}
#[allow(dead_code)]
impl DockItem {
    pub fn of(kind: DockKind) -> DockItem {
        DockItem { kind, ..Default::default() }
    }
    pub fn app(name: &str, target: &str) -> DockItem {
        DockItem { name: name.into(), target: target.into(), ..Default::default() }
    }
    pub fn defaults() -> Vec<DockItem> {
        vec![DockItem::of(DockKind::Start), DockItem::app("File Explorer", r"shell:AppsFolder\Microsoft.Windows.Explorer"), DockItem::of(DockKind::Separator), DockItem::of(DockKind::Downloads), DockItem::of(DockKind::Trash)]
    }
    /// Hanya boleh ada satu, misalnya tombol Mulai.
    pub fn single(kind: DockKind) -> bool {
        !matches!(kind, DockKind::App | DockKind::Group | DockKind::Separator)
    }
    /// Membuang yang kosong, yang dobel, dan pemisah yang tidak memisahkan apa pun.
    pub fn clean(items: Vec<DockItem>) -> Vec<DockItem> {
        let mut out: Vec<DockItem> = vec![];
        for mut i in items {
            let sep = i.kind == DockKind::Separator;
            if out.len() >= 40 || i.kind == DockKind::App && i.target.is_empty() || DockItem::single(i.kind) && out.iter().any(|o| o.kind == i.kind) || sep && out.last().is_none_or(|o| o.kind == DockKind::Separator) {
                continue;
            }
            i.items = if i.kind == DockKind::Group { DockItem::clean(i.items).into_iter().filter(|x| x.kind == DockKind::App).collect() } else { vec![] };
            out.push(i);
        }
        if out.last().is_some_and(|o| o.kind == DockKind::Separator) {
            out.pop();
        }
        out
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Hotkey {
    pub action: HotkeyAction,
    /// Misalnya "Ctrl+Alt+N"; kosong berarti belum diatur.
    #[serde(default)]
    pub keys: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

impl Hotkey {
    pub fn defaults() -> Vec<Hotkey> {
        use HotkeyAction::*;
        let key = |a: HotkeyAction| match a {
            PinNotch => "Ctrl+Alt+N",
            AskAi => "Ctrl+Alt+Space",
            Capture => "Ctrl+Shift+A",
            CaptureFull => "Ctrl+Shift+3",
            CaptureArea => "Ctrl+Shift+4",
            Search => "Alt+Space",
            ReadText => "Ctrl+Shift+2",
            LyricsLock => "Ctrl+Alt+K",
            _ => "",
        };
        HotkeyAction::ALL.iter().map(|a| Hotkey { action: *a, keys: key(*a).into(), enabled: !key(*a).is_empty() }).collect()
    }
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
    pub language: AppLanguage,
    pub eyes_shy: bool,
    pub show_ai_in_bar: bool,
    pub peek_when_attention: bool,
    pub peek_when_done: bool,
    pub floating_lyrics: bool,
    pub floating_lyrics_locked: bool,
    pub lyrics_full: bool,
    pub floating_lyrics_x: Option<f64>,
    pub floating_lyrics_y: Option<f64>,
    pub lyrics_back: LyricsBack,
    pub lyrics_back_opacity: i32,
    pub lyrics_ink: LyricsInk,
    pub lyrics_header: LyricsHeader,
    pub lyrics_lines: i32,
    pub lyrics_size: i32,
    pub lyrics_width: i32,
    pub lyrics_centered: bool,
    pub lyrics_blur: bool,
    /// Dua widget di halaman Hari ini.
    pub today_widgets: Vec<WidgetKind>,
    pub pomodoro_desktop: bool,
    pub clipboard_enabled: bool,
    pub clipboard_limit: i32,
    pub clipboard_images: bool,
    pub clipboard_paste_on_click: bool,
    pub shelf_style: ShelfStyle,
    pub shelf_start_empty: bool,
    pub calendars: Vec<CalendarSource>,
    pub week_start: DayOfWeek,
    pub indonesian_holidays: bool,
    pub international_days: bool,
    pub calendar_week_view: bool,
    /// 0 berarti tanpa pengingat acara.
    pub event_alert_minutes: i32,
    pub water_goal: i32,
    pub water_glass: i32,
    pub water_remind: bool,
    pub water_interval: i32,
    pub water_from: i32,
    pub water_to: i32,
    pub water_repeat: bool,
    pub water_desktop: bool,
    pub water_style: WaterStyle,
    pub place_auto: bool,
    pub prayer_voice: bool,
    pub currency: String,
    pub hud_replace_windows: bool,
    pub hotkeys: Vec<Hotkey>,
    pub capture_copy: bool,
    pub capture_save: bool,
    /// Kosong berarti folder Screenshots bawaan Windows.
    pub capture_folder: String,
    pub capture_shows_notch: bool,
    pub windows_notifications: bool,
    pub backup_on: bool,
    /// Kosong berarti folder cadangan di dalam folder data.
    pub backup_folder: String,
    pub notification_preview: bool,
    pub notification_popups: bool,
    pub muted_apps: Vec<String>,
    pub search_files: bool,
    pub currency_online: bool,
    /// Kode mata uang tujuan; kosong berarti menurut wilayah Windows.
    pub currency_home: String,
    pub chat_provider: ChatProvider,
    pub chat_models: Vec<ChatPick>,
    pub chat_instructions: String,
    /// Kode bahasa tujuan; kosong berarti bahasa tampilan.
    pub translate_to: String,
    pub translate_live: bool,
    pub widgets_on: bool,
    pub widgets: Vec<Widget>,
    pub widget_opacity: i32,
    pub widgets_on_top: bool,
    pub widgets_locked: bool,
    pub widgets_snap: bool,
    pub widget_margin: i32,
    pub wallpaper_on: bool,
    pub wallpaper_kind: WallpaperKind,
    /// -1 berarti paletnya ikut diacak.
    pub wallpaper_palette: i32,
    pub wallpaper_seed: i32,
    pub wallpaper_grain: i32,
    pub wallpaper_rotation: WallpaperRotation,
    pub wallpaper_all_screens: bool,
    pub wallpaper_image: String,
    pub wallpaper_tile: i32,
    pub wallpaper_whole: bool,
    /// 0 berarti mati.
    pub standby_minutes: i32,
    pub standby_weather: bool,
    pub standby_prayer: bool,
    pub standby_music: bool,
    /// Kata per menit.
    pub prompter_speed: i32,
    pub prompter_font: i32,
    pub prompter_countdown: bool,
    pub prompter_title: String,
    pub prompter_hint: String,
    pub dock_on: bool,
    pub dock_hide_taskbar: bool,
    pub dock_items: Vec<DockItem>,
    /// Isi awalnya sudah diambil dari taskbar.
    pub dock_seeded: bool,
    pub dock_all_screens: bool,
    pub dock_layout: DockLayout,
    pub dock_place: DockPlace,
    pub dock_space: DockSpace,
    pub dock_hiding: DockHiding,
    pub dock_running: bool,
    pub dock_labels: bool,
    pub dock_system: DockSystem,
    pub dock_tray: bool,
    pub dock_profiles: bool,
    pub dock_minimize: bool,
    pub dock_theme: PartTheme,
    pub dock_material: DockMaterial,
    pub dock_blur: i32,
    pub dock_opacity: i32,
    pub dock_fade: i32,
    pub dock_border: bool,
    pub dock_corner: i32,
    pub dock_size: i32,
    pub dock_magnify: i32,
    pub dock_spacing: i32,
    pub dock_margin: i32,
    pub dock_icon_folder: String,
    pub start_logo: StartLogo,
    pub start_image: String,
    pub start_style: StartStyle,
    pub start_place: StartPlace,
    pub start_size: StartSize,
    pub start_windows_key: bool,
    pub start_pins: Vec<DockItem>,
    pub start_seeded: bool,
    pub bar_on: bool,
    pub bar_all_screens: bool,
    pub bar_left: Vec<BarItem>,
    pub bar_right: Vec<BarItem>,
    pub bar_height: i32,
    pub bar_material: DockMaterial,
    /// Kosong mengikuti tema notch; "aksen" memakai warna aksen.
    pub bar_color: String,
    pub bar_opacity: i32,
    pub bar_auto_hide: bool,
    pub bar_hide_maximized: bool,
    pub bar_date: bool,
    pub bar_seconds: bool,
    pub bar_battery_percent: bool,
    pub stage_on: bool,
    pub stage_side: StageSide,
    pub stage_count: i32,
    pub stage_auto_hide: bool,
    pub stage_single: bool,
    pub update_check: bool,
    pub fan_invited: bool,
    pub space_preview: bool,
    pub color_voice: bool,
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
            language: AppLanguage::Windows,
            eyes_shy: true,
            show_ai_in_bar: true,
            peek_when_attention: true,
            peek_when_done: true,
            floating_lyrics: false,
            floating_lyrics_locked: false,
            lyrics_full: false,
            floating_lyrics_x: None,
            floating_lyrics_y: None,
            lyrics_back: LyricsBack::None,
            lyrics_back_opacity: 70,
            lyrics_ink: LyricsInk::White,
            lyrics_header: LyricsHeader::Hover,
            lyrics_lines: 5,
            lyrics_size: 28,
            lyrics_width: 720,
            lyrics_centered: true,
            lyrics_blur: true,
            today_widgets: vec![WidgetKind::Weather, WidgetKind::Prayer],
            pomodoro_desktop: false,
            clipboard_enabled: true,
            clipboard_limit: 30,
            clipboard_images: true,
            clipboard_paste_on_click: false,
            shelf_style: ShelfStyle::Bento,
            shelf_start_empty: false,
            calendars: vec![],
            week_start: DayOfWeek::Monday,
            indonesian_holidays: true,
            international_days: true,
            calendar_week_view: false,
            event_alert_minutes: 10,
            water_goal: 2000,
            water_glass: 250,
            water_remind: false,
            water_interval: 60,
            water_from: 8,
            water_to: 21,
            water_repeat: false,
            water_desktop: false,
            water_style: WaterStyle::Ring,
            place_auto: false,
            prayer_voice: false,
            currency: "Rp".into(),
            hud_replace_windows: false,
            hotkeys: Hotkey::defaults(),
            capture_copy: true,
            capture_save: true,
            capture_folder: String::new(),
            capture_shows_notch: false,
            windows_notifications: false,
            backup_on: true,
            backup_folder: String::new(),
            notification_preview: true,
            notification_popups: true,
            muted_apps: vec![],
            search_files: true,
            currency_online: true,
            currency_home: String::new(),
            chat_provider: ChatProvider::Claude,
            chat_models: vec![],
            chat_instructions: String::new(),
            translate_to: String::new(),
            translate_live: false,
            widgets_on: false,
            widgets: vec![],
            widget_opacity: 90,
            widgets_on_top: false,
            widgets_locked: false,
            widgets_snap: true,
            widget_margin: 16,
            wallpaper_on: false,
            wallpaper_kind: WallpaperKind::Gradient,
            wallpaper_palette: 0,
            wallpaper_seed: 1,
            wallpaper_grain: 20,
            wallpaper_rotation: WallpaperRotation::Off,
            wallpaper_all_screens: true,
            wallpaper_image: String::new(),
            wallpaper_tile: 240,
            wallpaper_whole: false,
            standby_minutes: 0,
            standby_weather: true,
            standby_prayer: true,
            standby_music: true,
            prompter_speed: 130,
            prompter_font: 28,
            prompter_countdown: true,
            prompter_title: String::new(),
            prompter_hint: String::new(),
            dock_on: false,
            dock_hide_taskbar: false,
            dock_items: DockItem::defaults(),
            dock_seeded: false,
            dock_all_screens: true,
            dock_layout: DockLayout::Modern,
            dock_place: DockPlace::Center,
            dock_space: DockSpace::Reserve,
            dock_hiding: DockHiding::Never,
            dock_running: true,
            dock_labels: false,
            dock_system: DockSystem::Wide,
            dock_tray: true,
            dock_profiles: true,
            dock_minimize: true,
            dock_theme: PartTheme::Same,
            dock_material: DockMaterial::Glass,
            dock_blur: 60,
            dock_opacity: 55,
            dock_fade: 100,
            dock_border: true,
            dock_corner: 20,
            dock_size: 44,
            dock_magnify: 140,
            dock_spacing: 6,
            dock_margin: 8,
            dock_icon_folder: String::new(),
            start_logo: StartLogo::Lekuk,
            start_image: String::new(),
            start_style: StartStyle::Classic,
            start_place: StartPlace::Auto,
            start_size: StartSize::Medium,
            start_windows_key: false,
            start_pins: vec![],
            start_seeded: false,
            bar_on: false,
            bar_all_screens: true,
            bar_left: vec![BarItem::Logo, BarItem::AppName],
            bar_right: vec![BarItem::Language, BarItem::Bluetooth, BarItem::Wifi, BarItem::Volume, BarItem::Battery, BarItem::Search, BarItem::Control, BarItem::Clock],
            bar_height: 32,
            bar_material: DockMaterial::Glass,
            bar_color: String::new(),
            bar_opacity: 45,
            bar_auto_hide: true,
            bar_hide_maximized: false,
            bar_date: true,
            bar_seconds: false,
            bar_battery_percent: true,
            stage_on: false,
            stage_side: StageSide::Left,
            stage_count: 4,
            stage_auto_hide: false,
            stage_single: false,
            update_check: true,
            fan_invited: false,
            space_preview: true,
            color_voice: false,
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
        for (v, a, b) in [
            (&mut self.lyrics_back_opacity, 20, 100),
            (&mut self.lyrics_size, 18, 44),
            (&mut self.lyrics_width, 420, 1100),
            (&mut self.clipboard_limit, 5, 200),
            (&mut self.event_alert_minutes, 0, 60),
            (&mut self.water_goal, 500, 6000),
            (&mut self.water_glass, 50, 1000),
            (&mut self.water_interval, 15, 240),
            (&mut self.water_from, 0, 22),
            (&mut self.water_to, 1, 24),
            (&mut self.widget_opacity, 0, 100),
            (&mut self.widget_margin, 0, 80),
            (&mut self.wallpaper_palette, -1, 63),
            (&mut self.wallpaper_grain, 0, 100),
            (&mut self.wallpaper_tile, 80, 800),
            (&mut self.prompter_speed, 40, 300),
            (&mut self.prompter_font, 18, 48),
            (&mut self.dock_blur, 0, 100),
            (&mut self.dock_opacity, 0, 100),
            (&mut self.dock_fade, 20, 100),
            (&mut self.dock_corner, 0, 40),
            (&mut self.dock_size, 28, 80),
            (&mut self.dock_magnify, 100, 200),
            (&mut self.dock_spacing, 0, 24),
            (&mut self.dock_margin, 0, 40),
            (&mut self.bar_height, 24, 44),
            (&mut self.bar_opacity, 0, 100),
            (&mut self.stage_count, 2, 6),
        ] {
            *v = (*v).clamp(a, b);
        }
        self.water_to = self.water_to.max(self.water_from + 1);
        if ![1, 3, 5, 7].contains(&self.lyrics_lines) {
            self.lyrics_lines = 5;
        }
        if ![0, 2, 5, 10, 15, 30].contains(&self.standby_minutes) {
            self.standby_minutes = 0;
        }
        self.currency_home = crate::core::search::currency::code(&self.currency_home).unwrap_or_default().into();
        self.muted_apps.retain(|a| !a.trim().is_empty());
        self.muted_apps.truncate(100);
        self.calendars.retain(|c| !c.id.is_empty() && !c.name.is_empty());
        self.calendars.truncate(8);
        let mut two: Vec<WidgetKind> = vec![];
        for k in self.today_widgets.iter().filter(|k| crate::parts::widget_art::FOR_NOTCH.contains(k)) {
            if two.len() < 2 && !two.contains(k) {
                two.push(*k);
            }
        }
        self.today_widgets = if two.len() == 2 { two } else { plain.today_widgets.clone() };
        let money = self.currency.trim().to_owned();
        self.currency = if (1..=5).contains(&money.chars().count()) { money } else { "Rp".into() };
        for (text, most) in [(&mut self.prompter_title, 60), (&mut self.prompter_hint, 160), (&mut self.chat_instructions, 2000)] {
            *text = text.trim().chars().take(most).collect();
        }
        let mut known = vec![];
        self.widgets.retain(|w| !w.id.is_empty() && w.x.is_finite() && w.y.is_finite() && !known.contains(&w.id) && { known.push(w.id.clone()); true });
        self.widgets.truncate(widgets::MOST);
        for w in &mut self.widgets {
            let sizes = crate::parts::widget_art::sizes(w.kind);
            if !sizes.contains(&w.size) {
                w.size = sizes[0];
            }
            if !widgets::COLORS.contains(&w.color.as_str()) {
                w.color.clear();
            }
        }
        self.dock_items = DockItem::clean(std::mem::take(&mut self.dock_items));
        self.start_pins = DockItem::clean(std::mem::take(&mut self.start_pins)).into_iter().filter(|i| i.kind == DockKind::App).collect();
        let saved = std::mem::take(&mut self.hotkeys);
        let clean = |h: &Hotkey| Hotkey { keys: keycombo::Combo::parse(&h.keys).map_or(String::new(), |c| c.text()), ..h.clone() };
        self.hotkeys = Hotkey::defaults().into_iter().map(|d| saved.iter().rfind(|h| h.action == d.action).map_or(d, clean)).collect();
        let left = self.bar_left.clone();
        self.bar_right.retain(|i| !left.contains(i));
        if self.bar_color != "aksen" && !is_hex(&self.bar_color) {
            self.bar_color.clear();
        }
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
            language: self.language,
            place_auto: self.place_auto,
            calendars: self.calendars.clone(),
            chat_provider: self.chat_provider,
            chat_models: self.chat_models.clone(),
            backup_on: self.backup_on,
            backup_folder: self.backup_folder.clone(),
            widgets: self.widgets.clone(),
            wallpaper_on: self.wallpaper_on,
            wallpaper_kind: self.wallpaper_kind,
            wallpaper_image: self.wallpaper_image.clone(),
            dock_items: self.dock_items.clone(),
            dock_seeded: self.dock_seeded,
            start_pins: self.start_pins.clone(),
            start_seeded: self.start_seeded,
            other: self.other.clone(),
            ..Settings::default()
        }
        .normalize()
    }

    /// Membaca setelan satu per satu, jadi satu nilai yang tidak dikenal tidak membuang sisanya.
    pub fn read(text: &str) -> Option<Settings> {
        let Value::Object(file) = serde_json::from_str(text).ok()? else { return None };
        let mut file = if file.contains_key("look") { from_first_release(&file) } else { file };
        // Rilis sebelum ada pilihan bahasa hanya berbahasa Indonesia, jadi bahasanya tidak tiba-tiba berganti.
        file.entry("Language").or_insert("Indonesian".into());
        let Ok(Value::Object(mut now)) = serde_json::to_value(Settings::default()) else { return None };
        let whole: Map<String, Value> = now.iter().chain(&file).map(|(k, v)| (k.clone(), v.clone())).collect();
        if let Ok(s) = serde_json::from_value::<Settings>(Value::Object(whole)) {
            return Some(s.normalize());
        }
        // Ada yang tidak dikenal; dicoba satu per satu supaya yang lain tetap terpakai.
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
        "DockItems" | "StartPins" => serde_json::from_value::<DockItem>(v.clone()).is_ok(),
        "BarLeft" | "BarRight" => serde_json::from_value::<BarItem>(v.clone()).is_ok(),
        "Widgets" => serde_json::from_value::<Widget>(v.clone()).is_ok(),
        "Hotkeys" => serde_json::from_value::<Hotkey>(v.clone()).is_ok(),
        "Calendars" => serde_json::from_value::<CalendarSource>(v.clone()).is_ok(),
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

/// Susunan siap pakai. Data, lokasi, aplikasi tersemat, dan widget pengguna tidak disentuh.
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

pub const PRESETS: [Preset; 5] = [
    Preset {
        name: "Mirip macOS",
        note: "Dock kaca dan bar atas menyala, taskbar Windows disembunyikan.",
        icon: ("\u{E7F4}", "#407BE6"),
        change: |s| {
            (s.theme, s.style, s.dock_on, s.dock_hide_taskbar, s.bar_on) = (NotchTheme::Dark, NotchStyle::Attached, true, true, true);
            (s.dock_layout, s.dock_place, s.dock_size, s.dock_magnify, s.dock_spacing, s.dock_margin, s.dock_corner) = (DockLayout::Modern, DockPlace::Center, 48, 150, 6, 8, 22);
            (s.dock_blur, s.dock_opacity, s.dock_labels, s.dock_running, s.dock_hiding, s.dock_space) = (70, 45, false, true, DockHiding::Never, DockSpace::Reserve);
            (s.bar_color, s.bar_opacity, s.bar_height) = (String::new(), 40, 30);
        },
    },
    Preset {
        name: "Minimalis",
        note: "Notch hanya menampilkan jam. Dock, bar atas, dan Stage Manager dimatikan.",
        icon: ("\u{E916}", "#596579"),
        change: |s| {
            (s.notch_minimal, s.thin_logo, s.nav_on_hover, s.show_music_in_bar, s.alert_style) = (true, false, true, false, AlertStyle::Line);
            (s.dock_on, s.dock_hide_taskbar, s.bar_on, s.stage_on) = (false, false, false, false);
        },
    },
    Preset {
        name: "Produktif",
        note: "Tugas, kalender, timer, dan catatan didahulukan. Cincin status menghitung tugas yang selesai.",
        icon: ("\u{E9D5}", "#168870"),
        change: |s| {
            (s.left_slot, s.center_slot, s.right_slot, s.ring, s.home_wide, s.task_alerts) = (IdleSlot::Clock, IdleSlot::Tasks, IdleSlot::Battery, StatusRing::Tasks, true, true);
            first(&mut s.pages, &[Page::Home, Page::Tasks, Page::Calendar, Page::Timer, Page::Notes, Page::Shelf, Page::Search]);
        },
    },
    Preset {
        name: "Ibadah",
        note: "Jadwal salat, kalender Hijriah, dan pengingatnya didahulukan.",
        icon: ("\u{E823}", "#8355BC"),
        change: |s| {
            (s.left_slot, s.right_slot, s.prayer_alerts, s.prayer_in_bar, s.prayer_pause_music, s.standby_prayer) = (IdleSlot::Clock, IdleSlot::Date, true, true, true, true);
            if s.prayer_early_minutes == 0 {
                s.prayer_early_minutes = 10;
            }
            first(&mut s.pages, &[Page::Home, Page::Prayer, Page::Calendar, Page::Weather, Page::Reminders]);
        },
    },
    Preset {
        name: "PC ringan",
        note: "Animasi singkat 30 FPS, tanpa kaca buram, pembesaran ikon, dan hiasan bergerak.",
        icon: ("\u{EC0A}", "#CA662F"),
        change: |s| {
            (s.fps, s.fast_animation, s.dock_material, s.bar_material, s.dock_magnify) = (Some(30), true, DockMaterial::Flat, DockMaterial::Flat, 100);
            (s.stage_on, s.floating_lyrics, s.lyrics_glow, s.wallpaper_rotation) = (false, false, false, WallpaperRotation::Off);
        },
    },
];

impl Preset {
    pub fn apply(&self, s: &mut Settings) {
        // Mulai dari keadaan yang sama, supaya hasilnya tidak bergantung pada susunan sebelumnya.
        let d = Settings::default();
        (s.notch_minimal, s.peek_minutes, s.thin_logo, s.idle_eyes, s.nav_on_hover, s.fast_animation, s.fps) = (false, 0, true, false, false, false, None);
        (s.left_slot, s.center_slot, s.right_slot, s.ring, s.ring_percent, s.home_wide) = (d.left_slot, d.center_slot, d.right_slot, StatusRing::None, false, false);
        (s.show_music_in_bar, s.alert_style, s.surface_fill, s.surface_grain, s.lyrics_glow) = (true, AlertStyle::Card, SurfaceFill::Plain, 0, true);
        (s.dock_material, s.bar_material) = (DockMaterial::Glass, DockMaterial::Glass);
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
    fn susunan_tidak_menyentuh_data_dan_tidak_bergantung_urutan() {
        let sample = || Settings { accent: "#BF5AF2".into(), dock_items: vec![DockItem::of(DockKind::Start), DockItem::app("A", "a.exe"), DockItem::of(DockKind::Trash)], ..Default::default() };
        for p in &PRESETS {
            let (mut direct, mut after) = (sample(), sample());
            p.apply(&mut direct);
            assert_eq!((direct.accent.as_str(), direct.dock_items.len()), ("#BF5AF2", 3));
            PRESETS.iter().filter(|p| matches!(p.name, "Minimalis" | "PC ringan")).for_each(|o| o.apply(&mut after));
            p.apply(&mut after);
            // Dock dan Stage Manager memang dibiarkan oleh susunan yang tidak menyebutnya.
            let look = |s: &Settings| (s.notch_minimal, s.fps, s.nav_on_hover, s.left_slot, s.center_slot, s.right_slot, s.ring, s.alert_style, s.pages.clone());
            assert_eq!(look(&direct), look(&after), "{}", p.name);
            let once = direct.clone();
            p.apply(&mut direct);
            assert_eq!(once, direct, "{}", p.name);
        }
        let mut s = sample();
        PRESETS[0].apply(&mut s);
        assert!(s.dock_on && s.dock_hide_taskbar && s.bar_on && s.dock_size == 48 && s.dock_space == DockSpace::Reserve);
        PRESETS[1].apply(&mut s);
        assert!(!s.dock_on && !s.dock_hide_taskbar && !s.bar_on && !s.stage_on && s.notch_minimal);
    }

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
                "Pages":["Home","Calendar","Notes","Chat"],"KnownPages":["Home","Today","Control","Search","Chat","Translate","Music","Timer","Tasks","Notes","Calendar","Water","Shelf","Prayer","Weather","Reminders","Notifications","Money","Prompter","Color","Ai","System"],
                "Place":{"Name":"Jakarta","Latitude":-6.2,"Longitude":106.8,"TimeZone":"Asia/Jakarta","Elevation":8,"Region":"Indonesia"},
                "DockOn":true,"DockSize":52,"SetelanMasaDepan":7}"##,
        )
        .unwrap();
        assert_eq!((s.theme, s.trigger, s.closed_height, s.fps, s.ring), (NotchTheme::Light, NotchTrigger::Click, 44, Some(120), StatusRing::None));
        assert_eq!(s.pages, [Page::Home, Page::Calendar, Page::Notes, Page::Chat], "yang disembunyikan tetap tersembunyi");
        assert!(s.dock_on && s.dock_size == 52);
        assert_eq!(s.place.as_ref().unwrap().zone, "Asia/Jakarta");
        let again = serde_json::to_value(&s).unwrap();
        assert_eq!((again["DockOn"].clone(), again["SetelanMasaDepan"].clone()), (json!(true), json!(7)));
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
        PRESETS[2].apply(&mut s);
        assert_eq!((&s.pages[..4], s.fps, s.notch_minimal), (&[Page::Home, Page::Tasks, Page::Calendar, Page::Timer][..], None, false), "tidak bergantung pada susunan sebelumnya");
        let text = layout(&s).unwrap();
        assert!(!text.contains("Solo"));
        let other = Settings { place: s.place.clone(), ..Default::default() };
        assert_eq!(use_layout(&text, &other).unwrap(), s);
        assert!(use_layout("{}", &other).is_none());
    }
}
