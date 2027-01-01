//! Dock di bawah layar: aplikasi favorit, yang sedang berjalan, dan isi khusus seperti Tempat Sampah.
//! Juga menyembunyikan taskbar Windows selama Dock menyala, bila diminta.
mod actions;
mod menus;
mod options;
mod peek;
#[cfg(test)]
mod tests;
mod window;

use super::{
    Part, dock_icons,
    glass::Glass,
    running::{Running, RunningApp},
    status::Status,
};
use crate::{
    app::{Alert, App},
    core::docking::{AppMatch, KnownApp},
    lang::t,
    options::Rows,
    settings::{DockHiding, DockItem, DockKind, Settings},
    win::{
        apps, drop, icons, places, shortcuts, taskbar,
        window::{self as screen, Monitor, Pane},
    },
};
pub use actions::{MOST, pin_to_dock};
pub use options::EXTRA;
use peek::Peek;
use std::{any::Any, collections::HashSet, path::PathBuf};
use window::Window;
use windows::Win32::{Foundation::RECT, UI::Input::KeyboardAndMouse::VK_LBUTTON};

/// Yang dipakai bersama oleh Dock di semua layar.
#[derive(Default)]
pub struct Shared {
    /// Diperiksa di latar belakang, karena Tempat Sampah yang penuh lama dihitung.
    trash_full: bool,
    /// Layar tempat menu Dock sedang terbuka.
    menu: Option<String>,
    peek: Peek,
    /// Animasi Windows menyala.
    animate: bool,
    /// Nomor terakhir yang diberikan ke sebuah ikon.
    next: u64,
}

#[derive(Default)]
pub struct Dock {
    windows: Vec<Window>,
    shared: Shared,
    on: bool,
    hide_taskbar: Option<bool>,
    seeding: bool,
    checking: bool,
    /// Isi yang dilepas dan tempatnya dulu, supaya bisa dikembalikan.
    gone: Vec<(DockItem, usize)>,
    /// Nomor perubahan aplikasi berjalan, ikon sistem, dan kaca yang terakhir dipakai.
    seen: (u64, u64, u64),
    music: Option<(String, bool, u64)>,
    looked: f64,
    seconds: u32,
    /// Aplikasi yang sedang diseret dari Menu Mulai: nama dan alamatnya.
    carried: Option<(String, String)>,
}

/// Isi Dock beserta jendelanya; aplikasi berjalan yang tidak tersemat menyusul setelah aplikasi tersemat terakhir.
/// Yang tersemat disertai urutannya di pengaturan.
type Entry = (Option<(usize, DockItem)>, Option<RunningApp>);

fn entries(a: &App) -> Vec<Entry> {
    let (none, s) = (Running::default(), &a.set);
    let all = a.part::<Running>().unwrap_or(&none);
    let mut free: Vec<&RunningApp> = all.apps.iter().collect();
    let (mut list, mut after): (Vec<Entry>, usize) = (vec![], 0);
    for (at, item) in s.dock_items.iter().enumerate() {
        let mut mine: Option<RunningApp> = None;
        for one in if item.kind == DockKind::Group { &item.items[..] } else { std::slice::from_ref(item) } {
            // Aplikasi yang tersemat dua kali, misalnya juga di dalam grup, tampak berjalan di kedua tempatnya.
            let Some(found) = all.apps.iter().find(|r| all.known.is(one, &r.app)) else { continue };
            free.retain(|f| f.app != found.app);
            match &mut mine {
                Some(m) => m.windows.extend(found.windows.iter().cloned()),
                None => mine = Some(found.clone()),
            }
        }
        list.push((Some((at, item.clone())), mine));
        if matches!(item.kind, DockKind::App | DockKind::Group) || after == 0 && matches!(item.kind, DockKind::Start | DockKind::Search) {
            after = list.len();
        }
    }
    if s.dock_running {
        list.splice(after..after, free.into_iter().map(|r| (None, Some(r.clone()))));
    }
    list
}

