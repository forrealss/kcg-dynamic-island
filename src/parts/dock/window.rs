//! Dock di satu layar. Semua gerakannya dihitung di satu tempat dan hanya berjalan selama ada yang bergerak.
//!
//! Ukurannya dalam satuan tanpa skala, dihitung dari sudut kiri atas daerah selebar layar yang menempel di tepi bawah.
//! Jendela sebenarnya hanya seluas yang sedang terlihat.
use super::{Shared, actions, menus};
use crate::{
    app::App,
    core::dock::{self, Row, Slot},
    geom::{Rect, rect},
    gfx::{Gfx, Txt},
    lang::t,
    motion::{Anim, Ease},
    parts::{
        dock_icons::{self, Icon},
        flyout::Beside,
        glass, marks,
        running::{Running, RunningApp},
        status::{Here, Strip},
    },
    settings::{BarItem, DockHiding, DockItem, DockKind, DockLayout, DockMaterial, DockPlace, DockSpace, DockSystem, PartTheme, StartLogo},
    theme::{BLACK, Color, ORANGE, Theme, WHITE, rgb},
    win::{
        appbar::AppBar,
        appwindows,
        drop,
        icons,
        layer::{Layer, Level},
        places,
        window::{self, Monitor, Pane},
    },
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_LBUTTON, VK_SHIFT};

const BOUNCE_HEIGHT: f64 = 16.0;
const BOUNCE_TIME: f64 = 460.0;
const DRAG_START: f64 = 6.0;
const DROP_OUT: f64 = 70.0;
const SPLIT_GAP: f64 = 8.0;
const END_GAP: f64 = 8.0;
const LEAVE_DELAY: f64 = 160.0;
/// Tinggi gelembung nama: sebaris huruf 13, jarak 5 di atas dan 6 di bawahnya, dan bingkainya.
const BUBBLE: f64 = 30.29;
/// Tidak terlihat, tetapi masih menerima mouse.
const ALMOST: Color = Color { a: 1.0 / 255.0, ..BLACK };

pub type Point = (f64, f64);

/// Letak sebuah ikon saat terakhir ditata: ujung kiri, garis alas, skala, titik tengah tempatnya, dan lebar tempatnya.
#[derive(Clone, Copy, Default)]
struct Spot {
    left: f64,
    bottom: f64,
    zoom: f64,
    center: f64,
    wide: f64,
}

/// Satu ikon di Dock beserta titik penanda berjalan dan namanya.
#[derive(Clone)]
pub struct Tile {
    pub id: u64,
    /// Isi yang tersemat; None berarti hanya tampil selama berjalan.
    pub pin: Option<DockItem>,
    /// Urutan isi itu di pengaturan.
    pub at: usize,
    pub running: Option<RunningApp>,
    pub leaving: bool,
    /// 0 sampai 1; ikon baru tumbuh dan ikon yang pergi menyusut.
    presence: f64,
    /// Kapan mulai melompat, dan berapa kali.
    bounce: Option<(Option<f64>, u32)>,
    active: bool,
    flashing: bool,
    spot: Spot,
}

impl Tile {
    pub fn kind(&self) -> DockKind {
        self.pin.as_ref().map_or(DockKind::App, |p| p.kind)
    }
    fn key(pin: Option<&DockItem>, running: Option<&RunningApp>) -> String {
        match pin {
            None => format!("jalan|{}", running.map_or("", |r| &r.app.target)),
            Some(p) => format!("{:?}|{}|{}|{}|{}", p.kind, p.target, p.arguments, p.icon, p.items.iter().map(|i| i.target.as_str()).collect::<Vec<_>>().join(",")),
        }
    }
    pub fn title(&self, a: &App) -> String {
        match &self.pin {
            None => self.running.as_ref().map(|r| r.app.name.clone()).unwrap_or_default(),
            Some(p) if !p.name.is_empty() => t(&p.name),
            Some(p) => match p.kind {
                DockKind::Player => a.track.as_ref().map(|m| m.title.clone()).filter(|m| !m.is_empty()).unwrap_or_else(|| t("Tidak ada lagu")),
                DockKind::Separator => String::new(),
                k => t(dock::name(k)),
            },
        }
    }
    /// Alamat aplikasinya dan ikon pilihan pengguna.
    pub fn target(&self) -> (&str, &str) {
        match (&self.pin, &self.running) {
            (Some(p), _) => (&p.target, &p.icon),
            (_, Some(r)) => (&r.app.target, ""),
            _ => ("", ""),
        }
    }
    pub fn windows(&self) -> &[appwindows::AppWindow] {
        self.running.as_ref().map_or(&[], |r| &r.windows)
    }
    fn area(&self, size: f64) -> Rect {
        let (w, h) = (if self.kind() == DockKind::Separator { separator(size) } else { size } * self.spot.zoom, size * self.spot.zoom);
        rect(self.spot.left as f32, (self.spot.bottom - h) as f32, w as f32, h as f32)
    }
}

/// Foto pembanding memakai ikon sungguhan; tes lainnya tidak membaca apa pun dari komputer penggunanya.
fn real_icons() -> bool {
    #[cfg(test)]
    return icons::REAL.get();
    #[cfg(not(test))]
    true
}

fn separator(size: f64) -> f64 {
    (size * 0.3).round_ties_even()
}

/// Nama ikon yang ditunjuk.
struct Bubble {
    text: String,
    left: f64,
    top: f64,
    wide: f64,
    alpha: Anim,
}

pub struct Window {
    pub layer: Layer,
    space: AppBar,
    _drop: Option<drop::Target>,
    /// Yang ditunjuk selama menyeret berkas adalah Tempat Sampah.
    discards: Arc<AtomicBool>,
    /// Folder Unduhan pengguna, untuk ikonnya.
    downloads: String,
    pub monitor: Monitor,
    /// Tepi bawahnya di layar, dalam piksel.
    edge: i32,
    /// Bagian yang benar-benar digambar: kiri, atas, lebar, tinggi, dalam piksel dari sudut kiri atas daerahnya.
    shown: (i32, i32, i32, i32),
    pub tiles: Vec<Tile>,
    pub strip: Strip,
    /// Tekanan mouse dimulai di ikon sistem, jadi gerakannya milik deretan itu.
    strip_down: bool,
    pub theme: Theme,
    light: bool,
    glass: Option<Arc<crate::gfx::Picture>>,

    place: DockPlace,
    bar: bool,
    size: f64,
    gap: f64,
    pad: f64,
    largest: f64,
    bottom: f64,
    height: f64,
    plate_height: f64,
    names: bool,

    mouse: f64,
    pull: f64,
    strength: f64,
    hidden: f64,
    inside: bool,
    hide: bool,
    full: bool,
    raised: bool,
    /// Bingkai berikutnya dijadwalkan, dan kapan yang terakhir.
    framing: bool,
    last: Option<f64>,
    leave: Option<f64>,
    under: Option<u64>,
    pressed: Option<u64>,
    dragged: Option<u64>,
    target: Option<u64>,
    press_at: Point,
    drag_at: Point,
    gap_at: Option<usize>,
    /// Sejak kapan tombol mouse-nya ternyata sudah tidak ditekan, selama menyeret.
    loose: Option<f64>,
    slots: Vec<Slot>,
    plate: Rect,
    rest: Rect,
    catch: Option<Rect>,
    line: Option<f64>,
    strip_at: f64,
    bubble: Bubble,
}

