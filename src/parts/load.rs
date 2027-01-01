//! Panel di bawah angka CPU, RAM, GPU, suhu, dan kipas di bar atas dan Dock. Susunannya sama: angka, satu menit terakhir,
//! lalu aplikasi penyebabnya. Isinya berbeda, sesuai yang ingin diketahui saat angka itu diklik.
use super::{
    Part, flyout::Asked, glass,
    running::Running,
    sensor::{MOST_FANS, MOST_GPUS, Sensors},
};
use crate::{
    Act, Page,
    app::{App, Hud},
    core::{
        docking,
        hardware::{AppRank, AppUse, HardwareState, Heat, LoadHistory, SECONDS, degrees, grouped, joined, number},
    },
    geom::{Rect, rect},
    gfx::{Gfx, Picture, Surface, Txt},
    lang::{f, t},
    motion::{Anim, Ease},
    news::{Link, News},
    settings::{BarItem, DockMaterial, PartTheme},
    theme::{ORANGE, RED, Theme, hex},
    ui::{Hit, Ui},
    win::{
        appwindows::{self, AppWindows, Place},
        icons,
        layer::{Layer, Level},
        sensors::{self, ProcessLoad},
        system::Stats,
        window::{self, Monitor, Pane},
    },
};
use std::{
    any::Any,
    collections::HashMap,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::Duration,
};
use windows::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, GetDoubleClickTime, VK_ESCAPE, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON},
        WindowsAndMessaging::WindowFromPoint,
    },
};

const WIDTH: f32 = 316.0;
/// Ruang kosong di sekeliling kartunya, dan jarak isi dari tepi kartunya.
const EDGE: f32 = 6.0;
const PAD: f32 = 9.0;
const ROW: f32 = 34.0;
const PLOT: f32 = 62.0;
/// Jarak garis grafik dari tepinya.
const SIDE: f32 = 5.0;
const CORES: f32 = 30.0;
/// Lama "Tutup?" menunggu klik kedua, dalam milidetik.
const ASK: f64 = 3000.0;

fn rank(item: BarItem) -> AppRank {
    match item {
        BarItem::Cpu => AppRank::Cpu,
        BarItem::Ram => AppRank::Memory,
        BarItem::Gpu => AppRank::Gpu,
        _ => AppRank::Heat,
    }
}
fn title(item: BarItem) -> String {
    match item {
        BarItem::Cpu => "CPU".into(),
        BarItem::Ram => "RAM".into(),
        BarItem::Gpu => "GPU".into(),
        BarItem::Temperature => t("Suhu"),
        _ => t("Kipas"),
    }
}
/// Tinggi satu baris teks.
fn line(size: f32) -> f32 {
    size * 1.33
}
fn act(what: &'static str, n: usize) -> Act {
    Act::Part("beban", what, n as i64)
}
fn percent(v: Option<i32>) -> Option<String> {
    v.map(|v| format!("{v}%"))
}

/// Satu angka utama. Yang bertanda punya warna yang sama dengan garisnya di grafik.
struct Tile {
    label: String,
    marked: bool,
    value: Option<String>,
    note: String,
    heat: Heat,
}
impl Tile {
    fn new(label: String, value: Option<String>, note: String) -> Tile {
        Tile { label, marked: false, value, note, heat: Heat::Normal }
    }
    fn heat(label: String, value: Option<i32>) -> Tile {
        let heat = value.map(HardwareState::heat_of).unwrap_or_default();
        let note = match heat {
            _ if value.is_none() => String::new(),
            Heat::Hot => t("Panas"),
            Heat::Warm => t("Hangat"),
            Heat::Normal => t("Normal"),
        };
        Tile { heat, ..Tile::new(label, degrees(value), note) }
    }
}

/// Grafik satu menit terakhir dengan satu skala. Deret pertama memakai warna aksen, sisanya warna teks redup.
struct Graph<'a> {
    name: String,
    low: f32,
    high: f32,
    text: fn(f32) -> String,
    series: Vec<&'a LoadHistory>,
}

enum Block<'a> {
    Title,
    Tiles(Vec<Tile>),
    Graph(Graph<'a>),
    Heading(&'static str),
    Cores,
    Peak(String),
    Apps,
    Line,
    All,
}

fn columns(tiles: usize) -> usize {
    tiles.clamp(1, if tiles == 4 { 2 } else { 3 })
}
fn peak_text(th: &Theme) -> Txt {
    Txt::new(12.5, th.dim).wrap().top()
}

impl Block<'_> {
    fn tall(&self, g: &Gfx, th: &Theme, rows: usize) -> f32 {
        match self {
            Block::Title => line(15.0) + 12.0,
            Block::Tiles(all) => {
                let note = if all.iter().any(|x| !x.note.is_empty()) { line(12.0) } else { 0.0 };
                (line(12.5) + line(23.0) + note) * all.len().div_ceil(columns(all.len())) as f32 + 6.0
            }
            Block::Graph(_) => PLOT + line(11.5) + 12.0,
            Block::Heading(_) => line(12.5) + 9.0,
            Block::Cores => CORES + 6.0,
            Block::Peak(text) => g.measure(text, peak_text(th), WIDTH - 2.0 * PAD - 16.0).1 + 6.0,
            Block::Apps => ROW * rows as f32,
            Block::Line => 11.0,
            Block::All => 32.0,
        }
    }
}

/// Satu baris aplikasi. Tombol tutupnya hanya ada bila aplikasinya punya jendela, dan harus diklik dua kali.
#[derive(Clone, Default)]
struct Line {
    /// Kosong berarti barisnya tidak terpakai.
    key: String,
    path: String,
    name: String,
    value: String,
    windows: Vec<isize>,
    /// Kapan tombol tutupnya diklik.
    asked: Option<f64>,
}

/// Bacaan proses dari thread latar.
struct Seen {
    ticket: u64,
    apps: Vec<AppUse>,
    cores: Vec<f64>,
    /// Berkas program dan jendelanya.
    open: Vec<(String, isize)>,
    names: HashMap<String, String>,
}

/// Yang ditentukan saat panelnya dibuka, supaya susunannya tidak berubah-ubah sesudahnya.
struct Shape {
    cards: Vec<String>,
    both: bool,
    fans: usize,
    heat: bool,
}