impl App {
    /// Titik tengah tombol Mulai sebagai bagian dari lebar layar ini; None bila tidak ada.
    pub fn dock_start(&self, device: &str) -> Option<f32> {
        let w = self.part::<Dock>()?.windows.iter().find(|w| w.device() == device)?;
        w.tiles.iter().find(|t| t.kind() == DockKind::Start && !t.leaving).map(|t| w.center_of(t.id))
    }
    /// Semua jendela menurut urutan isi Dock.
    pub fn dock_order(&self) -> Vec<isize> {
        entries(self).into_iter().filter_map(|e| e.1).flat_map(|r| r.windows).map(|w| w.hwnd).collect()
    }
    /// Menyeret aplikasi dengan mouse, misalnya dari Menu Mulai. Dilepas di atas Dock berarti disematkan.
    pub fn carry_app(&mut self, name: &str, target: &str) {
        let app = (name.to_owned(), target.to_owned());
        self.with::<Dock>(|d, _| d.carried = Some(app));
    }
}

/// Aplikasi yang tersemat di taskbar Windows, sebagai isi Dock. Dipanggil dari thread STA.
pub fn taskbar_items(folder: &str) -> Vec<DockItem> {
    let known = AppMatch::new(apps::installed().into_iter().map(|a| KnownApp { name: a.name, target: a.target, path: a.path }));
    shortcuts::pinned().iter().map(|p| actions::keep(folder, p, &known)).collect()
}
/// Saat pertama kali dinyalakan, Dock langsung berisi aplikasi yang tersemat di taskbar.
fn seed(s: &mut Settings, items: Vec<DockItem>) {
    s.dock_seeded = true;
    if s.dock_items != DockItem::defaults() {
        return;
    }
    let (apps, rest): (Vec<DockItem>, Vec<DockItem>) = s.dock_items.drain(..).filter(|i| i.kind != DockKind::Start).partition(|i| i.kind == DockKind::App);
    let mut seen = HashSet::new();
    let apps = items.into_iter().chain(apps).filter(|i| seen.insert(i.target.to_lowercase()));
    s.dock_items = DockItem::clean([DockItem::of(DockKind::Start)].into_iter().chain(apps).chain(rest).collect());
}

/// Setelan yang mengubah tampilan atau perilakunya.
fn look(s: &Settings) -> impl PartialEq + use<> {
    let base = (s.theme, s.accent.clone(), s.start_logo, s.start_image.clone(), s.dock_theme, s.dock_material, s.dock_blur, s.dock_opacity, s.dock_border, s.dock_corner);
    let size = (s.dock_size, s.dock_magnify, s.dock_spacing, s.dock_margin, s.dock_layout, s.dock_place, s.dock_space, s.dock_hiding, s.dock_running, s.dock_labels);
    let rest = (s.dock_system, s.dock_tray, s.dock_fade, s.dock_icon_folder.clone(), s.dock_hide_taskbar, s.language, s.clock, s.surface_color.clone(), s.dock_items.clone());
    (base, size, rest)
}