impl Window {
    pub fn new(a: &App, monitor: Monitor) -> Option<Window> {
        let layer = Layer::new("Dock", Level::Top, false).ok()?;
        let discards = Arc::new(AtomicBool::new(false));
        Some(Window {
            space: AppBar::new(layer.hwnd),
            _drop: if cfg!(test) { None } else { drop::Target::placed(layer.hwnd, a.link(), "dock", discards.clone()) },
            discards,
            downloads: if cfg!(test) && !real_icons() { "unduhan".into() } else { places::downloads() },
            layer,
            edge: monitor.top + monitor.h,
            monitor,
            shown: (0, 0, 0, 0),
            tiles: vec![],
            strip: Strip::new("dock", true),
            strip_down: false,
            theme: a.th,
            light: a.th.light,
            glass: None,
            place: DockPlace::Center,
            bar: false,
            size: 0.0,
            gap: 0.0,
            pad: 0.0,
            largest: 1.0,
            bottom: 0.0,
            height: 0.0,
            plate_height: 0.0,
            names: false,
            mouse: 0.0,
            pull: 0.0,
            strength: 0.0,
            hidden: 0.0,
            inside: false,
            hide: false,
            full: false,
            raised: false,
            framing: false,
            last: None,
            leave: None,
            under: None,
            pressed: None,
            dragged: None,
            target: None,
            press_at: (0.0, 0.0),
            drag_at: (0.0, 0.0),
            gap_at: None,
            loose: None,
            slots: vec![],
            plate: rect(0.0, 0.0, 0.0, 0.0),
            rest: rect(0.0, 0.0, 0.0, 0.0),
            catch: None,
            line: None,
            strip_at: 0.0,
            bubble: Bubble { text: String::new(), left: 0.0, top: 0.0, wide: 0.0, alpha: Anim::still(0.0) },
        })
    }
    pub fn device(&self) -> &str {
        &self.monitor.device
    }
    pub fn tile(&self, id: u64) -> Option<&Tile> {
        self.tiles.iter().find(|t| t.id == id)
    }
    fn dpi(&self) -> f64 {
        self.monitor.dpi as f64
    }
    pub fn wide(&self) -> f64 {
        self.monitor.w as f64 / self.dpi()
    }
    /// Sudut kiri atas daerahnya di layar, dalam piksel.
    fn origin(&self) -> (i32, i32) {
        (self.monitor.left, self.edge - (self.height * self.dpi()).round() as i32)
    }
    /// Selama bersembunyi isinya turun ke luar layar.
    fn slide(&self) -> f64 {
        self.hidden * (self.plate_height + self.bottom + 10.0)
    }

    // ------------------------------------------------------------ ukuran dan isi

    /// Menerapkan pengaturan, isi, dan ukuran terbaru.
    pub fn apply(&mut self, a: &mut App, shared: &mut Shared) {
        let s = &a.set;
        self.light = glass::is_light(a, s.dock_theme);
        self.theme = if s.dock_theme == PartTheme::Same { a.th } else { glass::theme(s, self.light) };
        (self.place, self.bar) = (s.dock_place, s.dock_layout == DockLayout::Taskbar);
        self.largest = if self.bar { 1.0 } else { s.dock_magnify as f64 / 100.0 };
        let (blur, wanted) = (s.dock_blur, s.dock_material == DockMaterial::Glass);
        // Selama yang baru dihitung, misalnya setelah wallpaper berganti, yang lama tetap dipakai.
        self.glass = if wanted { a.glass(&self.monitor, blur).or(self.glass.take()) } else { None };
        self.sync(a, shared);
        self.refresh_status(a, shared, true);
        self.locate(a, false);
        self.wake();
    }

    /// Ikon sistem di ujungnya. Lebarnya berubah bersama isinya, misalnya jam; ikon aplikasi menyesuaikan.
    pub fn refresh_status(&mut self, a: &mut App, shared: &mut Shared, renew: bool) {
        if self.full && !renew {
            return;
        }
        let s = &a.set;
        let on = s.dock_system == DockSystem::Always || s.dock_system == DockSystem::Wide && self.bar;
        const SYSTEM: [BarItem; 8] = [BarItem::Tray, BarItem::Language, BarItem::Bluetooth, BarItem::Wifi, BarItem::Volume, BarItem::Battery, BarItem::Notifications, BarItem::Clock];
        let items = if on { SYSTEM[usize::from(!s.dock_tray)..].to_vec() } else { vec![] };
        self.strip.set(items, (self.plate_height - 8.0).min(40.0) as f32, self.plate_height as f32);
        let (before, changed) = (self.strip.width(), self.strip.arrange(a));
        if before != self.strip.width() {
            self.sync(a, shared);
        }
        if changed {
            self.wake();
        }
    }
    fn side_gap(&self) -> f64 {
        (if self.bar { END_GAP } else { self.bottom.max(6.0) }) + self.pad
    }
    /// Tempat untuk ikon sistem di kanan ikon aplikasi, di luar tepi alasnya; 0 bila tidak tampil.
    fn tail(&self) -> f64 {
        match self.strip.width() as f64 {
            w if w < 1.0 => 0.0,
            w if self.bar => w + SPLIT_GAP,
            w => w + SPLIT_GAP * 2.0 + 1.0 + END_GAP - self.pad,
        }
    }

    /// Menghitung ukuran semua bagian. Bila isinya tidak muat di lebar layar, namanya disempitkan lalu disembunyikan,
    /// baru ikonnya mengecil. Benar bila ada yang berubah.
    fn shape(&mut self, a: &App, icons: usize, separators: usize) -> bool {
        let s = &a.set;
        let sizes = |w: &Window| (w.size, w.gap, w.pad, w.plate_height, w.bottom, w.height);
        let before = sizes(self);
        self.bottom = if self.bar { 0.0 } else { s.dock_margin as f64 };
        let mut label = if s.dock_labels { 74.0 } else { 0.0 }; // cukup untuk nama seperti "File Explorer"
        self.size = s.dock_size as f64;
        loop {
            self.gap = (s.dock_spacing as f64).max(label - self.size);
            self.names = label > 0.0;
            self.pad = (self.size * 0.2).max(if self.names { self.gap / 2.0 + 4.0 } else { 0.0 }).round_ties_even();
            let total = icons as f64 * self.size + separators as f64 * separator(self.size) + self.gap * (icons + separators).saturating_sub(1) as f64;
            if total <= self.wide() - self.side_gap() * 2.0 - self.tail() || self.size <= 20.0 {
                break;
            }
            if label > 52.0 {
                label -= 4.0;
            } else if self.names {
                label = 0.0;
            } else {
                self.size -= 2.0;
            }
        }
        self.plate_height = self.pad + self.size + 10.0 + if self.names { 16.0 } else { 0.0 };
        self.height = self.size * (self.largest - 1.0) + BOUNCE_HEIGHT + 44.0 + self.plate_height + self.bottom;
        before != sizes(self)
    }