struct Panel {
    layer: Layer,
    item: BarItem,
    monitor: Monitor,
    area: Place,
    above: bool,
    theme: Theme,
    shape: Shape,
    /// Jendela yang dipakai sebelum panelnya dibuka.
    before: isize,
    opened: f64,
    leaving: bool,
    opacity: Anim,
    slide: Anim,
    /// Masih bergerak pada putaran sebelumnya, jadi keadaan akhirnya juga harus ditampilkan.
    moved: bool,
    /// Letak dan ukurannya di layar, dalam piksel.
    at: (i32, i32),
    size: (i32, i32),
    /// Dibuang saat panelnya ditutup, lalu pembaca prosesnya berhenti.
    reader: Option<Sender<()>>,
    ticket: u64,
    lines: Vec<Line>,
    cores: Vec<f64>,
    read: bool,
    /// Puncak tiap grafik; dinaikkan bila datanya lebih tinggi.
    highs: [f32; 2],
    graphs: Vec<Rect>,
    list: Rect,
    mouse: Option<(f32, f32)>,
    asked: Asked,
    pressed: Option<Act>,
    hits: Vec<Hit>,
}

#[derive(Default)]
pub struct Load {
    panel: Option<Panel>,
    ticket: u64,
    /// Baru ditutup oleh tekanan di ikonnya sendiri, jadi lepasnya tombol itu tidak membukanya lagi.
    closed: Option<(BarItem, f64)>,
}

/// Membuka panel untuk angka `item` di bar atas atau Dock, atau menutupnya bila ikonnya diklik lagi.
/// `area` letak ikonnya di layar dalam piksel: kiri, atas, lebar, tinggi. `above` berarti panelnya muncul ke atas, untuk Dock.
pub fn open_load(a: &mut App, item: BarItem, monitor: &Monitor, area: Place, above: bool, now: f64) {
    a.with_part("beban", |p, a| {
        if let Some(l) = (p as &mut dyn Any).downcast_mut::<Load>() {
            l.open(a, item, monitor, area, above, now);
        }
    });
}

impl App {
    /// Panel beban sedang terbuka di layar ini, jadi bar atau Dock di sana tidak boleh bersembunyi.
    pub fn load_on(&self, device: &str) -> bool {
        self.part::<Load>().and_then(|l| l.panel.as_ref()).is_some_and(|p| !p.leaving && p.monitor.device == device)
    }
    /// Menutup panel beban; benar bila tadinya terbuka. Untuk bar dan Dock saat tombol mouse ditekan di sana,
    /// karena klik pertama di luar panel hanya menutupnya.
    pub fn close_load(&mut self) -> bool {
        let (now, mut open) = (self.now(), false);
        self.with_part("beban", |p, a| {
            if let Some(l) = (p as &mut dyn Any).downcast_mut::<Load>() {
                open = l.panel.as_ref().is_some_and(|p| !p.leaving);
                l.close(a, true, now);
            }
        });
        open
    }
}

/// Panelnya memakai tema yang sama dengan bar atau Dock tempat ikonnya berada.
fn theme(a: &mut App, m: &Monitor, above: bool) -> Theme {
    if above {
        let own = a.set.dock_theme;
        return if own == PartTheme::Same { a.th } else { glass::theme(&a.set, glass::is_light(a, own)) };
    }
    let tint = match a.set.bar_color.as_str() {
        "" => glass::base(a.th.light),
        "aksen" => hex(&a.set.accent),
        own => hex(own),
    };
    let behind = a.glass(m, if a.set.bar_material == DockMaterial::Glass { 70 } else { 0 }).map_or([0.0; 3], |p| top_color(&p));
    glass::theme(&a.set, docking::needs_dark_text([tint.r, tint.g, tint.b], a.set.bar_opacity, behind))
}
/// Warna rata-rata wallpaper di balik bar.
fn top_color(p: &Picture) -> [f32; 3] {
    let count = ((p.h / 24).max(1) * p.w) as usize;
    let sum = p.pixels.chunks_exact(4).take(count).fold([0.0; 3], |s, c| [s[0] + c[2] as f32, s[1] + c[1] as f32, s[2] + c[0] as f32]);
    sum.map(|s| s / count.max(1) as f32 / 255.0)
}

/// Membaca proses di latar belakang, hanya selama panelnya terbuka.
fn watch(link: Link, open: Receiver<()>, ticket: u64, rank: AppRank, rows: usize) {
    let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
    let (mut load, mut windows, mut names, mut first) = (ProcessLoad::default(), AppWindows::default(), HashMap::new(), true);
    loop {
        let (apps, cores) = (AppUse::group(load.read(matches!(rank, AppRank::Gpu | AppRank::Heat))), load.cores());
        // Jendela kemajuan salin atau pindah berkas juga milik File Explorer; menutupnya membatalkan pekerjaannya.
        let open_now = windows.read().into_iter().filter(|w| !w.path.is_empty() && appwindows::class_of(w.hwnd) != "OperationStatusWindow").map(|w| (w.path, w.hwnd)).collect();
        // Beban dihitung dari selisih dua bacaan; memorinya sudah benar sejak bacaan pertama.
        if !first || rank == AppRank::Memory {
            for app in AppUse::top(&apps, rank, rows).iter().filter(|x| !x.path.is_empty()) {
                names.entry(app.path.clone()).or_insert_with(|| sensors::describe(&app.path));
            }
            link.send(News::Part("beban", Box::new(Seen { ticket, apps, cores, open: open_now, names: names.clone() })));
        }
        let pause = Duration::from_millis(if first { 700 } else { 1500 });
        if open.recv_timeout(pause) != Err(RecvTimeoutError::Timeout) {
            return;
        }
        first = false;
    }
}

impl Load {
    fn open(&mut self, a: &mut App, item: BarItem, m: &Monitor, area: Place, above: bool, now: f64) {
        if self.closed.take().is_some_and(|(i, at)| i == item && now - at < 600.0) {
            return;
        }
        if self.panel.as_ref().is_some_and(|p| !p.leaving && p.item == item && p.area == area) {
            return self.close(a, true, now);
        }
        let Ok(layer) = Layer::new("Panel beban", Level::Top, true) else { return };
        let theme = theme(a, m, above);
        let Some(s) = a.part::<Sensors>() else { return };
        s.want();
        let (h, fans) = (s.hardware(), s.hardware().fans().len().clamp(1, MOST_FANS));
        let shape = Shape { cards: h.gpus.iter().take(MOST_GPUS).map(|g| g.short_name()).collect(), both: h.main_heat().is_some(), fans, heat: h.temperature.is_some() };
        let rows = if rank(item) == AppRank::Heat { 3 } else { 5 };
        // Panel lain yang masih terbuka diganti; fokusnya tetap kembali ke jendela yang semula.
        let before = self.panel.take().filter(|p| !p.leaving).map_or_else(|| window::foreground().0 as isize, |p| p.before);
        self.ticket += 1;
        let mut p = Panel {
            layer,
            item,
            monitor: m.clone(),
            area,
            above,
            theme,
            shape,
            before,
            opened: now,
            leaving: false,
            opacity: Anim::from_to(now, 0.0, 1.0, a.ms(150.0)),
            slide: Anim::still(if above { 9.0 } else { -9.0 }),
            moved: true,
            at: (0, 0),
            size: (0, 0),
            reader: None,
            ticket: self.ticket,
            lines: vec![Line::default(); rows],
            cores: vec![],
            read: false,
            highs: [0.0; 2],
            graphs: vec![],
            list: Rect::default(),
            mouse: None,
            asked: Asked::default(),
            pressed: None,
            hits: vec![],
        };
        p.slide.go(now, 0.0, a.ms(210.0), Ease::Springy);
        p.draw(a, now);
        p.layer.show(true);
        if !cfg!(test) {
            let ((to, open), link, ticket) = (channel(), a.link(), self.ticket);
            p.reader = Some(to);
            std::thread::spawn(move || watch(link, open, ticket, rank(item), rows));
            // Dengan fokus di sini, Esc dan berpindah ke aplikasi lain menutup panelnya.
            p.layer.focus();
        }
        self.panel = Some(p);
    }
    /// `back` berarti fokus kembali ke jendela yang tadi dipakai.
    fn close(&mut self, a: &App, back: bool, now: f64) {
        let Some(p) = self.panel.as_mut().filter(|p| !p.leaving) else { return };
        (p.leaving, p.reader) = (true, None);
        p.opacity.go(now, 0.0, a.ms(150.0), Ease::Smooth);
        if back && window::foreground() == p.layer.hwnd {
            appwindows::hand_back(p.before);
        }
    }
}