impl Dock {
    /// Menerapkan setelan terbaru di semua layar.
    fn refresh(&mut self, a: &mut App) {
        self.shared.animate = if cfg!(test) { self.shared.animate } else { screen::animations() };
        for w in &mut self.windows {
            w.apply(a, &mut self.shared);
        }
        let shown = self.windows.iter().any(|w| !w.strip.is_empty());
        a.use_status("dock", shown);
    }
    /// Aplikasi yang berjalan, jendelanya, atau yang aktif berubah.
    fn running(&mut self, a: &mut App) {
        for w in &mut self.windows {
            w.sync(a, &mut self.shared);
        }
        self.shared.peek.renew(a, &self.windows);
    }
    fn check(&mut self, a: &mut App) {
        for w in &mut self.windows {
            w.check(a, &mut self.shared);
        }
    }
    fn arrange(&mut self, a: &mut App) {
        let monitors: Vec<Monitor> = if self.on { screen::monitors().into_iter().filter(|m| a.set.dock_all_screens || m.primary).collect() } else { vec![] };
        for w in self.windows.iter().filter(|w| monitors.iter().all(|m| m.device != w.device())) {
            self.shared.peek.close_on(a, w.device());
        }
        self.windows.retain(|w| monitors.iter().any(|m| m.device == w.device()));
        for m in monitors {
            match self.windows.iter_mut().find(|w| w.device() == m.device) {
                Some(w) => w.move_to(a, &mut self.shared, m),
                None => {
                    if let Some(mut w) = Window::new(a, m) {
                        w.apply(a, &mut self.shared);
                        w.layer.show(true);
                        self.windows.push(w);
                    }
                }
            }
        }
    }
    /// Ikon ini berhenti melompat.
    fn calm(&mut self, id: u64) {
        self.windows.iter_mut().for_each(|w| w.calm(id));
    }
    fn launch(&mut self, a: &App, device: &str, id: u64) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.device() == device) {
            actions::launch(a, &self.shared, w, id);
        }
    }

    fn apply_taskbar(&self, a: &App, hide: bool) {
        taskbar::want(hide);
        let folder = PathBuf::from(a.folder());
        a.background(
            move || taskbar::settle(&folder),
            |a, done| {
                if let Err(problem) = done {
                    let now = a.now();
                    a.change(|s| s.dock_hide_taskbar = false);
                    return a.announce(Alert::new("\u{E7BA}", t("Taskbar tidak disembunyikan"), problem), now);
                }
                taskbar::keep();
                a.with::<Dock>(|d, a| d.refresh(a));
            },
        );
    }
    fn check_trash(&mut self, a: &App) {
        if self.checking || !a.set.dock_items.iter().any(|i| i.kind == DockKind::Trash) {
            return;
        }
        self.checking = true;
        a.background(places::recycle_bin_empty, |a, empty| {
            a.with::<Dock>(|d, a| {
                d.checking = false;
                if d.shared.trash_full == empty {
                    d.shared.trash_full = !empty;
                    dock_icons::forget(places::RECYCLE_BIN);
                    d.running(a);
                }
            });
        });
    }
    fn seed(&mut self, a: &App) {
        if std::mem::replace(&mut self.seeding, true) {
            return;
        }
        let folder = a.folder();
        a.on_shell(
            move || taskbar_items(&folder),
            |a, items| {
                a.with::<Dock>(|d, _| d.seeding = false);
                a.change(|s| seed(s, items));
            },
        );
    }

    /// Letak ikon tiap jendela, tujuan animasi saat jendelanya diperkecil.
    fn aim(&self, a: &App) {
        let mut all = vec![];
        if let Some(r) = a.part::<Running>().filter(|_| a.set.dock_minimize) {
            for w in r.apps.iter().flat_map(|x| &x.windows) {
                let dock = self.windows.iter().find(|d| d.device() == w.monitor).or(self.windows.first());
                let place = dock.and_then(|d| d.tiles.iter().find(|t| t.windows().iter().any(|x| x.hwnd == w.hwnd)).and_then(|t| d.place_of(t)));
                all.extend(place.map(|(x, y, wide, tall)| (w.hwnd, RECT { left: x, top: y, right: x + wide, bottom: y + tall })));
            }
        }
        if let Ok(mut icons) = screen::ICONS.lock() {
            *icons = all;
        }
    }

    /// Aplikasi dari Menu Mulai mengikuti mouse sampai tombolnya dilepas.
    fn carry(&mut self, a: &mut App, at: (i32, i32), held: bool) {
        let mut over = false;
        for w in &mut self.windows {
            let p = w.from_screen(at);
            if w.holds(p) {
                over = true;
                if held {
                    w.carried_over(p);
                    continue;
                }
            }
            w.leave_now();
        }
        if !cfg!(test) {
            screen::set_cursor(if !held { screen::Shape::Arrow } else if over { screen::Shape::Hand } else { screen::Shape::No });
        }
        if !held
            && let Some((name, target)) = self.carried.take()
            && over
        {
            pin_to_dock(a, &name, &target, "");
        }
    }
    fn music(&self, a: &App) -> Option<(String, bool, u64)> {
        let player = a.set.dock_items.iter().any(|i| i.kind == DockKind::Player);
        player.then(|| (a.track.as_ref().map(|t| t.title.clone()).unwrap_or_default(), a.track.as_ref().is_some_and(|t| t.playing), a.cover.as_ref().map_or(0, |c| c.0.id)))
    }
    fn versions(a: &App) -> (u64, u64, u64) {
        (a.part::<Running>().map_or(0, |r| r.version), a.part::<Status>().map_or(0, |s| s.version), a.part::<Glass>().map_or(0, |g| g.version))
    }
}

