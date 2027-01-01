//! Jendela "Pilih kota": mencari nama kota di Open-Meteo, atau memakai lokasi perangkat ini.
//! Dibuka lewat `App::pick_place`; pilihannya diserahkan ke penutup yang diberikan, dan tidak ada apa-apa bila dibatalkan.
use super::{
    Part,
    fluent::{self, BUTTON, Fluent, Plan, Sheet, Told, word},
    watch,
};
use crate::{
    Act, FieldId,
    app::App,
    core::weather,
    geom::{Rect, rect},
    lang::{code, t},
    news::News,
    settings::Place,
    ui::Ui,
    win::{senses, window::Pane},
};
use std::any::Any;

type Then = Box<dyn FnOnce(&mut App, Place)>;

/// Ukuran isi jendelanya, ukuran terkecil seluruh jendelanya, dan tinggi baris daftarnya.
const SIZE: (f32, f32) = (424.0, 441.0);
const LEAST: (u16, u16) = (340, 320);
const ROW: f32 = 30.0 + (12.0 + 12.5) * 1.33;
/// Dicari setelah ketikannya berhenti selama ini.
const PAUSE: f64 = 350.0;
const FIELD: FieldId = FieldId::Part("kota.cari");
const HINT: &str = "Ketik nama kota. Pencarian memakai open-meteo.com.";