impl Panel {
    fn rank(&self) -> AppRank {
        rank(self.item)
    }
    /// Susunannya: angka, satu menit terakhir, lalu aplikasi penyebabnya.
    fn blocks<'a>(&self, stats: &Stats, s: &'a Sensors) -> Vec<Block<'a>> {
        let (h, shape, gb) = (s.hardware(), &self.shape, t("GB"));
        let share = |v: f32| format!("{}%", v as i32);
        let warmth = |v: f32| format!("{v:.0}°");
        let graph = |low, high, text, series| Block::Graph(Graph { name: String::new(), low, high, text, series });
        let mut all = vec![Block::Title];
        match self.item {
            BarItem::Cpu => all.extend([
                Block::Tiles(vec![
                    Tile::new(t("Beban"), percent(stats.cpu.map(i32::from)), String::new()),
                    Tile::new(t("Kecepatan"), h.cpu_ghz.map(|g| format!("{} GHz", number(g, 1))), String::new()),
                    Tile::heat(t("Suhu"), h.temperature),
                ]),
                graph(0.0, 100.0, share, vec![&s.cpu_past]),
                Block::Heading("Beban tiap inti"),
                Block::Cores,
                Block::Heading("Paling banyak memakai CPU"),
            ]),
            BarItem::Ram => {
                let (used, total) = (stats.ram_used as f64, stats.ram_total as f64);
                all.extend([
                    Block::Tiles(vec![
                        Tile::new(t("Terpakai"), percent(Some(stats.ram as i32)), f("{0} dari {1} GB", &[&number(used, 1), &number(total, 0)])),
                        Tile::new(t("Sisa"), Some(format!("{} {gb}", number(total - used, 1))), String::new()),
                    ]),
                    graph(0.0, 100.0, share, vec![&s.memory_past]),
                    Block::Heading("Paling banyak memakai RAM"),
                ]);
            }
            BarItem::Gpu => {
                let tile = |(i, name): (usize, &String)| {
                    let g = h.gpus.get(i);
                    let heat = g.and_then(|g| g.temperature);
                    let note = joined([degrees(heat), g.and_then(|g| g.memory_gb).map(|m| format!("{} {gb}", number(m, 1)))]);
                    Tile { marked: shape.cards.len() > 1, heat: heat.map(HardwareState::heat_of).unwrap_or_default(), ..Tile::new(name.clone(), percent(g.and_then(|g| g.load)), note) }
                };
                all.extend([
                    Block::Tiles(shape.cards.iter().enumerate().map(tile).collect()),
                    graph(0.0, 100.0, share, s.gpu_past[..shape.cards.len().max(1)].iter().collect()),
                    Block::Heading("Paling banyak memakai GPU"),
                ]);
            }
            BarItem::Temperature => {
                let gpu = shape.both.then(|| Tile { marked: true, ..Tile::heat("GPU".into(), h.main_heat()) });
                let most = joined([s.hottest.map(|c| format!("CPU {c}°")), s.hottest_gpu.filter(|_| shape.both).map(|g| format!("GPU {g}°"))]);
                all.extend([
                    Block::Tiles([Tile { marked: shape.both, ..Tile::heat("CPU".into(), h.temperature) }].into_iter().chain(gpu).collect()),
                    graph(30.0, 100.0, warmth, [&s.temperature_past].into_iter().chain(shape.both.then_some(&s.gpu_temperature_past)).collect()),
                    Block::Peak(f("Tertinggi sejak HanzDeck dibuka: {0}", &[&most])),
                    Block::Heading("Kemungkinan penyebabnya"),
                ]);
            }
            _ => {
                let (fans, several) = (h.fans(), shape.fans > 1);
                let label = |i: usize| if several { format!("{} {}", t("Kipas"), i + 1) } else { t("Kipas") };
                all.push(Block::Tiles((0..shape.fans).map(|i| Tile { marked: several, ..Tile::new(label(i), fans.get(i).map(|rpm| grouped(*rpm)), "RPM".into()) }).collect()));
                // Dua grafik dengan waktu yang sejajar, bukan satu grafik dengan dua skala, supaya hubungan keduanya tidak menipu mata.
                all.push(Block::Graph(Graph { name: "RPM".into(), low: 0.0, high: 5000.0, text: |v| grouped(v.round() as i32), series: s.fan_past[..shape.fans].iter().collect() }));
                if shape.heat {
                    all.push(Block::Graph(Graph { name: t("Suhu"), low: 30.0, high: 100.0, text: warmth, series: vec![&s.temperature_past] }));
                }
                all.push(Block::Heading("Kemungkinan penyebabnya"));
            }
        }
        all.extend([Block::Apps, Block::Line, Block::All]);
        all
    }

    /// Tinggi kartunya.
    fn tall(&self, g: &Gfx, blocks: &[Block]) -> f32 {
        blocks.iter().map(|b| b.tall(g, &self.theme, self.lines.len())).sum::<f32>() + 2.0 * PAD
    }
    fn draw(&mut self, a: &App, now: f64) {
        let Some(s) = a.part::<Sensors>() else { return };
        s.want();
        let (blocks, k) = (self.blocks(&a.stats, s), self.monitor.dpi);
        let tall = self.tall(a.gfx(), &blocks) + 2.0 * EDGE;
        self.size = (((WIDTH + 2.0 * EDGE) * k).ceil() as i32, (tall * k).ceil() as i32);
        // Tepat di atas atau di bawah ikonnya, tetapi tidak keluar dari layarnya.
        let ((x, y, w, h), m, (wide, high)) = (self.area, &self.monitor, self.size);
        let left = (x + w / 2 - wide / 2).min(m.left + m.w - wide).max(m.left);
        let top = if self.above { y - high } else { y + h }.min(m.top + m.h - high).max(m.top);
        self.at = (left, top);
        if let Some(surface) = self.layer.take(wide, high) {
            let tip = self.paint(a, &surface, &blocks).unwrap_or_default();
            self.asked.tell(a, tip, self.theme);
            self.present(surface, now);
        }
    }
    fn present(&mut self, s: Surface, now: f64) {
        let shift = (self.slide.at(now) * self.monitor.dpi).round() as i32;
        self.layer.present(s, self.at.0, self.at.1 + shift, self.opacity.at(now));
    }
    fn moving(&self, now: f64) -> bool {
        self.opacity.moving(now) || self.slide.moving(now)
    }
    fn inside(&self, (x, y): (i32, i32)) -> bool {
        x >= self.at.0 && y >= self.at.1 && x < self.at.0 + self.size.0 && y < self.at.1 + self.size.1
    }

    fn paint(&mut self, a: &App, s: &Surface, blocks: &[Block]) -> windows::core::Result<Option<(Rect, String, f64)>> {
        let (g, k, th) = (a.gfx(), self.monitor.dpi, self.theme);
        g.begin(s)?;
        g.place(k, 0.0, 0.0);
        let card = rect(EDGE, EDGE, WIDTH, self.tall(g, blocks));
        g.framed(card, 14.0, th.panel, th.track);
        let scrolls = HashMap::new();
        let mut ui = Ui::new(g, th, self.mouse.filter(|_| !self.leaving), self.pressed.clone(), &scrolls);
        let mut room = card.inset(PAD, PAD);
        self.graphs.clear();
        for b in blocks {
            let r = room.cut_top(b.tall(g, &th, self.lines.len()));
            let inner = rect(r.x + 8.0, r.y, r.w - 16.0, r.h);
            match b {
                Block::Title => ui.text(&title(self.item), rect(inner.x, r.y + 4.0, inner.w, line(15.0)), ui.strong(15.0)),
                Block::Tiles(all) => paint_tiles(&ui, rect(inner.x, r.y, inner.w, r.h - 6.0), all),
                Block::Graph(graph) => self.paint_graph(&ui, rect(inner.x, r.y + 2.0, inner.w, PLOT), graph),
                Block::Heading(text) => ui.text(&t(text), rect(inner.x, r.y + 4.0, inner.w, line(12.5)), ui.dim(12.5).bold()),
                Block::Cores => self.paint_cores(&ui, rect(inner.x, r.y, inner.w, CORES)),
                Block::Peak(text) => ui.text(text, inner, peak_text(&th)),
                Block::Apps => {
                    self.list = r;
                    self.paint_apps(a, &mut ui, r);
                }
                Block::Line => g.fill(rect(inner.x, r.y + 5.0, inner.w, 1.0), 0.0, th.track),
                Block::All => {
                    let c = th.fg.fade(ui.row(r, false, act("semua", 0)));
                    ui.glyph("\u{E9D9}", rect(r.x + 4.0, r.y, 14.0, r.h), 14.0, c);
                    ui.text(&t("Lihat semua"), rect(r.x + 36.0, r.y, r.w - 44.0, r.h), Txt::new(13.5, c));
                }
            }
        }
        g.end()?;
        self.hits = ui.hits;
        Ok(ui.tip)
    }

    fn paint_graph(&mut self, ui: &Ui, r: Rect, graph: &Graph) {
        let (g, th, at) = (ui.g, ui.th, self.graphs.len().min(1));
        self.graphs.push(r);
        // Puncaknya dibulatkan ke atas bila datanya lebih tinggi, dan tidak turun lagi selama panelnya terbuka.
        let (most, step) = (graph.series.iter().flat_map(|s| s.values).flatten().fold(0.0, f32::max), if graph.high > 1000.0 { 1000.0 } else { 10.0 });
        let high = if most > graph.high { (most / step).ceil() * step } else { graph.high }.max(self.highs[at]);
        self.highs[at] = high;
        let x = |i: usize| r.x + SIDE + i as f32 * (r.w - 2.0 * SIDE) / SECONDS as f32;
        let y = |v: f32| r.bottom() - SIDE - ((v - graph.low) / (high - graph.low)).clamp(0.0, 1.0) * (r.h - 2.0 * SIDE);
        let pointed = self.mouse.filter(|m| r.has(*m)).map(|m| second_at(r, m.0));
        g.fill(r, 8.0, th.wash);
        g.fill(rect(r.x + SIDE, r.cy() - 0.5, r.w - 2.0 * SIDE, 1.0), 0.0, th.track);
        if let Some(i) = pointed {
            g.fill(rect(x(i) - 0.5, r.y + SIDE, 1.0, r.h - 2.0 * SIDE), 0.0, th.faint);
        }
        // Deret pertama digambar terakhir supaya selalu di depan.
        for (n, series) in graph.series.iter().enumerate().rev() {
            let c = if n == 0 { th.accent } else { th.dim };
            let points: Vec<Option<(f32, f32)>> = series.values.iter().enumerate().map(|(i, v)| v.map(|v| (x(i), y(v)))).collect();
            for run in points.split(Option::is_none).filter(|run| run.len() > 1) {
                let run: Vec<(f32, f32)> = run.iter().flatten().copied().collect();
                if graph.series.len() == 1 {
                    let floor = r.bottom() - SIDE;
                    let under: Vec<_> = [(run[0].0, floor)].into_iter().chain(run.iter().copied()).chain([(run[run.len() - 1].0, floor)]).collect();
                    g.polygon(&under, c.fade(0.14));
                }
                g.curve(&run, c, 2.0);
            }
            if let Some((px, py)) = points[pointed.unwrap_or(SECONDS)] {
                g.dot(px, py, 4.5, th.panel);
                g.dot(px, py, 2.5, c);
            }
        }
        let prefix = if graph.name.is_empty() { String::new() } else { format!("{}  ·  ", graph.name) };
        let when = match pointed {
            Some(SECONDS) => t("Sekarang"),
            Some(i) => f("{0} detik lalu", &[&(SECONDS - i)]),
            None => t("1 menit terakhir"),
        };
        let side = match pointed {
            Some(i) => graph.series.iter().map(|s| s.values[i].map_or("–".into(), graph.text)).collect::<Vec<_>>().join("  ·  "),
            None => format!("{} – {}", (graph.text)(graph.low), (graph.text)(high)),
        };
        let foot = rect(r.x, r.bottom() + 3.0, r.w, line(11.5));
        let style = Txt { color: if pointed.is_some() { th.fg } else { th.dim }, ..ui.dim(11.5) }.right();
        ui.text(&side, foot, style);
        ui.text(&format!("{prefix}{when}"), rect(foot.x, foot.y, foot.w - g.width(&side, style) - 4.0, foot.h), ui.dim(11.5));
    }

    /// Satu batang tegak untuk tiap inti prosesor.
    fn paint_cores(&self, ui: &Ui, r: Rect) {
        let n = self.cores.len() as f32;
        let gap = if n > 32.0 { 1.0 } else { 3.0 };
        let wide = ((r.w - gap * (n - 1.0)) / n.max(1.0)).max(1.0);
        for (i, load) in self.cores.iter().enumerate() {
            let (x, tall) = (r.x + i as f32 * (wide + gap), *load as f32 / 100.0 * r.h);
            ui.g.fill(rect(x, r.y, wide, r.h), 3.0, ui.th.track);
            if tall >= 1.0 {
                ui.g.fill(rect(x, r.bottom() - tall, wide, tall), 3.0, ui.th.accent);
            }
        }
    }

    fn paint_apps(&self, a: &App, ui: &mut Ui, r: Rect) {
        if self.lines.iter().all(|l| l.key.is_empty()) {
            let text = if self.read { t("Tidak ada aplikasi yang memberatkan saat ini.") } else { "…".into() };
            return ui.text(&text, rect(r.x + 8.0, r.y + 4.0, r.w - 16.0, r.h - 4.0), ui.dim(13.0).wrap().top());
        }
        for (i, l) in self.lines.iter().enumerate().filter(|l| !l.1.key.is_empty()) {
            let b = rect(r.x + 8.0, r.y + i as f32 * ROW, r.w - 10.0, ROW);
            let icon = rect(b.x, b.cy() - 9.0, 18.0, 18.0);
            match Some(&l.path).filter(|p| !p.is_empty()).and_then(|p| icons::get(&a.link(), "beban", p, 36)) {
                Some(p) => ui.g.picture(&p, icon, 0.0),
                None => ui.glyph("\u{E770}", icon, 14.0, ui.th.fg),
            }
            // Tempat tombolnya selalu ada, jadi angkanya tetap sebaris.
            let (sure, asked) = (t("Tutup?"), l.asked.is_some() && !l.windows.is_empty());
            let end = if asked { (ui.g.measure(&sure, ui.plain(12.0), 10_000.0).0 + 16.0).max(26.0) } else { 26.0 };
            let side = rect(b.right() - end, b.y, end, b.h);
            if asked {
                let button = side.center(end, line(12.0) + 6.0);
                ui.soft_button(button, "", act("yakin", i), true);
                ui.text(&sure, button.inset(-2.0, 0.0), Txt::new(12.0, RED).center());
            } else if !l.windows.is_empty() {
                let fg = ui.th.fg;
                ui.icon_button(side.center(26.0, 26.0), "\u{E711}", 11.0, fg, &f("Tutup {0}", &[&l.name]), act("tutup", i), true);
            }
            let value = ui.g.measure(&l.value, ui.dim(12.5).digits(), 10_000.0).0;
            ui.text(&l.value, rect(side.x - 6.0 - value, b.y, value + 2.0, b.h), ui.dim(12.5).digits());
            let name = rect(b.x + 28.0, b.y, side.x - 14.0 - value - b.x - 28.0, b.h);
            ui.text(&l.name, name, ui.plain(13.0));
            ui.tip(name, &l.name, false);
        }
    }

    /// Memasukkan bacaan baru ke barisnya.
    fn take(&mut self, known: Option<&Running>, seen: Seen) {
        self.read = true;
        if !seen.cores.is_empty() {
            self.cores = seen.cores;
        }
        let shown: Vec<String> = self.lines.iter().map(|l| l.key.clone()).filter(|k| !k.is_empty()).collect();
        let hold = self.mouse.is_some_and(|m| self.list.has(m));
        let next = AppUse::arrange(&shown, &seen.apps, self.rank(), self.lines.len(), hold);
        let (rank, own) = (self.rank(), std::env::current_exe().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default());
        for (i, l) in self.lines.iter_mut().enumerate() {
            match next.get(i) {
                None => *l = Line::default(),
                // Aplikasinya baru saja ditutup; barisnya tetap di tempat sampai mouse pergi.
                Some(None) => (l.value, l.asked, l.windows) = ("–".into(), None, vec![]),
                Some(Some(app)) => {
                    if l.key != app.key() {
                        *l = Line { key: app.key().into(), path: app.path.clone(), name: name_of(app, known, &seen.names), ..Default::default() };
                    }
                    let path = app.path.to_lowercase();
                    l.windows = if path.is_empty() || path == own { vec![] } else { seen.open.iter().filter(|w| w.0.to_lowercase() == path).map(|w| w.1).collect() };
                    l.value = app.text(rank);
                }
            }
        }
    }
}

