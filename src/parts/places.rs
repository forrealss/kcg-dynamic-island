//! Jendela "Pilih kota": mencari nama kota di Open-Meteo, atau memakai lokasi perangkat ini.
//! Dibuka lewat `App::pick_place`; pilihannya diserahkan ke penutup yang diberikan, dan tidak ada apa-apa bila dibatalkan.
use super::{Part, picker, watch};
use crate::{
    Act, FieldId, ScrollId,
    app::{App, Board, View},
    core::weather,
    geom::{Rect, rect},
    lang::{code, t},
    news::News,
    settings::Place,
    ui::Ui,
    win::{
        appwindows,
        layer::{Layer, Level},
        senses,
        window::{self, Pane},
    },
};
use std::any::Any;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

type Then = Box<dyn FnOnce(&mut App, Place)>;

/// Ruang bayangan di sekeliling kartunya, ukuran kartunya, dan tinggi baris daftarnya.
const EDGE: f32 = 12.0;
const SIZE: (f32, f32) = (440.0, 480.0);
const ROW: f32 = 46.0;
/// Dicari setelah ketikannya berhenti selama ini.
const PAUSE: f64 = 350.0;
const FIELD: FieldId = FieldId::Part("kota.cari");
const LIST: ScrollId = ScrollId::Part("kota");

#[derive(Default)]
pub struct Places {
    layer: Option<Layer>,
    board: Board,
    then: Option<Then>,
    before: isize,
    k: f32,
    at: (i32, i32),
    query: String,
    ask: Option<f64>,
    found: Vec<Place>,
    chosen: usize,
    status: String,
    locating: bool,
    /// Jendelanya sedang digeser: letak mouse dan letak jendelanya saat mulai.
    grab: Option<((i32, i32), (i32, i32))>,
    stale: bool,
    drawn: f64,
}

enum Seen {
    /// Hasil untuk ketikan ini; None berarti jaringannya bermasalah.
    Found(String, Option<Vec<Place>>),
    Here(Option<(f64, f64, f64)>),
}

impl App {
    /// Membuka pemilih kotanya; `then` menerima pilihannya.
    pub fn pick_place(&mut self, then: impl FnOnce(&mut App, Place) + 'static) {
        let then: Then = Box::new(then);
        self.with::<Places>(|p, a| p.open(a, then));
    }
}

fn act(what: &'static str, n: usize) -> Act {
    Act::Part("kota", what, n as i64)
}

impl Places {
    fn open(&mut self, a: &mut App, then: Then) {
        if let Some(l) = &self.layer {
            self.then = Some(then);
            return l.focus();
        }
        let owner = a.options_hwnd();
        let Ok(layer) = Layer::new(&t("Pilih kota"), Level::Normal, true) else { return };
        *self = Places { then: Some(then), before: window::foreground().0 as isize, ..Default::default() };
        (self.k, self.at) = picker::centered(a, (SIZE.0 + 2.0 * EDGE, SIZE.1 + 2.0 * EDGE));
        a.set_field(FIELD, "");
        self.board.set_focus(Some(FIELD));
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
        *self = Places::default();
    }
    fn finish(&mut self, a: &App, place: Place) {
        let then = self.then.take();
        self.close();
        a.soon(move |a| {
            if let Some(then) = then {
                then(a, place);
            }
        });
    }
    fn accept(&mut self, a: &App) {
        if let Some(p) = self.found.get(self.chosen).cloned() {
            self.finish(a, p);
        }
    }
    fn step_by(&mut self, by: i32) {
        self.chosen = (self.chosen as i32 + by).clamp(0, self.found.len().max(1) as i32 - 1) as usize;
        let (top, view) = (self.chosen as f32 * ROW, Places::list().h);
        let now = self.board.scrolled_to(LIST);
        self.board.scroll_to(LIST, now.min(top).max(top + ROW - view));
    }

