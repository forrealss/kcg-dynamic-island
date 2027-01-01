//! Memilih aplikasi terpasang, berkas, folder, atau alamat web sebagai pintasan.
//! Dibuka lewat `App::pick_app`; pilihannya diserahkan ke penutup yang diberikan, dan tidak ada apa-apa bila dibatalkan.
use super::{
    Part,
    fluent::{self, BUTTON, Fluent, Plan, Sheet, Told, word},
};
use crate::{
    Act, FieldId,
    app::App,
    core::shelf,
    geom::{Rect, rect},
    lang::{f, t},
    settings::{Shortcut, is_web},
    ui::Ui,
    win::{
        apps::{self, Installed},
        icons, shell,
        window::Pane,
    },
};
use std::{any::Any, sync::Arc};
use windows::Win32::Foundation::HWND;

type Then = Box<dyn FnOnce(&mut App, Shortcut)>;

/// Ukuran isi jendelanya, ukuran terkecil seluruh jendelanya, dan tinggi baris daftarnya.
const SIZE: (f32, f32) = (444.0, 541.0);
const LEAST: (u16, u16) = (360, 380);
const ROW: f32 = 54.0;
const FIELD: FieldId = FieldId::Part("pemilih.cari");

pub struct Picker {
    sheet: Sheet,
    then: Option<Then>,
    apps: Option<Arc<Vec<Installed>>>,
    /// Nama dan alamat yang cocok.
    shown: Vec<(String, String)>,
    query: String,
}
impl Default for Picker {
    fn default() -> Self {
        Picker { sheet: Sheet::new(FIELD, ROW), then: None, apps: None, shown: vec![], query: String::new() }
    }
}