    /// Menyamakan ikon dengan isi Dock dan aplikasi yang berjalan.
    pub fn sync(&mut self, a: &mut App, shared: &mut Shared) {
        let wanted = super::entries(a);
        let lines = wanted.iter().filter(|e| e.0.as_ref().is_some_and(|p| p.1.kind == DockKind::Separator)).count();
        if self.shape(a, wanted.len() - lines, lines) {
            self.strip.set_height((self.plate_height - 8.0).min(40.0) as f32, self.plate_height as f32);
            self.locate(a, false);
        }
        // Beberapa isi bisa persis sama, misalnya pemisah; masing-masing tetap memegang ikonnya sendiri.
        let key = |t: Tile| (Tile::key(t.pin.as_ref(), t.running.as_ref()), Some(t));
        let mut old: Vec<(String, Option<Tile>)> = std::mem::take(&mut self.tiles).into_iter().map(key).collect();
        let grow = shared.animate && self.shown.2 > 0;
        let mut next: Vec<Tile> = Vec::with_capacity(wanted.len());
        for (pin, running) in wanted {
            let (at, pin) = pin.map_or((usize::MAX, None), |(at, p)| (at, Some(p)));
            let key = Tile::key(pin.as_ref(), running.as_ref());
            let mut take = |leaving: bool| old.iter_mut().find(|o| o.0 == key && o.1.as_ref().is_some_and(|t| t.leaving == leaving)).and_then(|o| o.1.take());
            next.push(match take(false) {
                Some(tile) => Tile { pin, at, bounce: tile.bounce.filter(|_| running.is_none()), running, ..tile },
                None => {
                    // Yang sedang menyusut diganti yang baru.
                    take(true);
                    shared.next += 1;
                    Tile { id: shared.next, pin, at, running, leaving: false, presence: if grow { 0.0 } else { 1.0 }, bounce: None, active: false, flashing: false, spot: Spot::default() }
                }
            });
        }
        // Yang pergi menyusut dulu di tempatnya.
        for (at, tile) in old.into_iter().enumerate().filter_map(|(i, o)| Some((i, o.1?))) {
            if tile.presence > 0.0 && shared.animate {
                next.insert(at.min(next.len()), Tile { leaving: true, ..tile });
            }
        }
        self.tiles = next;
        for lost in [&mut self.under, &mut self.pressed, &mut self.dragged, &mut self.target] {
            if lost.is_some_and(|id| !self.tiles.iter().any(|t| t.id == id)) {
                *lost = None;
            }
        }
        self.mark(a);
    }
    /// Penanda aplikasi yang aktif dan yang meminta perhatian.
    pub fn mark(&mut self, a: &App) {
        if let Some(r) = a.part::<Running>() {
            let active = r.active();
            for tile in &mut self.tiles {
                tile.active = active != 0 && tile.windows().iter().any(|w| w.hwnd == active);
                tile.flashing = tile.running.as_ref().is_some_and(|x| r.flashing(x));
            }
        }
        self.wake();
    }
    /// Melompat sampai aplikasinya terbuka.
    pub fn bounce(&mut self, shared: &Shared, id: u64, times: u32) {
        if let Some(tile) = self.tiles.iter_mut().find(|t| t.id == id && shared.animate) {
            tile.bounce = Some((None, times));
            self.wake();
        }
    }

    pub fn calm(&mut self, id: u64) {
        if let Some(tile) = self.tiles.iter_mut().find(|t| t.id == id) {
            tile.bounce = None;
            self.wake();
        }
    }

    // ------------------------------------------------------------ letak di layar

    pub fn move_to(&mut self, a: &mut App, shared: &mut Shared, monitor: Monitor) {
        let same = |a: &Monitor, b: &Monitor| (a.left, a.top, a.w, a.h, a.dpi) == (b.left, b.top, b.w, b.h, b.dpi);
        if same(&self.monitor, &monitor) {
            self.monitor = monitor;
            return;
        }
        self.monitor = monitor;
        self.apply(a, shared);
    }
    /// `again` berarti Windows meminta tempatnya dihitung ulang.
    pub fn locate(&mut self, a: &App, again: bool) {
        let (s, k) = (&a.set, self.dpi());
        if cfg!(test) {
            self.edge = self.monitor.top + self.monitor.h;
            return;
        }
        // Tetap dipesan saat ada aplikasi layar penuh, supaya jendela lain tidak berubah ukuran bolak-balik.
        self.edge = if s.dock_space == DockSpace::Reserve && s.dock_hiding == DockHiding::Never {
            let thick = self.plate_height + self.bottom + if self.bottom > 0.0 { self.bottom.min(6.0) } else { 0.0 };
            let place = self.space.reserve(false, &self.monitor, (thick * k).ceil() as i32, again);
            place.1 + place.3
        } else {
            self.space.release();
            let now = window::monitors().into_iter().find(|m| m.device == self.monitor.device);
            // Taskbar yang tampak tetap di bawah Dock.
            now.filter(|_| !(s.dock_hide_taskbar && s.dock_on)).map_or(self.monitor.top + self.monitor.h, |m| m.work.3)
        };
        let top = self.raised || s.dock_space != DockSpace::Under || s.dock_hiding != DockHiding::Never;
        self.layer.level = if top { Level::Top } else { Level::Normal };
        appwindows::set_topmost(self.layer.id(), top);
        self.wake();
    }
    pub fn forget_space(&mut self, a: &App) {
        self.space.forget();
        self.locate(a, false);
    }
    /// Memeriksa apakah ada jendela atau aplikasi layar penuh di tempat Dock.
    pub fn check(&mut self, a: &mut App, shared: &mut Shared) {
        if cfg!(test) {
            return;
        }
        let full = window::fullscreen(&self.monitor).is_some();
        if full != self.full {
            self.full = full;
            self.layer.show(!full);
            if full {
                shared.peek.close_on(a, self.device());
            } else {
                self.locate(a, false);
            }
        }
        self.check_desktop(a);
        let hide = match a.set.dock_hiding {
            DockHiding::Always => true,
            DockHiding::WhenCovered => self.covered(a),
            DockHiding::Never => false,
        };
        if hide != self.hide {
            self.hide = hide;
            self.wake();
        }
    }
    /// Win+D menaikkan desktop ke depan semua jendela biasa. Dock yang boleh tertutup jendela justru dibutuhkan di sana.
    fn check_desktop(&mut self, a: &App) {
        let under = a.set.dock_space == DockSpace::Under && a.set.dock_hiding == DockHiding::Never;
        if !under && !self.raised {
            return;
        }
        let (front, me) = (window::foreground().0 as isize, self.layer.id());
        let raised = under && if self.raised { appwindows::on_desktop(front) } else { appwindows::behind_desktop(me) };
        if raised == self.raised {
            return;
        }
        self.raised = raised;
        self.locate(a, false);
        if under && !raised && front != 0 && !appwindows::topmost(front) {
            appwindows::place_below(me, front);
        }
    }
    fn covered(&self, a: &App) -> bool {
        let ((x, y), k, r) = (self.origin(), self.dpi(), self.rest);
        let (left, top) = (x as f64 + r.x as f64 * k, y as f64 + r.y as f64 * k);
        let (right, bottom) = (left + (r.w as f64 * k).max(1.0), top + (r.h as f64 * k).max(1.0));
        a.part::<Running>().is_some_and(|all| {
            all.apps.iter().flat_map(|x| &x.windows).any(|w| {
                if w.monitor != self.monitor.device || appwindows::minimized(w.hwnd) {
                    return false;
                }
                let b = appwindows::bounds(w.hwnd);
                b.0 as f64 <= right && (b.0 + b.2) as f64 >= left && b.1 as f64 <= bottom && (b.1 + b.3) as f64 >= top
            })
        })
    }