    fn card() -> Rect {
        rect(EDGE, EDGE, SIZE.0, SIZE.1)
    }
    fn list() -> Rect {
        let c = Places::card();
        rect(c.x + 12.0, c.y + 116.0, c.w - 24.0, c.h - 116.0 - 62.0)
    }
    fn view(&self) -> View {
        (self.k, 0.0, 0.0)
    }
    fn pixels(&self) -> (i32, i32) {
        (((SIZE.0 + 2.0 * EDGE) * self.k).round() as i32, ((SIZE.1 + 2.0 * EDGE) * self.k).round() as i32)
    }
    fn draw(&self, a: &App, ui: &mut Ui) {
        let c = Places::card();
        picker::frame(ui, c, &t("Pilih kota"), act("tutup", 0));
        a.paint_field(ui, rect(c.x + 16.0, c.y + 48.0, c.w - 32.0, 36.0), FIELD, "", false);
        ui.text(&t("Ketik nama kota. Pencarian memakai open-meteo.com."), rect(c.x + 18.0, c.y + 90.0, c.w - 36.0, 18.0), ui.dim(12.5));
        let list = Places::list();
        ui.scroll(list, LIST, |ui, r| {
            for (i, p) in self.found.iter().enumerate() {
                let b = rect(r.x, r.y + i as f32 * ROW, r.w, ROW);
                ui.row(b.inset(0.0, 1.0), i == self.chosen, act("pilih", i));
                ui.text(&p.name, rect(b.x + 12.0, b.y + 4.0, b.w - 24.0, 19.0), ui.strong(14.0));
                ui.text(&p.region, rect(b.x + 12.0, b.y + 23.0, b.w - 24.0, 17.0), ui.dim(12.5));
            }
            self.found.len() as f32 * ROW
        });
        if self.found.is_empty() {
            ui.text(&self.status, list.inset((list.w - 300.0) / 2.0, 0.0), ui.dim(14.0).wrap().center());
        }
        let y = c.bottom() - 48.0;
        let (here, label) = (t("Lokasi perangkat ini"), t("Pakai kota ini"));
        let wide = ui.g.width(&here, ui.plain(13.0)) + 28.0;
        ui.soft_button(rect(c.x + 16.0, y, wide, 32.0), &here, act("di-sini", 0), !self.locating);
        let w = (ui.g.width(&label, ui.strong(13.0)) + 32.0).max(96.0);
        let b = rect(c.right() - 16.0 - w, y, w, 32.0);
        if self.found.is_empty() {
            ui.soft_button(b, &label, act("pakai", 0), false);
        } else {
            ui.primary_button(b, &label, act("pakai", 0));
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
            layer.present(s, self.at.0, self.at.1, 1.0);
        }
        self.layer = Some(layer);
    }
    fn background(&self, a: &App, work: impl FnOnce() -> Seen + Send + 'static) {
        if cfg!(test) {
            return;
        }
        let link = a.link();
        std::thread::spawn(move || {
            let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
            link.send(News::Part("kota", Box::new(work())));
        });
    }
}