pub struct Places {
    sheet: Sheet,
    then: Option<Then>,
    query: String,
    ask: Option<f64>,
    found: Vec<Place>,
    status: String,
    locating: bool,
}
impl Default for Places {
    fn default() -> Self {
        Places { sheet: Sheet::new(FIELD, ROW), then: None, query: String::new(), ask: None, found: vec![], status: String::new(), locating: false }
    }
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
        self.then = Some(then);
        if self.sheet.open(a, &t("Pilih kota"), SIZE, LEAST) {
            self.paint(a);
            self.sheet.front();
        }
    }
    fn finish(&mut self, a: &App, place: Place) {
        let then = self.then.take();
        *self = Places::default();
        a.soon(move |a| {
            if let Some(then) = then {
                then(a, place);
            }
        });
    }
    fn accept(&mut self, a: &App) {
        if let Some(p) = self.found.get(self.sheet.list.chosen).cloned() {
            self.finish(a, p);
        }
    }
    fn show(&mut self, found: Vec<Place>) {
        self.sheet.list.reset(found.len());
        self.found = found;
    }

    fn hint(&self, a: &App) -> crate::gfx::Txt {
        word(12.5, self.sheet.look(a).ink().fade(0.72)).wrap().top()
    }
    /// Petunjuknya turun baris bila jendelanya sempit.
    fn plan(&self, a: &App) -> Plan {
        let room = self.sheet.plan(0.0).hint.w;
        self.sheet.plan(a.gfx().measure(&t(HINT), self.hint(a), room).1)
    }
    fn draw(&self, a: &App, ui: &mut Ui) {
        let (g, look, p) = (ui.g, self.sheet.look(a), self.plan(a));
        look.field(a, ui, p.search, FIELD, act("kosongkan", 0));
        ui.text(&t(HINT), p.hint, self.hint(a));
        let row = |ui: &mut Ui, i: usize, b: Rect| {
            let (place, name, region) = (&self.found[i], word(12.0, look.ink()).bold(), word(12.5, look.ink().fade(0.72)));
            ui.text(&place.name, rect(b.x + 13.0, b.y + 15.0, b.w - 26.0, name.tall()), name);
            ui.text(&place.region, rect(b.x + 13.0, b.y + 15.0 + name.tall(), b.w - 26.0, region.tall()), region);
        };
        self.sheet.list.draw(ui, &look, p.list, ROW, |i| act("pilih", i), row);
        if self.found.is_empty() {
            let wide = p.list.w.min(300.0);
            ui.text(&self.status, rect(p.list.cx() - wide / 2.0, p.list.y, wide, p.list.h), word(12.0, look.ink().fade(0.72)).wrap().center());
        }
        let (here, label) = (t("Lokasi perangkat ini"), t("Pakai kota ini"));
        look.button(ui, rect(p.search.x, p.foot, Fluent::button_width(g, &here), BUTTON), &here, act("di-sini", 0), !self.locating, false);
        let w = Fluent::button_width(g, &label);
        look.button(ui, rect(p.search.right() - w, p.foot, w, BUTTON), &label, act("pakai", 0), !self.found.is_empty(), true);
    }
    fn paint(&mut self, a: &mut App) {
        fluent::paint(a, self, |p| &mut p.sheet, Places::draw);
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
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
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
            "pilih" => (self.sheet.list.chosen, self.sheet.stale) = (n as usize, true),
            "kosongkan" => {
                a.set_field(FIELD, "");
                (self.query, self.ask, self.sheet.stale) = (String::new(), Some(now + PAUSE), true);
            }
            "pakai" => self.accept(a),
            "di-sini" if !self.locating => {
                (self.locating, self.sheet.stale) = (true, true);
                self.show(vec![]);
                self.status = t("Membaca lokasi.");
                self.background(a, || Seen::Here(senses::location()));
            }
            _ => {}
        }
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        if self.sheet.id() != Some(id) {
            return false;
        }
        let list = self.plan(a).list;
        match self.sheet.input(a, pane, list) {
            Told::Close => *self = Places::default(),
            Told::Accept => self.accept(a),
            Told::Nothing => {}
        }
        if self.sheet.is_open() && a.field(FIELD) != self.query {
            (self.query, self.ask) = (a.field(FIELD).to_owned(), Some(now + PAUSE));
        }
        true
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        let Ok(seen) = news.downcast::<Seen>() else { return };
        if !self.sheet.is_open() {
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
                self.show(found.unwrap_or_default());
            }
            Seen::Found(..) => {}
            Seen::Here(Some(here)) => return self.finish(a, watch::place_at(here)),
            Seen::Here(None) => {
                self.locating = false;
                self.status = t("Lokasi tidak tersedia. Izinkan aplikasi desktop di Pengaturan Windows, Privasi, Lokasi, atau cari nama kota.");
            }
        }
        self.sheet.stale = true;
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if !self.sheet.is_open() {
            return;
        }
        if self.ask.take_if(|t| now >= *t).is_some() {
            let query = self.query.clone();
            self.background(a, move || {
                let found = if query.trim().chars().count() < 2 { Some(vec![]) } else { weather::cities(&query, code()) };
                Seen::Found(query, found)
            });
        }
        if self.sheet.due(now) {
            self.paint(a);
        }
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        [self.sheet.wake(now), self.ask].into_iter().flatten().reduce(f64::min)
    }
    fn display(&mut self, a: &mut App, _now: f64) {
        self.sheet.dress(a);
    }
    fn quit(&mut self, _a: &mut App) {
        self.sheet.close();
    }
}

#[cfg(test)]
impl Places {
    /// Memilih kota contoh yang pertama.
    pub fn choose_sample(&mut self, a: &App) {
        self.show(Places::sample());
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
            p.show(Places::sample());
            out = fluent::photo(a, p, |p| &mut p.sheet, 1.5, Places::draw);
            *p = Places::default();
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{super::trial, *};
    use std::{cell::RefCell, rc::Rc};
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_RETURN};

    #[test]
    fn mencari_lalu_memilih_kota() {
        trial("kota", |a| {
            let got: Rc<RefCell<Vec<Place>>> = Rc::default();
            let to = got.clone();
            a.pick_place(move |_, p| to.borrow_mut().push(p));
            a.with::<Places>(|p, a| {
                let id = p.sheet.id().unwrap();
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
                assert!(p.layer(a, id, Pane::Key(VK_RETURN.0), 0.0) && !p.sheet.is_open());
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
                    p.show(Places::sample());
                    p.sheet.list.chosen = n;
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
