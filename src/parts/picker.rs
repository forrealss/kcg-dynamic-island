//! Memilih aplikasi terpasang, berkas, folder, atau alamat web sebagai pintasan.
//! Dibuka lewat `App::pick_app`; pilihannya diserahkan ke penutup yang diberikan, dan tidak ada apa-apa bila dibatalkan.
use super::Part;
use crate::{
    Act, FieldId, ScrollId,
    app::{App, Board, View},
    core::shelf,
    geom::{Rect, rect},
    gfx::Txt,
    lang::{f, t},
    settings::{Shortcut, is_web},
    theme::BLACK,
    ui::Ui,
    win::{
        apps::{self, Installed},
        appwindows, icons,
        layer::{Layer, Level},
        shell,
        window::{self, Monitor, Pane},
    },
};
use std::{any::Any, sync::Arc};
use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

type Then = Box<dyn FnOnce(&mut App, Shortcut)>;

/// Ruang bayangan di sekeliling kartunya, ukuran kartunya, dan tinggi baris daftarnya.
const EDGE: f32 = 12.0;
const SIZE: (f32, f32) = (460.0, 580.0);
const ROW: f32 = 36.0;
const FIELD: FieldId = FieldId::Part("pemilih.cari");
const LIST: ScrollId = ScrollId::Part("pemilih");

#[derive(Default)]
pub struct Picker {
    layer: Option<Layer>,
    board: Board,
    then: Option<Then>,
    before: isize,
    k: f32,
    place: (i32, i32),
    apps: Option<Arc<Vec<Installed>>>,
    /// Nama dan alamat yang cocok.
    shown: Vec<(String, String)>,
    query: String,
    at: usize,
    /// Jendelanya sedang digeser: letak mouse dan letak jendelanya saat mulai.
    grab: Option<((i32, i32), (i32, i32))>,
    stale: bool,
    drawn: f64,
}

impl App {
    /// Membuka pemilihnya; `then` menerima pilihannya.
    pub fn pick_app(&mut self, then: impl FnOnce(&mut App, Shortcut) + 'static) {
        let then: Then = Box::new(then);
        self.with::<Picker>(|p, a| p.open(a, then));
    }
}

/// Skala dan letak jendela seukuran ini: di tengah jendela Pengaturan, atau di tengah layar.
pub fn centered(a: &App, (w, h): (f32, f32)) -> (f32, (i32, i32)) {
    let (owner, all) = (a.options_hwnd(), window::monitors());
    let device = if owner.is_invalid() { String::new() } else { appwindows::monitor_of(owner.0 as isize) };
    let m = all.iter().find(|m| m.device == device).or(all.iter().find(|m| m.primary)).cloned().unwrap_or(Monitor { w: 1920, h: 1080, work: (0, 0, 1920, 1080), dpi: 1.0, ..Default::default() });
    let r = if owner.is_invalid() { (m.work.0, m.work.1, m.work.2 - m.work.0, m.work.3 - m.work.1) } else { appwindows::bounds(owner.0 as isize) };
    let (w, h) = ((w * m.dpi).round() as i32, (h * m.dpi).round() as i32);
    (m.dpi, (r.0 + (r.2 - w) / 2, (r.1 + (r.3 - h) / 2).max(m.work.1)))
}
/// Kartu jendelanya: bayangan, judul, dan tombol tutup.
pub fn frame(ui: &mut Ui, c: Rect, title: &str, close: Act) {
    let (g, th) = (ui.g, ui.th);
    for i in 0..8 {
        let d = i as f32 * 1.4;
        g.frame(c.inset(-d, -d).moved(0.0, 2.0), 12.0 + d, BLACK.fade(0.09 * (1.0 - i as f32 / 8.0)), 1.5);
    }
    g.fill(c, 12.0, th.panel);
    g.frame(c.inset(0.5, 0.5), 11.5, th.track, 1.0);
    ui.text(title, rect(c.x + 18.0, c.y + 8.0, c.w - 70.0, 30.0), ui.strong(14.0));
    ui.icon_button(rect(c.right() - 42.0, c.y + 7.0, 32.0, 32.0), "\u{E8BB}", 11.0, th.fg, "", close, true);
}
fn act(what: &'static str, n: usize) -> Act {
    Act::Part("pemilih", what, n as i64)
}
fn host(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let name = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    name.rsplit('@').next().unwrap_or(name).split(':').next().unwrap_or(name).to_lowercase()
}