    /// Letak ikon ini di layar dalam piksel, untuk tujuan animasi minimize.
    pub fn place_of(&self, tile: &Tile) -> Option<(i32, i32, i32, i32)> {
        if self.full || self.hidden > 0.5 {
            return None;
        }
        let ((x, y), k, r) = (self.origin(), self.dpi(), tile.area(self.size).moved(0.0, self.slide() as f32));
        Some((x + (r.x as f64 * k) as i32, y + (r.y as f64 * k) as i32, (r.w as f64 * k) as i32, (r.h as f64 * k) as i32))
    }
    /// Tempat ikon ini saat Dock diam.
    fn rest_of(&self, id: u64) -> Rect {
        let (widths, mut left) = self.row(None);
        let index = self.tiles.iter().position(|t| t.id == id);
        left += widths.iter().take(index.unwrap_or(0)).map(|w| w + self.gap).sum::<f64>();
        rect(left as f32, (self.height - self.bottom - self.plate_height - 8.0) as f32, index.map_or(0.0, |i| widths[i]) as f32, (self.plate_height + 8.0) as f32)
    }
    /// Titik tengah ikon ini dari kiri layar, 0 sampai 1.
    pub fn center_of(&self, id: u64) -> f32 {
        self.rest_of(id).cx() / self.wide() as f32
    }
    /// Tempat panel yang dibuka dari ikon ini, atau dari alasnya.
    pub fn beside(&self, id: Option<u64>) -> Beside {
        let ((x, y), k, r) = (self.origin(), self.dpi() as f32, id.map_or(self.plate, |id| self.rest_of(id)));
        Beside { part: "dock", monitor: self.monitor.clone(), area: (x + (r.x * k).round() as i32, y + (r.y * k).round() as i32, (r.w * k).round() as i32, (r.h * k).round() as i32), above: true, corner: false, theme: self.theme }
    }
    /// Letak di layar untuk panel seukuran ini, tepat di atas ikonnya dan tidak keluar dari layar.
    pub fn above(&self, id: u64, wide: f64, tall: f64, gap: f64) -> (i32, i32) {
        let (rest, k, (x, y)) = (self.rest_of(id), self.dpi(), self.origin());
        let plate = self.height - self.bottom - self.plate_height;
        let top = plate.min(plate + self.pad - self.size * (self.largest - 1.0));
        let left = (rest.cx() as f64 - wide / 2.0).min(self.wide() - wide - gap).max(gap);
        (x + (left * k).round() as i32, y + ((top - gap - tall) * k).round() as i32)
    }
    /// Menyembunyikan nama ikon yang ditunjuk, karena panelnya muncul di tempat yang sama.
    pub fn hide_name(&mut self, a: &App) {
        let now = a.now();
        self.bubble.alpha.go(now, 0.0, a.ms(60.0), Ease::Smooth);
        self.wake();
    }

    // ------------------------------------------------------------ gerakan

    pub fn wake(&mut self) {
        if !std::mem::replace(&mut self.framing, true) {
            self.last = None;
        }
    }
    /// Kapan bingkai berikutnya, atau pemeriksaan mouse yang pergi.
    pub fn due(&self, a: &App, now: f64) -> Option<f64> {
        let frame = self.framing.then(|| self.last.map_or(now, |l| l + 1000.0 / a.fps().max(1.0)));
        frame.into_iter().chain(self.leave).reduce(f64::min)
    }
    /// Menghitung dan menggambar satu bingkai bila waktunya sudah tiba.
    pub fn frame(&mut self, a: &mut App, shared: &mut Shared, now: f64) {
        if self.leave.is_some_and(|t| now >= t) {
            self.leave = None;
            if self.dragged.is_none() {
                self.leave_now();
            }
        }
        let every = 1000.0 / a.fps().max(1.0);
        if !self.framing || self.last.is_some_and(|l| now < l + every - 1.0) {
            return;
        }
        let dt = self.last.map_or(every, |l| now - l).min(50.0) / 1000.0;
        self.last = Some(now);
        let near = |value: f64, goal: f64, speed: f64, close: f64| if !shared.animate || (goal - value).abs() < close { goal } else { goal + (value - goal) * (-dt / speed).exp() };

        let mut busy = false;
        let target = if self.inside && self.dragged.is_none() { 1.0 } else { 0.0 };
        self.strength = near(self.strength, target, 0.055, 0.004);
        self.pull = if self.strength < 0.02 { self.mouse } else { near(self.pull, self.mouse, 0.022, 0.05) };
        let open = shared.peek.is_on(self.device()) || a.flyout_on("dock", self.device());
        let hidden = if self.hide && !self.inside && self.dragged.is_none() && !open { 1.0 } else { 0.0 };
        self.hidden = near(self.hidden, hidden, 0.07, 0.004);
        self.tiles.retain_mut(|tile| {
            let goal = if tile.leaving { 0.0 } else { 1.0 };
            tile.presence = near(tile.presence, goal, 0.06, 0.004);
            if tile.leaving && tile.presence <= 0.0 {
                return false;
            }
            busy |= tile.presence != goal;
            if let Some((from, times)) = &mut tile.bounce {
                busy = true;
                let start = *from.get_or_insert(now);
                if now - start > BOUNCE_TIME * *times as f64 {
                    tile.bounce = None;
                }
            }
            true
        });
        busy |= self.strength != target || self.hidden != hidden || self.pull != self.mouse && self.inside || self.dragged.is_some();
        self.arrange(a, shared, now);
        busy |= self.bubble.alpha.moving(now);
        self.paint(a, now, !busy);
        if !busy {
            self.framing = false;
        }
        self.check_grip(a, shared, now);
    }
    /// Kabar tombol mouse yang dilepas bisa hilang, misalnya saat jendela lain merebut mouse-nya; geserannya dibatalkan.
    fn check_grip(&mut self, a: &mut App, shared: &mut Shared, now: f64) {
        if self.dragged.is_none() || cfg!(test) || window::held_now(VK_LBUTTON) {
            self.loose = None;
        } else if now - *self.loose.get_or_insert(now) > 200.0 {
            self.loose = None;
            self.end_drag(a, shared, false);
        }
    }