/// Nama di Menu Mulai, atau yang ditulis pembuat programnya, atau nama berkasnya.
fn name_of(app: &AppUse, known: Option<&Running>, names: &HashMap<String, String>) -> String {
    if app.path.is_empty() {
        return app.name.clone();
    }
    let found = known.map(|r| r.known.find("", &app.path)).filter(|k| k.target != app.path).map(|k| k.name);
    found.or_else(|| names.get(&app.path).filter(|n| !n.is_empty()).cloned()).unwrap_or_else(|| app.name.clone())
}

/// Salah satu tombol mouse sedang atau baru saja ditekan, juga ketukan touchpad yang selesai di antara dua pemeriksaan.
fn pressed() -> bool {
    let keys = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(|k| !cfg!(test) && unsafe { GetAsyncKeyState(k.0 as i32) } != 0);
    keys.contains(&true)
}

/// Detik yang ditunjuk mouse, sebagai indeks riwayat.
fn second_at(r: Rect, x: f32) -> usize {
    let step = (r.w - 2.0 * SIDE) / SECONDS as f32;
    ((x - r.x - SIDE) / step).round().clamp(0.0, SECONDS as f32) as usize
}

fn paint_tiles(ui: &Ui, r: Rect, all: &[Tile]) {
    let n = columns(all.len());
    let (wide, tall) = (r.w / n as f32, r.h / all.len().div_ceil(n).max(1) as f32);
    for (i, tile) in all.iter().enumerate() {
        let mut c = rect(r.x + (i % n) as f32 * wide, r.y + (i / n) as f32 * tall, wide - 6.0, tall);
        let mut head = c.cut_top(line(12.5));
        if tile.marked {
            let key = head.cut_left(16.0);
            ui.g.fill(rect(key.x, key.y + 7.3, 10.0, 3.0), 1.5, if i == 0 { ui.th.accent } else { ui.th.dim });
        }
        ui.text(&tile.label, head, ui.dim(12.5));
        ui.text(tile.value.as_deref().unwrap_or("–"), c.cut_top(line(23.0)), ui.strong(23.0).digits());
        let tint = match tile.heat {
            Heat::Hot => RED,
            Heat::Warm => ORANGE,
            Heat::Normal => ui.th.dim,
        };
        ui.text(&tile.note, c.cut_top(line(12.0)), Txt::new(12.0, tint));
    }
}