impl Picker {
    fn open(&mut self, a: &mut App, then: Then) {
        self.then = Some(then);
        if let Some(l) = &self.layer {
            return l.focus();
        }
        let owner = a.options_hwnd();
        let Ok(layer) = Layer::new(&t("Tambah pintasan"), Level::Normal, true) else { return };
        self.before = window::foreground().0 as isize;
        (self.k, self.place) = centered(a, (SIZE.0 + 2.0 * EDGE, SIZE.1 + 2.0 * EDGE));
        a.set_field(FIELD, "");
        (self.board, self.query, self.at) = (Board::default(), String::new(), 0);
        self.board.set_focus(Some(FIELD));
        self.apps = apps::latest(&a.link(), "pemilih");
        self.filter();
        layer.own(owner);
        self.layer = Some(layer);
        self.paint(a);
        if let Some(l) = &self.layer {
            l.show(true);
            if !cfg!(test) {
                l.focus();
            }
        }
    }
    fn close(&mut self) {
        if self.layer.take().is_some() && !cfg!(test) {
            appwindows::hand_back(self.before);
        }
        *self = Picker::default();
    }
    fn finish(&mut self, a: &App, item: Shortcut) {
        let then = self.then.take();
        self.close();
        a.soon(move |a| {
            if let Some(then) = then {
                then(a, item);
            }
        });
    }
    fn accept(&mut self, a: &App) {
        let Some((name, target)) = self.shown.get(self.at).cloned() else { return };
        let item = if is_web(&target) { Shortcut { name: host(&target), target, glyph: Some("\u{E774}".into()) } } else { Shortcut { name, target, glyph: None } };
        self.finish(a, item);
    }
    /// Menyaring daftarnya; yang diketik seperti alamat web ditawarkan paling atas.
    fn filter(&mut self) {
        let query = self.query.trim().to_lowercase();
        let all = self.apps.iter().flat_map(|a| a.iter()).filter(|a| query.is_empty() || a.name.to_lowercase().contains(&query));
        self.shown = all.map(|a| (a.name.clone(), a.target.clone())).collect();
        let typed = self.query.trim();
        let web = if typed.contains("://") { typed.to_owned() } else { format!("https://{typed}") };
        if typed.contains('.') && !typed.contains(' ') && is_web(&web) {
            self.shown.insert(0, (f("Buka alamat {0}", &[&web]), web));
        }
        (self.at, self.stale) = (0, true);
        self.board.scroll_to(LIST, 0.0);
    }
    fn step_by(&mut self, by: i32) {
        self.at = (self.at as i32 + by).clamp(0, self.shown.len().max(1) as i32 - 1) as usize;
        let (top, view) = (self.at as f32 * ROW, Picker::list().h);
        let now = self.board.scrolled_to(LIST);
        self.board.scroll_to(LIST, now.min(top).max(top + ROW - view));
    }