/// Untuk foto pembanding di `app::banding_desktop`.
#[cfg(test)]
impl Dock {
    /// Memasang Dock di layar karangan ini, tanpa animasi.
    pub fn pose(&mut self, a: &mut App, m: &Monitor) {
        (self.windows, self.shared.animate) = (vec![], false);
        let mut w = Window::new(a, m.clone()).unwrap();
        w.apply(a, &mut self.shared);
        w.settle(a, &mut self.shared);
        self.windows.push(w);
    }
    pub fn photo(&mut self, a: &mut App, mouse: Option<f64>) -> crate::gfx::Surface {
        // Sudah cukup lama ditunjuk, jadi pilihan jendelanya juga sudah terbuka dan menggantikan namanya.
        self.windows[0].photo(a, &mut self.shared, mouse, false);
        self.shared.peek.step(a, &mut self.windows, 1e9);
        self.windows[0].photo(a, &mut self.shared, None, false).unwrap()
    }
    /// Menu klik kanan isi pertama yang cocok, atau isi grupnya.
    pub fn open_menu(&mut self, a: &mut App, which: impl Fn(&window::Tile) -> bool, inside: bool) {
        let (w, shared) = (&self.windows[0], &mut self.shared);
        let id = w.find(which);
        match w.tile(id).cloned().filter(|_| inside) {
            Some(tile) => menus::open_group(a, shared, w, &tile),
            None => menus::open(a, shared, w, Some(id)),
        }
    }
}