impl Part for Places {
    fn name(&self) -> &'static str {
        "kota"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
        match what {
            // Dari halaman Salat.
            "salat" => a.soon(|a| a.pick_place(|a, p| a.change(|s| (s.place, s.place_auto) = (Some(p), false)))),
            // Kota di halaman Cuaca mengikuti kota salat, kecuali pengguna memilih kota cuaca sendiri.
            "cuaca" => a.soon(|a| {
                a.pick_place(|a, p| {
                    a.change(|s| if s.place.is_none() { s.place = Some(p) } else { s.weather_place = Some(p).filter(|p| s.place.as_ref() != Some(p)) });
                    a.ensure_weather(true);
                });
            }),
            "pilih" => (self.chosen, self.stale) = (n as usize, true),
            "pakai" => self.accept(a),
            "di-sini" if !self.locating => {
                (self.locating, self.stale) = (true, true);
                self.found.clear();
                self.status = t("Membaca lokasi.");
                self.background(a, || Seen::Here(senses::location()));
            }
            "tutup" => self.close(),
            _ => {}
        }
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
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
                Pane::Down(x, y) if bar(y) && !self.board.hits_at(self.view(), x, y) => self.grab = Some((window::cursor(), self.at)),
                Pane::Move(..) if self.grab.is_some() => {
                    if let (Some((from, at)), now) = (self.grab, window::cursor()) {
                        self.at = (at.0 + now.0 - from.0, at.1 + now.1 - from.1);
                    }
                }
                Pane::Up(..) if self.grab.take().is_some() => {}
                pane => {
                    let (mut board, view) = (std::mem::take(&mut self.board), self.view());
                    a.board_input(&mut board, view, &layer, pane);
                    board.set_focus(Some(FIELD));
                    self.board = board;
                    if let Pane::Double(x, y) = pane {
                        let (list, (x, y)) = (Places::list(), (x as f32 / self.k, y as f32 / self.k));
                        let row = ((y - list.y + self.board.scrolled_to(LIST)) / ROW) as usize;
                        if list.has((x, y)) && row < self.found.len() {
                            (self.chosen, self.layer) = (row, Some(layer));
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
            (self.query, self.ask) = (a.field(FIELD).to_owned(), Some(now + PAUSE));
        }
        mine
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        let Ok(seen) = news.downcast::<Seen>() else { return };
        if self.layer.is_none() {
            return;
        }
        match *seen {
            Seen::Found(query, found) if query == self.query => {
                let short = query.trim().chars().count() < 2;
                self.status = match &found {
                    None => t("Tidak bisa mencari. Periksa koneksi internet."),
                    Some(all) if all.is_empty() && !short => t("Kota tidak ditemukan. Coba ejaan lain."),
                    _ => String::new(),
                };
                (self.found, self.chosen) = (found.unwrap_or_default(), 0);
                self.board.scroll_to(LIST, 0.0);
            }
            Seen::Found(..) => {}
            Seen::Here(Some(here)) => return self.finish(a, watch::place_at(here)),
            Seen::Here(None) => {
                self.locating = false;
                self.status = t("Lokasi tidak tersedia. Izinkan aplikasi desktop di Pengaturan Windows, Privasi, Lokasi, atau cari nama kota.");
            }
        }
        self.stale = true;
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.layer.is_none() {
            return;
        }
        if self.ask.take_if(|t| now >= *t).is_some() {
            let query = self.query.clone();
            self.background(a, move || {
                let found = if query.trim().chars().count() < 2 { Some(vec![]) } else { weather::cities(&query, code()) };
                Seen::Found(query, found)
            });
        }
        if self.stale || now - self.drawn > 265.0 {
            self.paint(a);
        }
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        let next = self.layer.as_ref().map(|_| if self.stale { now } else { self.drawn + 266.0 });
        [next, self.ask].into_iter().flatten().reduce(f64::min)
    }
    fn quit(&mut self, _a: &mut App) {
        self.layer = None;
    }
}

#[cfg(test)]
impl Places {
    /// Memilih kota contoh yang pertama.
    pub fn choose_sample(&mut self, a: &App) {
        self.found = Places::sample();
        self.accept(a);
    }
    fn sample() -> Vec<Place> {
        let city = |name: &str, region: &str| Place { name: name.into(), lat: -6.2, lon: 106.8, zone: "Asia/Jakarta".into(), elevation: 8.0, region: region.into() };
        vec![city("Jakarta", "Jakarta, Indonesia"), city("Jakarta Barat", "Jakarta, Indonesia"), city("Jakar", "Bumthang, Bhutan")]
    }
    pub fn photo(a: &mut App) -> Option<crate::gfx::Surface> {
        let mut out = None;
        a.pick_place(|_, _| {});
        a.set_field(FIELD, "jakar");
        a.with::<Places>(|p, a| {
            (p.found, p.k) = (Places::sample(), 1.5);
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
    use super::{super::trial, *};
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn mencari_lalu_memilih_kota() {
        trial("kota", |a| {
            let got: Rc<RefCell<Vec<Place>>> = Rc::default();
            let to = got.clone();
            a.pick_place(move |_, p| to.borrow_mut().push(p));
            a.with::<Places>(|p, a| {
                let id = p.layer.as_ref().unwrap().id();
                for c in "jakar".encode_utf16() {
                    p.layer(a, id, Pane::Char(c), 1000.0);
                }
                assert_eq!((p.query.as_str(), p.ask), ("jakar", Some(1000.0 + PAUSE)));
                p.heard(a, Box::new(Seen::Found("ja".into(), Some(Places::sample()))), 0.0);
                assert!(p.found.is_empty(), "jawaban untuk ketikan lama diabaikan");
                p.heard(a, Box::new(Seen::Found("jakar".into(), Some(vec![]))), 0.0);
                assert!(p.status.starts_with("Kota tidak ditemukan"));
                p.heard(a, Box::new(Seen::Found("jakar".into(), None)), 0.0);
                assert!(p.status.starts_with("Tidak bisa mencari"));
                p.heard(a, Box::new(Seen::Found("jakar".into(), Some(Places::sample()))), 0.0);
                p.layer(a, id, Pane::Key(VK_DOWN.0), 0.0);
                assert!(p.layer(a, id, Pane::Key(VK_RETURN.0), 0.0) && p.layer.is_none());
            });
            a.run_soon();
            assert_eq!(got.borrow()[0].name, "Jakarta Barat");
        });
    }

    #[test]
    fn kota_cuaca_mengikuti_kota_salat() {
        trial("kota-cuaca", |a| {
            let pick = |a: &mut App, what: &str, n: usize| {
                a.with::<Places>(|p, a| p.act(a, what, 0, 0.0));
                a.run_soon();
                a.with::<Places>(|p, a| {
                    (p.found, p.chosen) = (Places::sample(), n);
                    p.accept(a);
                });
                a.run_soon();
            };
            pick(a, "cuaca", 0);
            assert!(a.set.place.as_ref().is_some_and(|p| p.name == "Jakarta") && a.set.weather_place.is_none());
            pick(a, "cuaca", 2);
            assert!(a.set.weather_place.as_ref().is_some_and(|p| p.name == "Jakar"));
            pick(a, "cuaca", 0);
            assert!(a.set.weather_place.is_none(), "sama dengan kota salat");
            pick(a, "salat", 1);
            assert!(a.set.place.as_ref().is_some_and(|p| p.name == "Jakarta Barat"));
        });
    }
}