    fn card() -> Rect {
        rect(EDGE, EDGE, SIZE.0, SIZE.1)
    }
    fn list() -> Rect {
        let c = Picker::card();
        rect(c.x + 12.0, c.y + 116.0, c.w - 24.0, c.h - 116.0 - 62.0)
    }
    fn pixels(&self) -> (i32, i32) {
        (((SIZE.0 + 2.0 * EDGE) * self.k).round() as i32, ((SIZE.1 + 2.0 * EDGE) * self.k).round() as i32)
    }
    fn view(&self) -> View {
        (self.k, 0.0, 0.0)
    }
    fn draw(&self, a: &App, ui: &mut Ui) {
        let (g, th, c) = (ui.g, ui.th, Picker::card());
        frame(ui, c, &t("Tambah pintasan"), act("tutup", 0));
        let hint = t("Cari aplikasi atau ketik alamat web");
        a.paint_field(ui, rect(c.x + 16.0, c.y + 48.0, c.w - 32.0, 36.0), FIELD, "", false);
        ui.text(&hint, rect(c.x + 18.0, c.y + 90.0, c.w - 36.0, 18.0), ui.dim(12.5));

        let list = Picker::list();
        ui.scroll(list, LIST, |ui, r| {
            for (i, (name, target)) in self.shown.iter().enumerate() {
                let b = rect(r.x, r.y + i as f32 * ROW, r.w, ROW);
                if b.bottom() < list.y || b.y > list.bottom() {
                    continue; // hanya baris yang terlihat yang memuat ikonnya
                }
                ui.row(b.inset(0.0, 1.0), i == self.at, act("pilih", i));
                let at = rect(b.x + 10.0, b.cy() - 11.0, 22.0, 22.0);
                if is_web(target) {
                    ui.glyph("\u{E774}", at, 18.0, th.fg);
                } else if let Some(p) = icons::get(&a.link(), "pemilih", target, 48) {
                    g.picture(&p, icons::inside(&p, at), 0.0);
                }
                ui.text(name, rect(b.x + 44.0, b.y, b.w - 56.0, b.h), ui.plain(14.0));
            }
            self.shown.len() as f32 * ROW
        });
        if self.shown.is_empty() {
            let text = t(if self.apps.as_ref().is_some_and(|a| !a.is_empty()) { "Tidak ada aplikasi yang cocok." } else { "Membaca daftar aplikasi." });
            ui.text(&text, list, ui.dim(14.0).center());
        }

        let wide = |label: &str| g.width(label, Txt::new(13.0, th.fg)) + 28.0;
        let (y, file, folder) = (c.bottom() - 48.0, t("Pilih berkas"), t("Pilih folder"));
        let first = rect(c.x + 16.0, y, wide(&file), 32.0);
        ui.soft_button(first, &file, act("berkas", 0), true);
        ui.soft_button(rect(first.right() + 8.0, y, wide(&folder), 32.0), &folder, act("folder", 0), true);
        let (add, label) = (rect(c.right() - 16.0 - 96.0, y, 96.0, 32.0), t("Tambah"));
        if self.shown.is_empty() {
            ui.soft_button(add, &label, act("tambah", 0), false);
        } else {
            ui.primary_button(add, &label, act("tambah", 0));
        }
    }
    fn paint(&mut self, a: &mut App) {
        (self.stale, self.drawn) = (false, a.now());
        let (w, h) = self.pixels();
        let Some(mut layer) = self.layer.take() else { return };
        if let Some(s) = layer.take(w, h) {
            let (mut board, th, view) = (std::mem::take(&mut self.board), a.th, self.view());
            a.draw_board(&mut board, view, &s, th, |a, ui| self.draw(a, ui));
            self.board = board;
            layer.present(s, self.place.0, self.place.1, 1.0);
        }
        self.layer = Some(layer);
    }
    /// Memilih dari dialog Windows di thread lain, supaya Dock dan notch tetap bergerak.
    fn browse(&self, a: &App, folder: bool) {
        let owner = self.layer.as_ref().map_or(0, Layer::id);
        let pick = move || {
            let owner = HWND(owner as *mut _);
            if folder { shell::pick_folder(owner, &t("Pilih folder")) } else { shell::pick_any(owner, &t("Pilih berkas")) }
        };
        a.on_shell(pick, move |a, path| {
            let Some(path) = path else { return };
            let file = shelf::name_of(&path).to_owned();
            let name = if folder { file } else { file.rsplit_once('.').map_or(file.clone(), |f| f.0.to_owned()) };
            a.with::<Picker>(|p, a| p.finish(a, Shortcut { name, target: path, glyph: None }));
        });
    }
}