impl Part for Dock {
    fn name(&self) -> &'static str {
        "dock"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
        match what {
            "kembalikan" => {
                if let Some((item, place)) = self.gone.get(n as usize).cloned() {
                    actions::restore(a, item, place);
                }
            }
            "panel-tutup" => {
                if !self.windows.iter().any(|w| a.flyout_on("dock", w.device())) {
                    self.shared.menu = None;
                }
                // Dock yang disembunyikan boleh turun lagi.
                self.windows.iter_mut().for_each(Window::wake);
            }
            what => options::act(a, what, n),
        }
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        if self.shared.peek.input(a, id, pane, now) {
            return true;
        }
        let Some(w) = self.windows.iter_mut().find(|w| w.layer.id() == id) else { return false };
        w.input(a, &mut self.shared, pane, now);
        true
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if news.is::<icons::Ready>() {
            self.windows.iter_mut().for_each(Window::wake);
            self.shared.peek.touch();
            a.touch_flyout();
        } else if let Ok(placed) = news.downcast::<drop::Placed>() {
            let (id, at, files) = match *placed {
                drop::Placed::At(id, x, y) => (id, Some((x, y)), None),
                drop::Placed::Left(id) => (id, None, None),
                drop::Placed::Files(id, x, y, files) => (id, Some((x, y)), Some(files)),
            };
            let Some(w) = self.windows.iter_mut().find(|w| w.layer.id() == id) else { return };
            let at = at.map(|p| w.from_screen(p));
            match (at, files) {
                (Some(at), Some(files)) => {
                    let tile = w.tile_at(at);
                    w.leave_now();
                    actions::drop_files(a, w, tile, files);
                }
                (Some(at), None) => w.carried_over(at),
                _ => w.leave_now(),
            }
        }
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.carried.is_some() && !cfg!(test) {
            self.carry(a, screen::cursor(), screen::held_now(VK_LBUTTON));
        }
        if self.windows.is_empty() {
            return;
        }
        let (seen, music) = (Dock::versions(a), self.music(a));
        let before = std::mem::replace(&mut self.seen, seen);
        if seen.2 != before.2 {
            self.refresh(a);
        } else if seen.0 != before.0 || music != self.music {
            self.running(a);
        }
        self.music = music;
        if (seen.0, seen.1) != (before.0, before.1) {
            self.windows.iter_mut().for_each(|w| w.refresh_status(a, &mut self.shared, false));
        }
        // Jendela yang digeser tidak dikabarkan ke mana-mana; hanya dipantau bila Dock harus menghindarinya.
        if a.set.dock_hiding == DockHiding::WhenCovered && now - self.looked >= 250.0 {
            self.looked = now;
            self.check(a);
        }
        let busy = self.windows.iter().any(|w| w.due(a, now).is_some());
        for w in &mut self.windows {
            w.frame(a, &mut self.shared, now);
        }
        self.shared.peek.step(a, &mut self.windows, now);
        if busy {
            self.aim(a);
        }
    }
    fn wake(&self, a: &App, now: f64) -> Option<f64> {
        if self.carried.is_some() {
            return Some(now + 15.0);
        }
        if self.windows.is_empty() {
            return None;
        }
        let fresh = (Dock::versions(a) != self.seen).then_some(now);
        let covered = (a.set.dock_hiding == DockHiding::WhenCovered).then_some(self.looked + 250.0);
        self.windows.iter().filter_map(|w| w.due(a, now)).chain(self.shared.peek.wake(now)).chain(fresh).chain(covered).reduce(f64::min)
    }
    fn second(&mut self, a: &mut App, _now: f64) {
        taskbar::keep();
        if !self.on {
            return;
        }
        self.seconds += 1;
        // Skala layar lain yang berganti tidak selalu dikabarkan ke notch.
        if self.seconds.is_multiple_of(3) {
            self.arrange(a);
        }
        self.check(a);
        self.windows.iter_mut().for_each(|w| w.refresh_status(a, &mut self.shared, false));
        if self.seconds.is_multiple_of(5) {
            self.check_trash(a);
        }
    }
    fn foreground(&mut self, a: &mut App, _hwnd: isize, _now: f64) {
        self.check(a);
    }
    fn display(&mut self, a: &mut App, _now: f64) {
        if self.on {
            self.arrange(a);
            self.refresh(a);
        }
    }
    fn explorer(&mut self, a: &mut App, _now: f64) {
        self.windows.iter_mut().for_each(|w| w.forget_space(a));
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, now: f64) {
        let was = self.on;
        if !cfg!(test) {
            let hide = a.set.dock_on && a.set.dock_hide_taskbar;
            if self.hide_taskbar.replace(hide) != Some(hide) {
                self.apply_taskbar(a, hide);
            }
            if self.on != a.set.dock_on {
                self.on = a.set.dock_on;
                a.use_running("dock", self.on, now);
                self.seconds = 0;
                if self.on {
                    self.shared.animate = screen::animations();
                    self.check_trash(a);
                } else {
                    self.shared.peek.close(a);
                    a.use_status("dock", false);
                }
            }
            if self.on && !a.set.dock_seeded {
                self.seed(a);
            }
            self.arrange(a);
        }
        if was != self.on || look(before) != look(&a.set) { self.refresh(a) } else { self.running(a) }
        if !self.on {
            self.aim(a);
        }
    }
    fn quit(&mut self, a: &mut App) {
        let now = a.now();
        self.windows.clear();
        self.shared.peek = Peek::default();
        self.aim(a);
        if std::mem::take(&mut self.on) {
            a.use_running("dock", false, now);
            a.use_status("dock", false);
        }
        taskbar::leave(&PathBuf::from(a.folder()));
    }
    fn sections(&self) -> &'static [&'static str] {
        &["Dock"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        options::rows(a, r);
    }
}