impl Part for Load {
    fn name(&self) -> &'static str {
        "beban"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let Some(p) = self.panel.as_mut().filter(|p| !p.leaving) else { return };
        match (what, p.lines.get_mut(n as usize)) {
            ("tutup", Some(l)) => l.asked = Some(now),
            // Klik kedua dari klik ganda bukan persetujuan.
            ("yakin", Some(l)) if l.asked.is_some_and(|at| now - at >= unsafe { GetDoubleClickTime() } as f64) => {
                l.asked = None;
                // Tes tidak pernah menutup jendela pengguna.
                let obeyed = cfg!(test) || l.windows.iter().fold(true, |all, w| appwindows::close(*w) && all);
                if !obeyed {
                    // Windows tidak mengizinkan aplikasi biasa memerintah aplikasi yang berjalan sebagai administrator.
                    a.show_hud(Hud { warn: true, ..Hud::text("\u{E72E}", t("Aplikasi ini berjalan sebagai administrator")) }, now);
                }
            }
            ("semua", _) => {
                let (m, above, x) = (p.monitor.clone(), p.above, p.area.0 + p.area.2 / 2);
                self.close(a, true, now);
                if above {
                    return a.open_page(Page::System, now);
                }
                let top = a.set.bar_height as f32;
                return a.toggle_shade(Page::System, &m, top, Some((x - m.left) as f32 / m.dpi), now);
            }
            _ => {}
        }
        p.draw(a, now);
    }
    fn second(&mut self, a: &mut App, now: f64) {
        if let Some(p) = self.panel.as_mut().filter(|p| !p.leaving) {
            p.draw(a, now);
        }
    }
    fn step(&mut self, a: &mut App, now: f64) {
        let Some(p) = &mut self.panel else { return };
        if p.leaving && !p.opacity.moving(now) {
            self.panel = None;
            return;
        }
        let moving = p.moving(now);
        if (moving || p.moved)
            && let Some(s) = p.layer.take(p.size.0, p.size.1)
        {
            p.present(s, now);
        }
        p.moved = moving;
        if p.leaving {
            return;
        }
        let mut stale = false;
        for l in &mut p.lines {
            if l.asked.is_some_and(|at| now - at >= ASK) {
                (l.asked, stale) = (None, true);
            }
        }
        if stale {
            p.draw(a, now);
        }
        // Klik di bar, Dock, atau notch tidak memindahkan fokus, jadi tombol mouse-nya yang diperiksa. Klik yang membukanya tidak dihitung.
        let (pressed, (x, y)) = (pressed(), window::cursor());
        if pressed && now - p.opened > 120.0 && !p.inside((x, y)) {
            let (l, t, w, h) = p.area;
            if x >= l && y >= t && x < l + w && y < t + h {
                self.closed = Some((p.item, now));
            }
            // Jendela aplikasi lain mengambil fokusnya sendiri; bar, Dock, dan notch tidak, jadi fokusnya dikembalikan dari sini.
            let under = unsafe { WindowFromPoint(POINT { x, y }) };
            self.close(a, appwindows::process_of(under.0 as isize) == std::process::id(), now);
        }
    }
    fn moving(&self, now: f64) -> bool {
        self.panel.as_ref().is_some_and(|p| p.moving(now))
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        self.panel.as_ref().map(|_| now + 30.0)
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let Some(p) = self.panel.as_mut().filter(|p| !p.leaving) else { return };
        // Kabar lainnya: ikon yang ditunggu sudah siap.
        if let Ok(seen) = news.downcast::<Seen>() {
            if seen.ticket != p.ticket {
                return;
            }
            p.take(a.part::<Running>(), *seen);
        }
        p.draw(a, now);
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(p) = self.panel.as_mut().filter(|p| p.layer.id() == id) else { return false };
        if p.leaving {
            return true;
        }
        let k = p.monitor.dpi;
        let at = |x: i32, y: i32| (x as f32 / k, y as f32 / k);
        let hit = |p: &Panel, m| p.hits.iter().rev().find(|h| h.area.has(m)).map(|h| h.act.clone());
        match pane {
            Pane::Move(x, y) => {
                p.layer.track();
                // Digambar lagi hanya bila yang ditunjuk berganti.
                let look = |p: &Panel, m: Option<(f32, f32)>| m.map(|m| (hit(p, m), p.graphs.iter().position(|g| g.has(m)).map(|i| (i, second_at(p.graphs[i], m.0)))));
                let (before, now_at) = (look(p, p.mouse), Some(at(x, y)));
                p.mouse = now_at;
                if look(p, now_at) == before {
                    return true;
                }
            }
            Pane::Leave => (p.mouse, p.pressed) = (None, None),
            Pane::Down(x, y) | Pane::Double(x, y) => {
                p.mouse = Some(at(x, y));
                p.pressed = hit(p, at(x, y));
            }
            Pane::Up(x, y) => {
                let (pressed, here) = (p.pressed.take(), hit(p, at(x, y)));
                if let (true, Some(Act::Part(_, what, n))) = (pressed == here, pressed) {
                    self.act(a, what, n, now);
                    return true;
                }
            }
            Pane::Key(k) if k == VK_ESCAPE.0 => {
                self.close(a, true, now);
                return true;
            }
            Pane::Blur | Pane::Close => {
                self.close(a, false, now);
                return true;
            }
            _ => return true,
        }
        p.draw(a, now);
        true
    }
    fn foreground(&mut self, a: &mut App, hwnd: isize, now: f64) {
        if self.panel.as_ref().is_some_and(|p| p.layer.id() != hwnd) {
            self.close(a, false, now);
        }
    }
    fn display(&mut self, a: &mut App, now: f64) {
        self.close(a, false, now);
    }
    fn quit(&mut self, _a: &mut App) {
        self.panel = None;
    }
}