    /// Lebar tiap isi dan ujung kirinya, tanpa ikon yang digeser tetapi dengan celah untuknya.
    fn row(&self, without: Option<u64>) -> (Vec<f64>, f64) {
        let base = |t: &Tile| if t.kind() == DockKind::Separator { separator(self.size) } else { self.size };
        let mut widths: Vec<f64> = self.tiles.iter().filter(|t| Some(t.id) != without).map(|t| base(t) * t.presence).collect();
        if let (Some(tile), Some(gap)) = (without.and_then(|id| self.tile(id)), self.gap_at) {
            widths.insert(gap.min(widths.len()), base(tile));
        }
        let total = Row { widths: &widths, size: self.size, gap: self.gap }.total();
        let (wide, side, tail) = (self.wide(), self.side_gap(), self.tail());
        let last = wide - side - total - tail;
        // Di Dock selebar layar, ikon sistem menempel di kanan; di Dock melayang keduanya satu deretan.
        let left = match self.place {
            DockPlace::Left => side,
            DockPlace::Right => last,
            DockPlace::Center if self.bar => ((wide - total) / 2.0).min(last),
            DockPlace::Center => (wide - total - tail) / 2.0,
        };
        (widths, left)
    }

    fn arrange(&mut self, a: &App, shared: &mut Shared, now: f64) {
        let (widths, left) = self.row(self.dragged);
        let mut slots = std::mem::take(&mut self.slots);
        let row = Row { widths: &widths, size: self.size, gap: self.gap };
        row.slots(self.pull - left, self.largest, self.strength, self.place, &mut slots);
        let (floor, size, gap) = (self.height - self.bottom, self.size, self.gap);
        let icons = floor - 10.0 - if self.names { 16.0 } else { 0.0 };
        let (dragged, drag_at, target, hole) = (self.dragged, self.drag_at, self.target, self.gap_at);
        let mut slot = 0;
        for tile in &mut self.tiles {
            if Some(tile.id) == dragged {
                let zoom = 1.08 * tile.presence;
                tile.spot = Spot { left: drag_at.0 - size / 2.0, bottom: drag_at.1 + size / 2.0, zoom, center: drag_at.0, wide: 0.0 };
                continue;
            }
            if dragged.is_some() && hole == Some(slot) {
                slot += 1;
            }
            let Some(at) = slots.get(slot) else { continue };
            slot += 1;
            let jump = match tile.bounce {
                Some((Some(from), _)) => {
                    let beats = (now - from) / BOUNCE_TIME;
                    BOUNCE_HEIGHT * (beats * std::f64::consts::PI).sin().abs() * 0.8f64.powf(beats.floor())
                }
                _ => 0.0,
            };
            let zoom = at.scale * tile.presence * if target == Some(tile.id) { 1.12 } else { 1.0 };
            tile.spot = Spot { left: left + at.left, bottom: icons - jump, zoom, center: left + at.middle(), wide: at.width + gap };
        }

        let (start, mut end) = match (slots.first(), slots.last()) {
            (Some(a), Some(b)) => (left + a.left - self.pad, left + b.left + b.width + self.pad),
            _ => (self.wide() / 2.0 - size, self.wide() / 2.0 + size),
        };
        let (strip, joined) = (self.strip.width() as f64, !self.bar && self.tail() > 0.0);
        self.line = joined.then_some(end - self.pad + SPLIT_GAP);
        if let Some(line) = self.line {
            self.strip_at = line + 1.0 + SPLIT_GAP;
            end = self.strip_at + strip + END_GAP;
        } else {
            self.strip_at = self.wide() - END_GAP - strip;
        }
        let top = floor - self.plate_height;
        let area = |x: f64, w: f64| rect(x as f32, top as f32, w.max(0.0) as f32, self.plate_height as f32);
        self.plate = if self.bar { area(0.0, self.wide()) } else { area(start, end - start) };
        // Area benturan tidak mengikuti pembesaran ikon atau gerak alas.
        self.rest = if self.bar || slots.is_empty() { self.plate } else { area(left - self.pad, row.total() + self.pad + if joined { SPLIT_GAP * 2.0 + 1.0 + strip + END_GAP } else { self.pad }) };
        // Area penahan diam di layar, terpisah dari alas yang bergerak.
        let extra = if self.inside { (size * (self.largest - 1.0) - self.pad + 12.0).max(16.0) } else { 0.0 };
        let more = if self.inside { 6.0 } else { 0.0 };
        let x0 = (self.rest.x.min(self.plate.x) - more).max(0.0);
        let x1 = (self.rest.right().max(self.plate.right()) + more).min(self.wide() as f32);
        let tall = (self.bottom + self.plate_height + extra) as f32;
        self.catch = (self.inside || self.hidden == 0.0).then(|| rect(x0, self.height as f32 - tall, (x1 - x0).max(0.0), tall));
        self.slots = slots;
        self.point(a, shared, left, icons, now);
    }

    /// Ikon yang ditunjuk, beserta namanya di atasnya.
    fn point(&mut self, a: &App, shared: &mut Shared, left: f64, icons: f64, now: f64) {
        let on = self.inside && self.dragged.is_none() && self.strength > 0.3 && shared.menu.as_deref() != Some(self.device());
        let index = if on { dock::hit(&self.slots, self.pull - left, self.gap) } else { None };
        let found = index.and_then(|i| self.tiles.get(i).filter(|t| t.kind() != DockKind::Separator).map(|t| (t.clone(), self.slots[i])));
        let id = found.as_ref().map(|f| f.0.id);
        if id != self.under {
            self.under = id;
            shared.peek.hover(self.device(), found.as_ref().map(|f| &f.0), now);
            // Pilihan jendela sudah memuat judulnya.
            match &found {
                Some((tile, _)) if !a.set.dock_labels && !(shared.peek.is_open() && tile.kind() == DockKind::App && tile.running.is_some()) => {
                    self.bubble.text = tile.title(a);
                    self.bubble.wide = a.gfx().measure(&self.bubble.text, Txt::new(13.0, WHITE), 10_000.0).0.min(320.0) as f64 + 24.0;
                    self.bubble.alpha.go(now, 1.0, a.ms(90.0), Ease::Smooth);
                }
                _ => self.bubble.alpha.go(now, 0.0, a.ms(110.0), Ease::Smooth),
            }
        }
        let Some((_, slot)) = found else { return };
        let (wide, whole) = (self.bubble.wide, self.wide());
        self.bubble.left = (left + slot.middle() - wide / 2.0).min(whole - wide - 6.0).max(6.0);
        self.bubble.top = icons - self.size * slot.scale - BUBBLE - 8.0;
    }

    // ------------------------------------------------------------ menggambar