impl App {
    /// Membuka pemilihnya; `then` menerima pilihannya.
    pub fn pick_app(&mut self, then: impl FnOnce(&mut App, Shortcut) + 'static) {
        let then: Then = Box::new(then);
        self.with::<Picker>(|p, a| p.open(a, then));
    }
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
        if !self.sheet.open(a, &t("Tambah pintasan"), SIZE, LEAST) {
            return;
        }
        self.query.clear();
        self.apps = apps::latest(&a.link(), "pemilih");
        self.filter();
        self.paint(a);
        self.sheet.front();
    }
    fn finish(&mut self, a: &App, item: Shortcut) {
        let then = self.then.take();
        *self = Picker::default();
        a.soon(move |a| {
            if let Some(then) = then {
                then(a, item);
            }
        });
    }
    fn accept(&mut self, a: &App) {
        let Some((name, target)) = self.shown.get(self.sheet.list.chosen).cloned() else { return };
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
        self.sheet.list.reset(self.shown.len());
        self.sheet.stale = true;
    }

    fn plan(&self) -> Plan {
        self.sheet.plan(12.5 * 1.33)
    }
    fn draw(&self, a: &App, ui: &mut Ui) {
        let (g, look, p) = (ui.g, self.sheet.look(a), self.plan());
        look.field(a, ui, p.search, FIELD, act("kosongkan", 0));
        ui.text(&t("Cari aplikasi atau ketik alamat web"), p.hint, word(12.5, look.ink().fade(0.72)).top());

        let row = |ui: &mut Ui, i: usize, b: Rect| {
            let (name, target) = &self.shown[i];
            let at = rect(b.x + 13.0, b.y + 16.0, 22.0, 22.0);
            if is_web(target) {
                ui.glyph("\u{E774}", at, 18.0, look.ink());
            } else if let Some(p) = icons::get(&a.link(), "pemilih", target, 48) {
                g.picture(&p, icons::inside(&p, at), 0.0);
            }
            ui.text(name, rect(b.x + 47.0, b.y, b.w - 47.0, b.h), word(12.0, look.ink()));
        };
        self.sheet.list.draw(ui, &look, p.list, ROW, |i| act("pilih", i), row);
        if self.shown.is_empty() {
            let text = t(if self.apps.as_ref().is_some_and(|a| !a.is_empty()) { "Tidak ada aplikasi yang cocok." } else { "Membaca daftar aplikasi." });
            ui.text(&text, p.list, word(12.0, look.ink().fade(0.72)).center());
        }

        let (file, folder, add) = (t("Pilih berkas"), t("Pilih folder"), t("Tambah"));
        let first = rect(p.search.x, p.foot, Fluent::button_width(g, &file), BUTTON);
        look.button(ui, first, &file, act("berkas", 0), true, false);
        look.button(ui, rect(first.right() + 8.0, p.foot, Fluent::button_width(g, &folder), BUTTON), &folder, act("folder", 0), true, false);
        let w = Fluent::button_width(g, &add).max(96.0);
        look.button(ui, rect(p.search.right() - w, p.foot, w, BUTTON), &add, act("tambah", 0), !self.shown.is_empty(), true);
    }
    fn paint(&mut self, a: &mut App) {
        fluent::paint(a, self, |p| &mut p.sheet, Picker::draw);
    }
    /// Memilih dari dialog Windows di thread lain, supaya Dock dan notch tetap bergerak.
    fn browse(&self, a: &App, folder: bool) {
        let owner = self.sheet.id().unwrap_or(0);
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
            "pilih" => (self.sheet.list.chosen, self.sheet.stale) = (n as usize, true),
            "kosongkan" => {
                a.set_field(FIELD, "");
                self.query.clear();
                self.filter();
            }
            "tambah" => self.accept(a),
            "berkas" => self.browse(a, false),
            "folder" => self.browse(a, true),
            // Pintasan baru untuk halaman Beranda.
            "beranda" => a.soon(|a| a.pick_app(|a, item| a.change(|s| s.shortcuts.push(item)))),
            _ => {}
        }
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, _now: f64) -> bool {
        if self.sheet.id() != Some(id) {
            return false;
        }
        let list = self.plan().list;
        match self.sheet.input(a, pane, list) {
            Told::Close => *self = Picker::default(),
            Told::Accept => self.accept(a),
            Told::Nothing => {}
        }
        if self.sheet.is_open() && a.field(FIELD) != self.query {
            self.query = a.field(FIELD).to_owned();
            self.filter();
        }
        true
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if !self.sheet.is_open() {
            return;
        }
        if news.is::<apps::Changed>() {
            self.apps = apps::latest(&a.link(), "pemilih");
            self.filter();
        }
        self.sheet.stale |= news.is::<icons::Ready>();
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.sheet.due(now) {
            self.paint(a);
        }
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        self.sheet.wake(now)
    }
    fn display(&mut self, a: &mut App, _now: f64) {
        self.sheet.dress(a);
    }
    fn quit(&mut self, _a: &mut App) {
        self.sheet.close();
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
            (p.apps, p.query) = (Some(Picker::sample()), query.into());
            p.filter();
            out = fluent::photo(a, p, |p| &mut p.sheet, 1.5, Picker::draw);
            *p = Picker::default();
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_RETURN};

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
                let id = p.sheet.id().unwrap();
                a.set_field(FIELD, query);
                for _ in 0..down {
                    p.layer(a, id, Pane::Key(VK_DOWN.0), 0.0);
                }
                assert!(p.layer(a, id, Pane::Key(VK_RETURN.0), 0.0));
                // Daftar kosong: Enter tidak memilih apa pun, dan jendelanya tetap terbuka sampai ditutup.
                assert_eq!(p.layer(a, id, Pane::Close, 0.0), query == "tidak ada");
                assert!(!p.sheet.is_open());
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

    #[test]
    fn baris_dipilih_dengan_klik_ganda_dan_kolomnya_dikosongkan() {
        super::super::trial("pemilih-klik", |a| {
            let got: Rc<RefCell<Vec<Shortcut>>> = Rc::default();
            let to = got.clone();
            a.pick_app(move |_, item| to.borrow_mut().push(item));
            a.with::<Picker>(|p, a| {
                p.apps = Some(Picker::sample());
                p.filter();
                p.paint(a);
                let (id, plan) = (p.sheet.id().unwrap(), p.plan());
                let at = |x: f32, y: f32| (x.round() as i32, y.round() as i32);
                for c in "ka".encode_utf16() {
                    p.layer(a, id, Pane::Char(c), 0.0);
                }
                assert_eq!((p.shown.len(), p.query.as_str()), (3, "ka"));
                p.paint(a);
                let clear = at(plan.search.right() - 19.0, plan.search.cy());
                p.layer(a, id, Pane::Down(clear.0, clear.1), 0.0);
                p.layer(a, id, Pane::Up(clear.0, clear.1), 0.0);
            });
            a.run_soon();
            a.with::<Picker>(|p, a| {
                assert_eq!((p.shown.len(), p.query.as_str(), a.field(FIELD)), (12, "", ""));
                let (id, plan) = (p.sheet.id().unwrap(), p.plan());
                let at = |x: f32, y: f32| (x.round() as i32, y.round() as i32);
                // Digulir satu putaran, lalu baris kedua yang terlihat diklik ganda.
                p.layer(a, id, Pane::Wheel(-1.0), 0.0);
                let second = at(plan.list.x + 60.0, plan.list.y + ROW * 1.5);
                assert!(p.layer(a, id, Pane::Double(second.0, second.1), 0.0) && !p.sheet.is_open());
            });
            a.run_soon();
            assert_eq!(got.borrow()[0].name, "Kalkulator");
        });
    }
}