#[cfg(test)]
impl Load {
    /// Bacaan karangan: dua aplikasi punya jendela, yang lain tidak.
    fn sample(&mut self, a: &App) -> &mut Panel {
        let p = self.panel.as_mut().unwrap();
        let (explorer, notepad, game) = (r"C:\Windows\explorer.exe", r"C:\Windows\System32\notepad.exe", r"C:\Contoh\permainan.exe");
        let app = |name: &str, path: &str, cpu, memory, gpu| AppUse { name: name.into(), path: path.into(), cpu, memory, gpu };
        let seen = Seen {
            ticket: p.ticket,
            apps: vec![
                app("permainan", game, 31.4, 3_900_000_000, 38.0),
                app("explorer", explorer, 6.2, 420_000_000, 1.4),
                app("notepad", notepad, 2.8, 96_000_000, 0.0),
                app(AppUse::WINDOWS, "", 2.1, 1_900_000_000, 0.9),
                app("Microsoft Defender", "", 1.2, 310_000_000, 0.0),
                app("kecil", r"C:\Contoh\kecil.exe", 0.6, 24_000_000, 0.0),
            ],
            cores: (0..16).map(|i| 50.0 + 45.0 * (i as f64 * 1.9).sin()).collect(),
            open: vec![(notepad.into(), 1), (explorer.to_uppercase(), 2)],
            names: HashMap::from([(game.into(), "Permainan dengan nama yang panjang sekali".into()), (explorer.into(), "Windows Explorer".into()), (notepad.into(), "Notepad".into())]),
        };
        for path in [explorer, notepad, game] {
            icons::sample(path, 36);
        }
        p.take(a.part::<Running>(), seen);
        p.draw(a, 1000.0);
        p
    }
}