    fn bubble_area(&self) -> Rect {
        rect(self.bubble.left as f32, self.bubble.top as f32, self.bubble.wide as f32, BUBBLE as f32)
    }
    /// Daerah yang perlu digambar sekarang, dalam piksel.
    fn needed(&self, now: f64, settled: bool) -> (i32, i32, i32, i32) {
        let (k, slide) = (self.dpi() as f32, self.slide() as f32);
        let (mut l, mut t, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut add = |x: Rect| {
            if x.w > 0.0 && x.h > 0.0 {
                (l, t, r, b) = (l.min(x.x), t.min(x.y), r.max(x.right()), b.max(x.bottom()));
            }
        };
        add(self.plate.inset(-1.0, -1.0).moved(0.0, slide));
        self.tiles.iter().for_each(|x| add(x.area(self.size).moved(0.0, slide)));
        if self.bubble.alpha.at(now) > 0.0 {
            add(self.bubble_area().moved(0.0, slide));
        }
        if let Some(c) = self.catch {
            add(c);
        }
        add(rect(self.rest.x, self.height as f32 - 4.0, self.rest.w, 4.0));
        // Selama bergerak ukurannya hanya membesar, dan berjenjang, supaya bitmapnya tidak dibuat ulang tiap bingkai.
        let whole = (self.monitor.w, (self.height * self.dpi()).round() as i32);
        let step = if settled { 1.0 } else { 64.0 };
        let (low, high) = (|v: f32, most: i32| ((v * k / step).floor() * step).clamp(0.0, most as f32) as i32, |v: f32, most: i32| ((v * k / step).ceil() * step).clamp(0.0, most as f32) as i32);
        let (x0, y0, x1, y1) = (low(l, whole.0), low(t, whole.1), high(r, whole.0), high(b, whole.1));
        let (x, y, w, h) = self.shown;
        if settled || w == 0 || x + w > whole.0 || y + h > whole.1 {
            return (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1));
        }
        let (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + w), y1.max(y + h));
        (x0, y0, x1 - x0, y1 - y0)
    }
    fn paint(&mut self, a: &App, now: f64, settled: bool) {
        if self.full {
            return;
        }
        // Selama mouse di dalamnya, ukurannya dibiarkan: sebentar lagi pasti bergerak lagi.
        let area = self.needed(now, settled && !self.inside);
        let Some(s) = self.layer.take(area.2, area.3) else { return };
        let g = a.gfx();
        if g.begin(&s).is_ok() {
            self.draw(a, g, now, (-area.0 as f32, -area.1 as f32));
            let _ = g.end();
        }
        let (x, y) = self.origin();
        self.layer.present(s, x + area.0, y + area.1, 1.0);
        self.shown = area;
    }
    /// Menggambar semuanya; `offset` geseran gambarnya dalam piksel.
    fn draw(&self, a: &App, g: &Gfx, now: f64, offset: (f32, f32)) {
        let (k, s, th, slide) = (self.dpi() as f32, &a.set, &self.theme, self.slide() as f32);
        g.place(k, offset.0, offset.1);
        if let Some(c) = self.catch {
            g.fill(c, 8.0, ALMOST);
        }
        g.place(k, offset.0, offset.1 + slide * k);
        let tall = self.monitor.h as f32 / k;
        let screen = rect(0.0, self.height as f32 - tall, self.wide() as f32, tall);
        let corner = if self.bar { 0.0 } else { s.dock_corner as f32 };
        let plate = |g: &Gfx| g.plate(self.plate, corner, self.glass.as_deref().map(|p| (p, screen)), glass::base(self.light).fade(s.dock_opacity as f32 / 100.0), self.light, s.dock_border);
        match s.dock_fade as f32 / 100.0 {
            fade if fade < 1.0 => g.mask(self.plate.inset(-1.0, -1.0), &[(0.0, fade), (1.0, fade)], plate),
            _ => plate(g),
        }
        if let Some(line) = self.line {
            let tall = (self.plate_height * 0.5).round_ties_even() as f32;
            g.fill(rect(line as f32, self.plate.cy() - tall / 2.0, 1.0, tall), 0.0, th.track);
        }
        let floor = (self.height - self.bottom) as f32;
        let (dragged, still): (Vec<&Tile>, Vec<&Tile>) = self.tiles.iter().partition(|t| Some(t.id) == self.dragged);
        for tile in still.iter().chain(&dragged) {
            g.alpha.set((tile.presence * 1.4 - 0.2).clamp(0.0, 1.0) as f32);
            // Digambar sebesar aslinya lalu diskalakan, jadi ukuran hurufnya tidak berganti di tiap bingkai.
            let (at, zoom) = (tile.area(self.size), tile.spot.zoom as f32);
            if zoom > 0.0 {
                g.place(k * zoom, offset.0 + at.x * k, offset.1 + (slide + at.y) * k);
                self.face(a, g, tile, rect(0.0, 0.0, at.w / zoom, at.h / zoom));
                g.place(k, offset.0, offset.1 + slide * k);
            }
            if Some(tile.id) == self.dragged {
                continue;
            }
            let center = tile.spot.center as f32;
            if tile.running.is_some() {
                g.alpha.set(tile.presence as f32);
                let w = if tile.active { 16.0 } else if tile.windows().len() > 1 { 9.0 } else { 4.0 };
                g.fill(rect(center - w / 2.0, floor - 7.0, w, 4.0), 2.0, if tile.active { th.accent } else if tile.flashing { ORANGE } else { th.dim });
            }
            g.alpha.set(1.0);
            if self.names && tile.kind() != DockKind::Separator {
                let wide = tile.spot.wide as f32;
                g.text(&tile.title(a), rect(center - wide / 2.0, floor - 25.0, wide, 15.0), Txt::new(11.0, th.fg).center());
            }
        }
        g.alpha.set(1.0);
        let share = self.bubble.alpha.at(now);
        if share > 0.0 {
            g.alpha.set(share);
            let r = self.bubble_area();
            g.framed(r, 8.0, th.panel, th.track);
            g.text(&self.bubble.text, rect(r.x + 12.0, r.y + 6.0, r.w - 22.0, 18.0), Txt::new(13.0, th.fg).top());
            g.alpha.set(1.0);
        }
        self.strip.paint(a, g, th, self.strip_at as f32, self.strip_top());
        g.place(k, offset.0, offset.1);
        if s.dock_hiding != DockHiding::Never && !self.inside && self.hidden > 0.0 {
            g.fill(rect(self.rest.x, self.height as f32 - 4.0, self.rest.w, 4.0), 0.0, ALMOST);
        }
    }
    /// Gambar satu isi di kotak `r`.
    fn face(&self, a: &App, g: &Gfx, tile: &Tile, r: Rect) {
        let size = r.h;
        let pixels = (self.size * self.largest * self.dpi()).ceil() as u32;
        let glyph = |icon: &str, c: u32| marks::glyph_tile(g, r, icon, rgb(c));
        // Aplikasi yang belum tercatat di Menu Mulai memakai ikon programnya sendiri.
        let icon = |target: &str, custom: &str| match dock_icons::look(a, target, &tile.title(a), custom, pixels) {
            Icon::Ready(p) => g.picture(&p, icons::inside(&p, r), 0.0),
            Icon::Waiting => {}
            Icon::None => match tile.running.as_ref().map(|x| x.app.path.as_str()).filter(|p| !p.is_empty() && *p != target).map(|p| dock_icons::look(a, p, "", "", pixels)) {
                Some(Icon::Ready(p)) => g.picture(&p, icons::inside(&p, r), 0.0),
                Some(Icon::Waiting) => {}
                _ => glyph("\u{ECAA}", 0x4A4A52),
            },
        };
        match tile.kind() {
            DockKind::Separator => g.fill(r.center(1.0, (size * 0.62).round_ties_even()), 0.0, self.theme.track),
            DockKind::Start => {
                let image = if a.set.start_logo == StartLogo::Image { dock_icons::file(a, &a.set.start_image, (self.size * 2.0).ceil() as u32) } else { None };
                marks::start_tile(g, &a.set, image.as_deref(), r);
            }
            DockKind::Search => glyph("\u{E721}", 0x3A3A42),
            DockKind::Control => glyph("\u{E713}", 0x5B6370),
            DockKind::Notes => glyph("\u{E70B}", 0xE09B12),
            DockKind::Desktop => glyph("\u{E8FC}", 0x2F6FC4),
            DockKind::Player => {
                match &a.cover {
                    Some((p, _)) => g.picture(p, r.inset(size * 0.04, size * 0.04), size * 0.23),
                    None => marks::squircle(g, r, rgb(0x3A3A42)),
                }
                let side = (size * 0.5).round_ties_even();
                g.dot(r.cx(), r.cy(), side / 2.0, BLACK.fade(0xA0 as f32 / 255.0));
                let icon = match &a.track {
                    Some(m) if m.playing => "\u{E769}",
                    Some(_) => "\u{E768}",
                    None => "\u{E8D6}",
                };
                g.text(icon, r, Txt::icon(side * 0.5, WHITE));
            }
            DockKind::Group => {
                let back = r.inset(size * 0.04, size * 0.04);
                g.fill(back, size * 0.23, self.theme.track);
                let (inner, small) = (back.inset(size * 0.1, size * 0.1), (size * 0.7 * self.dpi() as f32).ceil() as u32);
                for (i, item) in tile.pin.iter().flat_map(|p| &p.items).take(4).enumerate() {
                    let (w, h) = (inner.w / 2.0, inner.h / 2.0);
                    let cell = rect(inner.x + (i % 2) as f32 * w, inner.y + (i / 2) as f32 * h, w, h).inset(size * 0.02, size * 0.02);
                    if let Some(p) = dock_icons::dock_icon(a, &item.target, &item.name, &item.icon, small) {
                        g.picture(&p, icons::inside(&p, cell), 0.0);
                    }
                }
            }
            DockKind::Downloads => icon(&self.downloads, ""),
            DockKind::Trash => icon(places::RECYCLE_BIN, ""),
            DockKind::App => {
                let (target, custom) = tile.target();
                icon(target, custom);
            }
        }
    }

    // ------------------------------------------------------------ mouse

    /// Titik di jendelanya menjadi titik di daerah Dock.
    fn at(&self, x: i32, y: i32) -> Point {
        ((self.shown.0 + x) as f64 / self.dpi(), (self.shown.1 + y) as f64 / self.dpi())
    }
    /// Titik di layar menjadi titik di daerah Dock.
    pub fn from_screen(&self, (x, y): (i32, i32)) -> Point {
        let o = self.origin();
        ((x - o.0) as f64 / self.dpi(), (y - o.1) as f64 / self.dpi())
    }
    /// Titik ini di atas bagian Dock yang menerima mouse.
    pub fn holds(&self, (x, y): Point) -> bool {
        let p = (x as f32, y as f32);
        !self.full && (self.catch.is_some_and(|c| c.has(p)) || self.hidden > 0.0 && rect(self.rest.x, self.height as f32 - 4.0, self.rest.w, 4.0).has(p))
    }
    /// Ikon sistemnya menempel di tepi bawah jendela, yang tingginya dibulatkan ke piksel.
    fn strip_top(&self) -> f32 {
        ((self.height * self.dpi()).round() / self.dpi() - self.bottom - self.plate_height) as f32
    }
    fn on_strip(&self, (x, y): Point) -> bool {
        let y = y - self.slide() - self.strip_top() as f64;
        !self.strip.is_empty() && x >= self.strip_at && x < self.strip_at + self.strip.width() as f64 && y >= 0.0 && y < self.plate_height
    }
    /// Ikon di titik ini. Celah antar ikon dan tepi layar di bawahnya milik ikon yang sedang disorot.
    pub fn tile_at(&self, at: Point) -> Option<u64> {
        let p = (at.0 as f32, (at.1 - self.slide()) as f32);
        self.tiles.iter().rev().find(|t| !t.leaving && t.area(self.size).has(p)).map(|t| t.id).or(if self.on_strip(at) { None } else { self.under })
    }
    fn here(&self) -> Here {
        let ((x, y), k) = (self.origin(), self.dpi());
        Here { monitor: self.monitor.clone(), left: x + (self.strip_at * k).round() as i32, top: y + ((self.strip_top() as f64 + self.slide()) * k).round() as i32, theme: self.theme, bar: 0.0 }
    }
    fn strip_input(&mut self, a: &mut App, pane: Pane, at: Point, now: f64) {
        let here = self.here();
        let at = ((at.0 - self.strip_at) as f32, (at.1 - self.slide()) as f32 - self.strip_top());
        if self.strip.input(a, &here, pane, at, now) {
            self.wake();
        }
    }

    pub fn input(&mut self, a: &mut App, shared: &mut Shared, pane: Pane, now: f64) {
        match pane {
            Pane::Move(x, y) => {
                self.layer.track();
                self.leave = None;
                let at = self.at(x, y);
                self.pointer_move(at, cfg!(test) || window::held_now(VK_LBUTTON));
                self.strip_input(a, if self.strip_down || self.on_strip(at) { pane } else { Pane::Leave }, at, now);
            }
            Pane::Leave => {
                self.strip_input(a, pane, (-1.0, -1.0), now);
                if self.dragged.is_none() {
                    self.leave = Some(now + LEAVE_DELAY);
                }
            }
            Pane::Down(x, y) | Pane::Double(x, y) => {
                let at = self.at(x, y);
                self.strip_down = self.on_strip(at);
                if self.strip_down {
                    self.pressed = None;
                    return self.strip_input(a, pane, at, now);
                }
                self.pointer_down(a, shared, self.tile_at(at), at);
            }
            Pane::Up(x, y) => {
                let at = self.at(x, y);
                if std::mem::take(&mut self.strip_down) {
                    self.pressed = None;
                    return self.strip_input(a, pane, at, now);
                }
                let keys = window::held_now(VK_CONTROL) || window::held_now(VK_SHIFT);
                self.pointer_up(a, shared, self.tile_at(at), keys);
            }
            Pane::Middle(x, y) => {
                if let Some(id) = self.tile_at(self.at(x, y)) {
                    actions::launch(a, shared, self, id);
                }
            }
            Pane::Right(x, y) => {
                let at = self.at(x, y);
                if self.on_strip(at) {
                    return self.strip_input(a, pane, at, now);
                }
                let id = self.tile_at(at);
                self.leave_now();
                menus::open(a, shared, self, id);
            }
            Pane::Wheel(_) => {
                let at = self.from_screen(window::cursor());
                if self.on_strip(at) {
                    self.strip_input(a, pane, at, now);
                }
            }
            Pane::Moved => self.locate(a, true),
            _ => {}
        }
    }

    pub fn pointer_move(&mut self, at: Point, down: bool) {
        self.mouse = at.0;
        if let (Some(id), None, true) = (self.pressed, self.dragged, down)
            && (at.0 - self.press_at.0).hypot(at.1 - self.press_at.1) > DRAG_START
            && self.tile(id).is_some_and(|t| t.kind() != DockKind::Separator)
        {
            // Celahnya mulai dari tempat asalnya, jadi isi lain belum bergerak.
            (self.dragged, self.gap_at) = (Some(id), self.tiles.iter().position(|t| t.id == id));
        }
        if let Some(id) = self.dragged {
            self.drag_at = at;
            let others: Vec<(u64, DockKind)> = self.tiles.iter().filter(|t| t.id != id).map(|t| (t.id, t.kind())).collect();
            let mut into = None;
            if at.1 <= self.height - self.bottom - self.plate_height - DROP_OUT {
                self.gap_at = None;
            } else {
                let (size, gap) = (self.size, self.gap);
                if self.gap_at.is_none() {
                    let (widths, left) = self.row(Some(id));
                    self.gap_at = Some(Row { widths: &widths, size, gap }.drop_index(at.0 - left));
                }
                let hole = self.gap_at.unwrap_or(0).min(others.len()); // ikon lain bisa hilang selagi yang ini digeser
                self.gap_at = Some(hole);
                let (widths, left) = self.row(Some(id));
                let app = self.tile(id).is_some_and(|t| t.kind() == DockKind::App);
                let (hole, found) = Row { widths: &widths, size, gap }.drag(hole, at.0 - left, |i| app && others.get(i).is_some_and(|o| o.1 == DockKind::Group));
                (self.gap_at, into) = (Some(hole), found);
            }
            self.target = into.and_then(|i| others.get(i)).map(|o| o.0);
        }
        self.inside = true;
        self.wake();
    }
    pub fn leave_now(&mut self) {
        self.inside = false;
        self.wake();
    }
    pub fn pointer_down(&mut self, a: &mut App, shared: &mut Shared, id: Option<u64>, at: Point) {
        (self.pressed, self.press_at) = (id, at);
        shared.peek.close(a);
    }
    /// `keys` berarti Ctrl atau Shift sedang ditahan.
    pub fn pointer_up(&mut self, a: &mut App, shared: &mut Shared, id: Option<u64>, keys: bool) {
        let pressed = self.pressed.take();
        if self.dragged.is_some() {
            self.end_drag(a, shared, true);
        } else if let Some(p) = pressed.filter(|p| Some(*p) == id) {
            actions::click(a, shared, self, p, keys);
        }
    }
    fn end_drag(&mut self, a: &mut App, shared: &mut Shared, keep: bool) {
        let (Some(id), place, into) = (self.dragged.take(), self.gap_at.take(), self.target.take()) else { return };
        self.pressed = None;
        if keep {
            actions::drop(a, self, id, place, into);
        }
        self.sync(a, shared);
        self.inside = if cfg!(test) { self.holds(self.drag_at) } else { self.holds(self.from_screen(window::cursor())) };
        self.wake();
    }

    /// Berkas atau aplikasi yang diseret dari tempat lain sedang di atas Dock.
    pub fn carried_over(&mut self, at: Point) {
        (self.mouse, self.inside, self.leave) = (at.0, true, None);
        let trash = self.tile_at(at).and_then(|id| self.tile(id)).is_some_and(|t| t.kind() == DockKind::Trash);
        self.discards.store(trash, Ordering::Relaxed);
        self.wake();
    }
}