impl Part for Picker {
    fn name(&self) -> &'static str {
        "pemilih"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
        match what {
            "pilih" => (self.at, self.stale) = (n as usize, true),
            "tambah" => self.accept(a),
            "berkas" => self.browse(a, false),
            "folder" => self.browse(a, true),
            "tutup" => self.close(),
            // Pintasan baru untuk halaman Beranda.
            "beranda" => a.soon(|a| a.pick_app(|a, item| a.change(|s| s.shortcuts.push(item)))),
            _ => {}
        }
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, _now: f64) -> bool {
        let Some(layer) = self.layer.take() else { return false };
        let mine = layer.id() == id;
        if mine {
            let bar = |y: i32| (y as f32 / self.k) < EDGE + 44.0;
            match pane {
                Pane::Close | Pane::Key(27) => {
                    self.layer = Some(layer);
                    self.close();
                    return true;
                }
                Pane::Key(k) if matches!(VIRTUAL_KEY(k), VK_UP | VK_DOWN) => self.step_by(if VIRTUAL_KEY(k) == VK_UP { -1 } else { 1 }),
                Pane::Key(k) if VIRTUAL_KEY(k) == VK_RETURN => {
                    self.layer = Some(layer);
                    self.accept(a);
                    return true;
                }
                Pane::Down(x, y) if bar(y) && !self.board.hits_at(self.view(), x, y) => self.grab = Some((window::cursor(), self.place)),
                Pane::Move(..) if self.grab.is_some() => {
                    if let (Some((from, at)), now) = (self.grab, window::cursor()) {
                        self.place = (at.0 + now.0 - from.0, at.1 + now.1 - from.1);
                    }
                }
                Pane::Up(..) if self.grab.take().is_some() => {}
                pane => {
                    let (mut board, view) = (std::mem::take(&mut self.board), self.view());
                    a.board_input(&mut board, view, &layer, pane);
                    board.set_focus(Some(FIELD));
                    self.board = board;
                    if let Pane::Double(x, y) = pane {
                        let (list, (x, y)) = (Picker::list(), (x as f32 / self.k, y as f32 / self.k));
                        let row = ((y - list.y + self.board.scrolled_to(LIST)) / ROW) as usize;
                        if list.has((x, y)) && row < self.shown.len() {
                            (self.at, self.layer) = (row, Some(layer));
                            self.accept(a);
                            return true;
                        }
                    }
                }
            }
            self.stale = true;
        }
        self.layer = Some(layer);
        if mine && a.field(FIELD) != self.query {
            self.query = a.field(FIELD).to_owned();
            self.filter();
        }
        mine
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if self.layer.is_none() {
            return;
        }
        if news.is::<apps::Changed>() {
            self.apps = apps::latest(&a.link(), "pemilih");
            self.filter();
        }
        self.stale |= news.is::<icons::Ready>();
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.layer.is_some() && (self.stale || now - self.drawn > 265.0) {
            self.paint(a);
        }
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        self.layer.as_ref().map(|_| if self.stale { now } else { self.drawn + 266.0 })
    }
    fn quit(&mut self, _a: &mut App) {
        self.layer = None;
    }
}

#[cfg(test)]
impl Picker {
    fn sample() -> Arc<Vec<Installed>> {
        let names = ["Browser", "Catatan", "Galeri", "Kalender", "Kalkulator", "Kamera", "Musik", "Obrolan", "Peta", "Sketsa", "Surel", "Terminal"];
        names.iter().for_each(|n| icons::sample(&format!("pemilih-{n}"), 48));
        Arc::new(names.iter().map(|n| Installed { name: (*n).into(), target: format!("pemilih-{n}"), path: String::new() }).collect())
    }
    pub fn photo(a: &mut App, query: &str) -> Option<crate::gfx::Surface> {
        let mut out = None;
        a.pick_app(|_, _| {});
        a.set_field(FIELD, query);
        a.with::<Picker>(|p, a| {
            (p.apps, p.query, p.k) = (Some(Picker::sample()), query.into(), 1.5);
            p.filter();
            let (w, h) = p.pixels();
            let Ok(s) = crate::gfx::Surface::new(w, h) else { return };
            let (mut board, th) = (std::mem::take(&mut p.board), a.th);
            a.draw_board(&mut board, p.view(), &s, th, |a, ui| p.draw(a, ui));
            out = Some(s);
            p.close();
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn memilih_aplikasi_dan_alamat_web() {
        let _bahasa = crate::lang::only("id");
        let folder = std::env::temp_dir().join(format!("hanzdeck-pemilih-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let mut a = App::quiet(folder).unwrap();
        let got: Rc<RefCell<Vec<Shortcut>>> = Rc::default();
        let mut pick = |query: &str, down: usize| {
            let to = got.clone();
            a.pick_app(move |_, item| to.borrow_mut().push(item));
            a.with::<Picker>(|p, a| {
                (p.apps, p.query) = (Some(Picker::sample()), query.into());
                p.filter();
                let id = p.layer.as_ref().unwrap().id();
                a.set_field(FIELD, query);
                for _ in 0..down {
                    p.layer(a, id, Pane::Key(VK_DOWN.0), 0.0);
                }
                assert!(p.layer(a, id, Pane::Key(VK_RETURN.0), 0.0));
                // Daftar kosong: Enter tidak memilih apa pun, dan jendelanya tetap terbuka sampai ditutup.
                assert_eq!(p.layer(a, id, Pane::Close, 0.0), query == "tidak ada");
                assert!(p.layer.is_none());
            });
            a.run_soon();
        };
        pick("kal", 1);
        pick("contoh.id/halaman", 0);
        pick("tidak ada", 0);
        let got = got.borrow();
        assert_eq!(got.iter().map(|g| (g.name.as_str(), g.target.as_str())).collect::<Vec<_>>(), [("Kalkulator", "pemilih-Kalkulator"), ("contoh.id", "https://contoh.id/halaman")]);
        assert_eq!(host("https://a@Contoh.ID:8080/x?y"), "contoh.id");
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