/// Panel dengan bacaan yang sama dengan `DockSamples` versi C#, untuk foto pembanding. `asked` baris yang sedang bertanya sebelum menutup.
#[cfg(test)]
pub fn photo_on(a: &mut App, item: BarItem, m: &Monitor, asked: Option<usize>) -> Surface {
    open_load(a, item, m, (900, 0, 90, 48), false, 0.0);
    let windows = std::env::var("WINDIR").unwrap_or_default();
    let (explorer, notepad) = (format!(r"{windows}\explorer.exe"), format!(r"{windows}\System32\notepad.exe"));
    let app = |name: &str, path: &str, cpu, memory, gpu| AppUse { name: name.into(), path: path.into(), cpu, memory, gpu };
    let apps = vec![
        app("game", r"C:\Contoh\Permainan dengan nama yang panjang sekali.exe", 31.4, 3_900_000_000, 38.0),
        app("explorer", &explorer, 6.2, 420_000_000, 1.4),
        app("notepad", &notepad, 2.8, 96_000_000, 0.0),
        app(AppUse::WINDOWS, "", 2.1, 1_900_000_000, 0.9),
        app("MsMpEng", "", 1.2, 310_000_000, 0.0),
        app("kecil", r"C:\Contoh\kecil.exe", 0.6, 24_000_000, 0.0),
    ];
    let cores = (0..16).map(|i| 50.0 + 45.0 * (i as f64 * 1.9).sin()).collect();
    let names = HashMap::from([(notepad.clone(), sensors::describe(&notepad))]);
    let mut out = None;
    a.with_part("beban", |p, a| {
        let l = (p as &mut dyn Any).downcast_mut::<Load>().unwrap();
        let p = l.panel.as_mut().unwrap();
        p.theme = a.th;
        p.take(a.part::<Running>(), Seen { ticket: p.ticket, apps, cores, open: vec![(notepad, 1), (explorer, 2)], names });
        if let Some(i) = asked {
            p.lines[i].asked = Some(0.0);
        }
        let blocks = p.blocks(&a.stats, a.part::<Sensors>().unwrap());
        p.draw(a, 1000.0);
        let s = Surface::new(p.size.0, p.size.1).unwrap();
        p.paint(a, &s, &blocks).unwrap();
        out = Some(s);
        l.panel = None;
    });
    out.unwrap()
}