#[cfg(test)]
impl Window {
    /// Gambarnya setelah diam, dengan mouse di `mouse` (satuan tanpa skala) bila ada. `paper`: wallpaper karangannya ikut digambar.
    pub fn photo(&mut self, a: &mut App, shared: &mut Shared, mouse: Option<f64>, paper: bool) -> Option<crate::gfx::Surface> {
        if let Some(x) = mouse {
            self.pointer_move((x, self.height - 30.0), false);
        }
        self.settle(a, shared);
        let s = crate::gfx::Surface::new(self.monitor.w, (self.height * self.dpi()).round() as i32).ok()?;
        let g = a.gfx();
        g.begin(&s).ok()?;
        // Wallpaper karangannya ikut digambar, supaya tepi dan transparansinya terlihat.
        let k = self.dpi() as f32;
        if let Some(p) = a.part::<glass::Glass>().and_then(|g| g.sampled()).filter(|_| paper) {
            g.place(k, 0.0, 0.0);
            let tall = self.monitor.h as f32 / k;
            g.picture(&p, rect(0.0, self.height as f32 - tall, self.wide() as f32, tall), 0.0);
        }
        self.draw(a, g, 1e12, (0.0, 0.0));
        g.end().ok()?;
        Some(s)
    }
    /// Menjalankan bingkai demi bingkai sampai tidak ada yang bergerak.
    pub fn settle(&mut self, a: &mut App, shared: &mut Shared) {
        let mut now = self.last.unwrap_or(0.0).max(a.now()) + 1000.0;
        for _ in 0..600 {
            self.frame(a, shared, now);
            now += 17.0;
            if !self.framing {
                break;
            }
        }
    }
    pub fn middle(&self, id: u64) -> Point {
        (self.rest_of(id).cx() as f64, self.height - 34.0)
    }
    pub fn find(&self, which: impl Fn(&Tile) -> bool) -> u64 {
        self.tiles.iter().find(|t| which(t)).expect("ikonnya ada").id
    }
    pub fn plate_top(&self) -> f64 {
        self.plate.y as f64
    }
    /// Kebalikan dari `at`.
    pub fn client(&self, (x, y): Point) -> (i32, i32) {
        ((x * self.dpi()).round() as i32 - self.shown.0, (y * self.dpi()).round() as i32 - self.shown.1)
    }
    pub fn hide_for_test(&mut self, on: bool) {
        self.hide = on;
        self.wake();
    }
    /// Titik tengah ikon sistem ini di jendelanya, dalam piksel.
    pub fn strip_point(&self, item: BarItem) -> Option<(i32, i32)> {
        let (x, y) = self.strip.middle_of(item)?;
        let k = self.dpi();
        Some((((self.strip_at + x as f64) * k) as i32 - self.shown.0, ((self.strip_top() + y) as f64 * k) as i32 - self.shown.1))
    }
    /// Menekan ikon sistem ini dengan tombol kiri atau kanan.
    pub fn press_strip(&mut self, a: &mut App, item: BarItem, right: bool) {
        let (x, y) = self.strip.middle_of(item).expect("ikonnya tampil");
        let at = (self.strip_at + x as f64, (self.strip_top() + y) as f64);
        for pane in if right { vec![Pane::Right(0, 0)] } else { vec![Pane::Down(0, 0), Pane::Up(0, 0)] } {
            self.strip_input(a, pane, at, 0.0);
        }
    }
    pub fn hits(&self, at: Point) -> bool {
        self.holds(at)
    }
}