/// Foto semua panelnya dengan bacaan karangan, dalam tema gelap dan terang.
#[cfg(test)]
pub fn photos(a: &mut App) -> Vec<(String, Surface)> {
    let m = Monitor { device: "uji".into(), w: 1920, h: 1080, dpi: 1.5, ..Default::default() };
    let mut out = vec![];
    for light in [false, true] {
        for (item, name) in [(BarItem::Cpu, "cpu"), (BarItem::Ram, "ram"), (BarItem::Gpu, "gpu"), (BarItem::Temperature, "suhu"), (BarItem::Fan, "kipas")] {
            open_load(a, item, &m, (900, 0, 90, 48), false, 0.0);
            a.with_part("beban", |p, a| {
                let p = (p as &mut dyn Any).downcast_mut::<Load>().unwrap().sample(a);
                p.theme = glass::theme(&a.set, light);
                // Yang terang sekaligus memperlihatkan pertanyaan sebelum menutup dan satu detik yang ditunjuk.
                if light {
                    p.lines[1].asked = Some(0.0);
                    p.mouse = p.graphs.first().map(|g| (g.x + 180.0, g.cy()));
                }
                let blocks = p.blocks(&a.stats, a.part::<Sensors>().unwrap());
                let s = Surface::new(p.size.0, p.size.1).unwrap();
                p.paint(a, &s, &blocks).unwrap();
                out.push((format!("beban-{name}{}", if light { "-terang" } else { "" }), s));
            });
        }
    }
    a.with_part("beban", |p, a| p.quit(a));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICON: Place = (900, 0, 90, 48);
    fn screen() -> Monitor {
        Monitor { device: "uji".into(), w: 1920, h: 1080, dpi: 1.5, ..Default::default() }
    }
    fn app(name: &str) -> App {
        let folder = std::env::temp_dir().join(format!("hanzdeck-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let mut a = App::quiet(folder).unwrap();
        a.part_mut::<Sensors>().unwrap().sample();
        a
    }
    fn with<T>(a: &mut App, f: impl FnOnce(&mut Load, &mut App) -> T) -> T {
        let mut out = None;
        a.with_part("beban", |p, a| out = Some(f((p as &mut dyn Any).downcast_mut::<Load>().unwrap(), a)));
        out.unwrap()
    }
    fn places(p: &Panel, what: &str) -> Vec<Rect> {
        p.hits.iter().filter(|h| matches!(h.act, Act::Part("beban", w, _) if w == what)).map(|h| h.area).collect()
    }
    /// Klik sungguhan lewat jendelanya.
    fn click(a: &mut App, r: Rect, now: f64) {
        let id = with(a, |l, _| l.panel.as_ref().unwrap().layer.id());
        let (x, y) = ((r.cx() * 1.5) as i32, (r.cy() * 1.5) as i32);
        for pane in [Pane::Move(x, y), Pane::Down(x, y), Pane::Up(x, y)] {
            assert!(with(a, |l, a| l.layer(a, id, pane, now)));
        }
    }

    #[test]
    fn tombol_tutup_bertanya_dulu() {
        let mut a = app("beban-tutup");
        open_load(&mut a, BarItem::Cpu, &screen(), ICON, false, 0.0);
        let close = with(&mut a, |l, a| places(l.sample(a), "tutup"));
        assert_eq!(close.len(), 2, "hanya aplikasi yang punya jendela");
        click(&mut a, close[0], 2000.0);
        let sure = with(&mut a, |l, _| {
            let p = l.panel.as_ref().unwrap();
            assert_eq!((places(p, "tutup").len(), places(p, "yakin").len()), (1, 1));
            places(p, "yakin")[0]
        });
        // Klik kedua dari klik ganda bukan persetujuan, jadi pertanyaannya tetap ada.
        click(&mut a, sure, 2050.0);
        assert!(with(&mut a, |l, _| l.panel.as_ref().unwrap().lines[1].asked.is_some()));
        with(&mut a, |l, a| l.step(a, 2050.0 + ASK));
        assert!(with(&mut a, |l, _| places(l.panel.as_ref().unwrap(), "tutup").len() == 2), "pertanyaannya hilang setelah tiga detik");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    /// Hanya membaca, dan yang dicetak hanya jumlahnya: `cargo test sensor_laptop -- --ignored --nocapture`.
    #[test]
    #[ignore = "membaca beban proses dan daftar jendela di laptop ini"]
    fn sensor_laptop_panel_berhenti_saat_ditutup() {
        let ((close, open), (send, news)) = (channel::<()>(), channel());
        let link = Link::new(send, windows::Win32::Foundation::HWND::default());
        let thread = std::thread::spawn(move || watch(link, open, 7, AppRank::Heat, 3));
        let start = std::time::Instant::now();
        for i in 0..3 {
            let Ok(News::Part("beban", seen)) = news.recv_timeout(Duration::from_secs(8)) else { panic!("tidak ada bacaan") };
            let seen = seen.downcast::<Seen>().unwrap();
            println!("{} ms: {} aplikasi, {} inti, {} jendela, {} nama", start.elapsed().as_millis(), seen.apps.len(), seen.cores.len(), seen.open.len(), seen.names.len());
            assert!(seen.ticket == 7 && seen.apps.len() > 5 && !seen.cores.is_empty() && (i == 0 || seen.names.len() <= 9));
        }
        drop(close);
        thread.join().unwrap();
        assert!(news.try_recv().is_err(), "tidak ada bacaan lagi setelah ditutup");
    }

    #[test]
    fn baris_diam_selama_mouse_di_atasnya() {
        let mut a = app("beban-diam");
        open_load(&mut a, BarItem::Cpu, &screen(), ICON, false, 0.0);
        with(&mut a, |l, a| {
            let p = l.sample(a);
            let names = |p: &Panel| p.lines.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
            let before = names(p);
            assert_eq!(before, ["Permainan dengan nama yang panjang sekali", "Windows Explorer", "Notepad", "Windows", "Microsoft Defender"]);
            let only = |p: &Panel| Seen { ticket: p.ticket, apps: vec![AppUse { name: "baru".into(), path: r"C:\baru.exe".into(), cpu: 90.0, memory: 0, gpu: 0.0 }], cores: vec![], open: vec![], names: HashMap::new() };
            p.mouse = Some((p.list.cx(), p.list.cy()));
            p.take(None, only(p));
            assert!(names(p) == before && p.lines.iter().all(|l| l.value == "–" && l.windows.is_empty()) && p.cores.len() == 16);
            p.mouse = None;
            p.take(None, only(p));
            assert_eq!(names(p), ["baru", "", "", "", ""]);
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn letak_dan_isi_tiap_panel() {
        let mut a = app("beban-letak");
        let labels = |item| -> String {
            open_load(&mut a, item, &screen(), ICON, false, 0.0);
            with(&mut a, |l, a| {
                let p = l.sample(a);
                assert!(p.at == (900 + 45 - 246, 48) && p.size.0 == 492 && p.graphs.len() == if item == BarItem::Fan { 2 } else { 1 }, "{item:?}");
                let tiles = |b: &Block| if let Block::Tiles(all) = b { all.iter().map(|t| format!("{}={} ", t.label, t.value.as_deref().unwrap_or("–"))).collect() } else { String::new() };
                p.blocks(&a.stats, a.part::<Sensors>().unwrap()).iter().map(tiles).collect()
            })
        };
        let all: Vec<String> = [BarItem::Cpu, BarItem::Gpu, BarItem::Temperature, BarItem::Fan].map(labels).to_vec();
        assert!(all[0].contains("Kecepatan=3,9 GHz Suhu=68°"), "{all:?}");
        assert_eq!(all[1..], ["RTX 4050=42% Radeon 780M=7% ", "CPU=68° GPU=61° ", "Kipas 1=4.200 Kipas 2=4.500 "]);
        // Di Dock panelnya ke atas, dan di pojok layar tidak keluar dari layarnya.
        open_load(&mut a, BarItem::Ram, &screen(), (1880, 1020, 40, 40), true, 0.0);
        with(&mut a, |l, _| {
            let p = l.panel.as_ref().unwrap();
            assert_eq!((p.at.0 + p.size.0, p.at.1 + p.size.1), (1920, 1020));
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn menekan_ikonnya_lagi_menutup_panelnya() {
        let mut a = app("beban-lagi");
        open_load(&mut a, BarItem::Cpu, &screen(), ICON, false, 0.0);
        with(&mut a, |l, a| {
            l.closed = Some((BarItem::Cpu, 1000.0));
            l.close(a, false, 1000.0);
            assert!(l.wake(a, 1000.0).is_some() && l.moving(1000.0));
        });
        // Lepasnya tombol mouse di ikon yang sama tidak membukanya lagi; klik berikutnya membuka seperti biasa.
        open_load(&mut a, BarItem::Cpu, &screen(), ICON, false, 1100.0);
        with(&mut a, |l, a| l.step(a, 1200.0));
        assert!(with(&mut a, |l, a| l.panel.is_none() && l.wake(a, 1200.0).is_none()), "selesai memudar lalu dilepas");
        open_load(&mut a, BarItem::Cpu, &screen(), ICON, false, 1300.0);
        assert!(a.load_on("uji") && !a.load_on("lain"));
        // Ketukan touchpad sudah selesai sebelum tekanannya sempat terlihat: klik kedua langsung menutup.
        open_load(&mut a, BarItem::Cpu, &screen(), ICON, false, 1400.0);
        assert!(!a.load_on("uji"));
        open_load(&mut a, BarItem::Ram, &screen(), ICON, false, 1450.0);
        assert!(with(&mut a, |l, _| l.panel.as_ref().unwrap().item == BarItem::Ram), "angka lain menggantikannya");
        assert!(a.close_load() && !a.close_load() && !a.load_on("uji"));
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
