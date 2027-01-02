//! Cari: aplikasi, berkas, hitungan, mata uang, halaman, dan pengaturan dari satu kolom.
use super::{Part, chat::Chat};
use crate::{
    Act, FieldId, Page,
    app::App,
    clock,
    core::{
        chat::{model, provider},
        search::{
            calculator,
            currency::{self, Rates},
            score,
        },
        shelf::name_of,
    },
    geom::{Rect, rect},
    lang::{code, f, t},
    options::{self, Rows, SECTIONS},
    ui::Ui,
    win::{
        apps::{self, Installed},
        files, http, icons, region,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    any::Any,
    sync::{Arc, mpsc::Sender},
};
use crate::win::keys::*;

pub const FIELD: FieldId = FieldId::Part("cari.teks");
const ROW: f32 = 44.0;
/// Paling banyak baris yang tampil, termasuk baris "di web".
const MOST: usize = 7;
/// Berkas baru dicari setelah ketikannya berhenti selama ini.
const PAUSE: f64 = 140.0;
/// Hasil yang tidak perlu dibandingkan kecocokannya selalu paling atas.
const FIRST: i32 = 2000;

#[derive(Clone, PartialEq, Debug)]
enum Run {
    Copy(String),
    Open(String),
    Page(Page),
    Section(&'static str),
    Ask(String),
    ReadText,
    Nothing,
}

#[derive(Clone, PartialEq, Debug)]
struct Found {
    title: String,
    detail: String,
    glyph: &'static str,
    /// Ikon asli aplikasi atau berkas menurut alamatnya; None berarti memakai `glyph`.
    icon: Option<String>,
    score: i32,
    run: Run,
}

/// Kurs yang tersimpan, dan kapan diambil.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    read: i64,
    rates: Rates,
}

struct NewRates(Option<Rates>);

#[derive(Default)]
pub struct Search {
    /// Yang sedang dicari, tanpa spasi di ujungnya.
    query: String,
    /// Nama penyedia dan model Tanya AI, bila kuncinya sudah diisi.
    asks: Option<(String, String)>,
    quick: Vec<Found>,
    files: Vec<Found>,
    shown: Vec<Found>,
    at: usize,
    apps: Option<Arc<Vec<Installed>>>,
    finder: Option<Sender<String>>,
    /// Kapan berkasnya mulai dicari.
    due: Option<f64>,
    saved: Option<Saved>,
    tried: i64,
    busy: bool,
    failed: bool,
    /// Banyaknya hasil yang pernah dibuka, supaya Menu Mulai tahu kapan harus menutup.
    pub ran: u32,
}

impl Search {
    pub fn empty(&self) -> bool {
        self.query.is_empty()
    }
    /// Baris hasilnya saja, tanpa kolom ketiknya; dipakai juga Menu Mulai. Mengembalikan tinggi semuanya.
    pub fn paint_list(&self, a: &App, ui: &mut Ui, r: Rect) -> f32 {
        for (i, found) in self.shown.iter().enumerate() {
            let row = rect(r.x, r.y + i as f32 * ROW, r.w, ROW);
            ui.row(row, i == self.at, Act::Part("cari", "buka", i as i64));
            let badge = rect(row.x + 14.0, row.y, 24.0, ROW);
            match &found.icon {
                Some(path) => {
                    if let Some(p) = icons::get(&a.link(), "cari", path, 48) {
                        ui.g.picture(&p, icons::inside(&p, badge.center(24.0, 24.0)), 0.0);
                    }
                }
                None => ui.glyph(found.glyph, rect(badge.x, badge.y + 3.0, 17.0, ROW - 6.0), 17.0, ui.th.fg),
            }
            let mut text = rect(badge.right() + 14.0, row.y, row.right() - badge.right() - 24.0, ROW);
            if i == self.at {
                let w = ui.g.width("Enter", ui.dim(12.0));
                ui.text("Enter", text.cut_right(w), ui.dim(12.0).right());
                text.cut_right(10.0);
            }
            ui.text(&found.title, rect(text.x, row.y + 4.0, text.w, 20.0), ui.plain(14.0));
            ui.text(&found.detail, rect(text.x, row.y + 23.0, text.w, 17.0), ui.dim(12.0));
        }
        self.shown.len() as f32 * ROW
    }
    fn update(&mut self, a: &mut App, now: f64) {
        self.query = a.field(FIELD).trim().to_owned();
        self.quick = if self.query.is_empty() { vec![] } else { self.look(a) };
        // Berkas dari ketikan sebelumnya hanya dipertahankan bila masih cocok, supaya Enter tidak membuka yang salah.
        let wanted = self.query.chars().count() >= 2 && a.set.search_files;
        let query = &self.query;
        self.files.retain(|f| wanted && score(&f.title, query) > 0);
        self.due = wanted.then_some(now + PAUSE);
        self.at = 0;
        self.arrange(None);
        a.refresh();
    }

    /// Menyusun barisnya. Yang sedang disorot tetap disorot walau berkas yang baru datang naik di atasnya, supaya Enter membuka yang dilihat.
    fn arrange(&mut self, keep: Option<Found>) {
        self.shown.clear();
        if self.query.is_empty() {
            return;
        }
        let quick = &self.quick;
        let mut all: Vec<Found> = quick.iter().chain(self.files.iter().filter(|f| quick.iter().all(|q| q.icon != f.icon))).cloned().collect();
        all.sort_by_key(|f| -f.score);
        let ask = self.asks.as_ref().filter(|_| self.query.contains(' ')).map(|(name, model)| {
            Found { title: f("Tanya {0}: \"{1}\"", &[name, &self.query]), detail: model.clone(), glyph: "\u{E8F2}", icon: None, score: 0, run: Run::Ask(self.query.clone()) }
        });
        // Baris tetap di akhir hasil: tanya AI bila kuncinya ada, lalu cari di web.
        all.truncate(MOST - 1 - usize::from(ask.is_some()));
        all.extend(ask);
        all.push(self.on_web());
        self.at = keep.and_then(|k| all.iter().position(|f| *f == k)).unwrap_or(self.at).min(all.len() - 1);
        self.shown = all;
    }

    /// Yang bisa dijawab saat itu juga, yang paling cocok lebih dulu.
    fn look(&mut self, a: &App) -> Vec<Found> {
        self.asks = a.part::<Chat>().filter(|c| c.ready(&a.set)).map(|_| (provider(a.set.chat_provider).name.to_string(), model(&a.set).name));
        let query = self.query.clone();
        let style = region::numbers();
        let found = |title: String, detail: String, glyph, score, run| Found { title, detail, glyph, icon: None, score, run };
        let mut all = vec![];
        if let Some(v) = calculator::evaluate(&query, code(), &style) {
            let text = calculator::format(v, &style);
            all.push(found(format!("= {text}"), t("Enter untuk menyalin"), "\u{E8EF}", FIRST, Run::Copy(text)));
        }
        all.extend(self.exchange(a, &query));
        let read = t("Salin teks dari layar");
        let fits = score(&read, &query);
        if fits > 150 {
            all.push(found(read, t("Tanpa internet"), "\u{E8D2}", fits, Run::ReadText));
        }
        for x in self.apps.iter().flat_map(|a| a.iter()) {
            let fits = score(&x.name, &query);
            if fits > 0 {
                all.push(Found { icon: Some(x.target.clone()), ..found(x.name.clone(), t("Aplikasi"), "\u{E71D}", fits + 20, Run::Open(x.target.clone())) });
            }
        }
        for (page, name, icon) in Page::NAV.into_iter().filter(|p| p.0 != Page::Search && a.has_page(p.0)) {
            let fits = score(&t(name), &query);
            if fits > 150 {
                all.push(found(t(name), t("Halaman KCG Notch"), icon, fits, Run::Page(page)));
            }
        }
        for s in SECTIONS.iter().filter(|s| options::filled(a, s.title)) {
            let fits = score(&t(s.title), &query);
            if fits > 150 {
                all.push(found(t(s.title), t("Pengaturan KCG Notch"), "\u{E713}", fits - 60, Run::Section(s.title)));
            }
        }
        all.sort_by_key(|f| -f.score);
        all.truncate(6);
        all
    }

    /// Konversi mata uang, atau keterangan selama kursnya diambil.
    fn exchange(&mut self, a: &App, query: &str) -> Option<Found> {
        let style = region::numbers();
        let ask = currency::parse(query, code(), &style).filter(|_| a.set.currency_online)?;
        self.ensure_rates(a);
        let row = |title: String, detail: String, run| Some(Found { title, detail, glyph: "\u{E8C7}", icon: None, score: FIRST, run });
        let rates = match &self.saved {
            Some(s) if !s.rates.per_dollar.is_empty() => &s.rates,
            _ if self.failed => return row(t("Kurs belum bisa diambil"), t("Periksa koneksi internet."), Run::Nothing),
            _ => return row(t("Mengambil kurs…"), "exchangerate-api.com".into(), Run::Nothing),
        };
        let home = if a.set.currency_home.is_empty() { region::currency() } else { a.set.currency_home.clone() };
        let from = if ask.from.is_empty() { home.clone() } else { ask.from };
        let to = if !ask.to.is_empty() {
            ask.to
        } else if from != home {
            home
        } else {
            if home == "USD" { "EUR" } else { "USD" }.to_owned()
        };
        let value = rates.convert(ask.amount, &from, &to).filter(|_| from != to)?;
        let text = currency::format(value, &to, &style);
        let day = region::date(rates.at + clock::offset(), "d MMM");
        row(format!("= {text}"), f("Kurs {0} dari exchangerate-api.com. Enter untuk menyalin", &[&day]), Run::Copy(text))
    }

    /// Kurs diambil hanya setelah pengguna mengetik konversi, dan dipakai selama setengah hari.
    fn ensure_rates(&mut self, a: &App) {
        let now = clock::unix_ms() / 1000;
        let saved = self.saved.get_or_insert_with(|| a.store().load("kurs.json"));
        let fresh = !saved.rates.per_dollar.is_empty() && now - saved.read < 12 * 3600;
        if self.busy || fresh || now - self.tried < 120 || cfg!(test) {
            return;
        }
        (self.busy, self.tried) = (true, now);
        let link = a.link();
        std::thread::spawn(move || link.send(crate::news::News::Part("cari", Box::new(NewRates(fetch())))));
    }

    fn on_web(&self) -> Found {
        Found { title: f("Cari \"{0}\" di web", &[&self.query]), detail: "google.com".into(), glyph: "\u{E774}", icon: None, score: 0, run: Run::Open(format!("https://www.google.com/search?q={}", http::escape(&self.query))) }
    }

    fn run(&mut self, a: &mut App, i: usize, now: f64) {
        let Some(found) = self.shown.get(i).cloned() else { return };
        self.ran += u32::from(found.run != Run::Nothing);
        if !matches!(found.run, Run::Page(_) | Run::Ask(_) | Run::Nothing) {
            a.leave_notch();
        }
        match found.run {
            Run::Copy(text) => drop(a.copy(&text)),
            Run::Open(target) => apps::open(&target, ""),
            Run::Page(p) => {
                self.closed(a, now);
                a.open_page(p, now);
            }
            Run::Section(title) => a.open_options(Some(title)),
            Run::ReadText => a.order(("tangkap", "teks", 0)),
            Run::Ask(question) => {
                self.closed(a, now);
                a.ask(&question);
            }
            Run::Nothing => {}
        }
    }
}

impl Part for Search {
    fn name(&self) -> &'static str {
        "cari"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Search)
    }
    fn height(&self, _a: &App) -> f32 {
        50.0 + 4.0 + 46.0 + if self.query.is_empty() { 48.0 } else { 8.0 + self.shown.len() as f32 * ROW } + 14.0
    }
    fn spare(&self, _a: &App) -> f32 {
        if self.query.is_empty() { 0.0 } else { 10.0 }
    }
    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        let field = rect(r.x + 24.0, r.y + 4.0, r.w - 48.0, 46.0);
        a.paint_field_sized(ui, field, FIELD, &t("Cari aplikasi, berkas, atau hitung sesuatu"), 17.0, 17.5);
        if self.query.is_empty() {
            let hint = t("Contoh: nama aplikasi, nama berkas, cuaca, 12.500 x 4, atau 15% dari 80rb.");
            return ui.text(&hint, rect(field.x + 14.0, field.bottom() + 14.0, field.w - 28.0, r.bottom() - field.bottom() - 14.0), ui.dim(13.0).wrap().top());
        }
        self.paint_list(a, ui, rect(field.x, field.bottom() + 8.0, field.w, r.bottom() - field.bottom() - 8.0));
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        if what == "buka" {
            self.run(a, n as usize, now);
        }
    }

    fn opened(&mut self, a: &mut App, now: f64) {
        self.apps = apps::latest(&a.link(), "cari");
        self.update(a, now);
    }
    fn selected(&mut self, a: &mut App, _now: f64) {
        a.focus_on(FIELD);
    }
    fn closed(&mut self, a: &mut App, now: f64) {
        a.set_field(FIELD, "");
        (self.apps, self.finder) = (None, None);
        self.files = vec![];
        self.update(a, now);
    }
    fn edited(&mut self, a: &mut App, _field: FieldId, now: f64) {
        if let Some((end, _)) = a.field(FIELD).char_indices().nth(200) {
            let text = a.field(FIELD)[..end].to_owned();
            a.set_field(FIELD, &text);
        }
        self.update(a, now);
    }
    fn submit(&mut self, a: &mut App, _field: FieldId, now: f64) {
        self.run(a, self.at, now);
    }
    fn key(&mut self, a: &mut App, _field: FieldId, key: u16, now: f64) -> bool {
        let n = self.shown.len();
        match VIRTUAL_KEY(key) {
            VK_ESCAPE if !a.field(FIELD).is_empty() => {
                a.set_field(FIELD, "");
                self.update(a, now);
            }
            VK_DOWN if n > 0 => self.at = (self.at + 1) % n,
            VK_UP if n > 0 => self.at = (self.at + n - 1) % n,
            _ => return false,
        }
        true
    }

    fn step(&mut self, a: &mut App, now: f64) {
        if self.due.is_some_and(|d| now >= d) {
            self.due = None;
            if !cfg!(test) {
                let finder = self.finder.get_or_insert_with(|| files::start(a.link(), "cari", 8));
                let _ = finder.send(self.query.clone());
            }
        }
    }
    fn wake(&self, _a: &App, _now: f64) -> Option<f64> {
        self.due
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let news = match news.downcast::<files::Found>() {
            // Sudah mengetik yang lain.
            Ok(f) if f.0 != self.query => return,
            Ok(f) => {
                let keep = self.shown.get(self.at).cloned();
                self.files = f.1.into_iter().filter(|p| !p.to_lowercase().ends_with(".lnk")).map(|p| file(p, &self.query)).collect();
                return self.arrange(keep);
            }
            Err(news) => news,
        };
        if news.is::<apps::Changed>() {
            self.apps = apps::latest(&a.link(), "cari");
        } else if let Ok(rates) = news.downcast::<NewRates>() {
            (self.busy, self.failed) = (false, rates.0.is_none());
            if let Some(rates) = rates.0 {
                let saved = Saved { read: clock::unix_ms() / 1000, rates };
                a.store().save("kurs.json", &saved);
                self.saved = Some(saved);
            }
        } else {
            return;
        }
        // Kurs atau aplikasi yang baru tiba langsung menggantikan baris yang menunggunya.
        if !self.query.is_empty() {
            self.update(a, now);
        }
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Tangkapan dan pencarian"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Pencarian");
        r.toggle("Sertakan nama berkas", s.search_files, |s, v| s.search_files = v);
        r.note("Memakai indeks pencarian Windows di komputer ini. Teks yang dicari hanya dikirim ke internet bila Anda memilih baris \"di web\".");
        r.toggle("Konversi mata uang", s.currency_online, |s, v| s.currency_online = v);
        let mut codes = vec!["IDR", "USD", "EUR", "MYR", "SGD", "SAR", "GBP", "JPY", "AUD", "RUB"];
        if !s.currency_home.is_empty() && !codes.contains(&s.currency_home.as_str()) {
            codes.push(&s.currency_home);
        }
        let all: Vec<(&str, String)> = [("Menurut wilayah Windows", String::new())].into_iter().chain(codes.into_iter().map(|c| (c, c.to_owned()))).collect();
        r.choice("Mata uang saya", &all, s.currency_home.clone(), |s, v| s.currency_home = v);
        r.note("Ketik misalnya 100 usd, atau 50rb ke ringgit. Kurs harian diambil dari exchangerate-api.com; angka yang Anda ketik tidak ikut dikirim.");
    }
}

/// Hanya daftar kursnya yang diminta; yang diketik pengguna tidak ikut dikirim.
fn fetch() -> Option<Rates> {
    http::get("open.er-api.com", "/v6/latest/USD").ok().filter(|r| r.0 == 200).and_then(|r| Rates::read(&r.1))
}

fn file(path: String, query: &str) -> Found {
    let name = name_of(&path).to_owned();
    let folder = match path[..path.len() - name.len()].trim_end_matches(['\\', '/']) {
        "" if path.starts_with('/') => "/",
        folder => folder,
    };
    // "C:" saja berarti folder lain, jadi garis miringnya dikembalikan.
    let folder = if folder.ends_with(':') { format!("{folder}\\") } else { folder.to_owned() };
    Found { score: (score(&name, query) - 40).max(100), title: name, detail: folder, glyph: "\u{E8A5}", icon: Some(path.clone()), run: Run::Open(path) }
}

#[cfg(test)]
impl Search {
    /// Aplikasi, berkas, dan kurs karangan.
    pub fn sample(&mut self, a: &mut App, text: &str) {
        apps::sample(&["Kalkulator", "Kalender", "Kamera", "Catatan Kaki", "Musik Santai", "Peramban", "Toko Kalung"]);
        self.saved = Some(Saved { read: clock::unix_ms() / 1000, rates: Rates::read(br#"{"base_code":"USD","time_last_update_unix":1798761600,"rates":{"USD":1,"IDR":16250,"MYR":4.05,"EUR":0.86}}"#).unwrap() });
        self.apps = apps::latest(&a.link(), "cari");
        a.set_field(FIELD, text);
        self.update(a, 0.0);
        self.due = None;
        if text == "kal" {
            self.files = [r"D:\Kerja\Kalender proyek.xlsx", r"D:\Foto\Liburan\kaldera.jpg"].map(|p| file(p.into(), text)).into();
            self.arrange(None);
        }
        for path in self.shown.iter().filter_map(|f| f.icon.as_ref()) {
            icons::sample(path, 48);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(title: &str, score: i32) -> Found {
        Found { title: title.into(), detail: String::new(), glyph: "", icon: Some(title.into()), score, run: Run::Nothing }
    }

    #[test]
    fn yang_disorot_tetap_disorot_saat_berkas_datang() {
        let mut s = Search { query: "lap".into(), quick: vec![found("Lapor", 800), found("Lapangan", 700)], ..Default::default() };
        s.arrange(None);
        assert_eq!(s.shown.iter().map(|f| f.title.as_str()).collect::<Vec<_>>(), ["Lapor", "Lapangan", "Cari \"lap\" di web"]);
        s.at = 1;
        s.files = vec![found("Lap.txt", 900), found("Lapor", 100)];
        s.arrange(s.shown.get(1).cloned());
        assert_eq!((s.shown.len(), s.at, s.shown[s.at].title.as_str()), (4, 2, "Lapangan"), "yang sama tidak tampil dua kali");
        s.files = (0..20).map(|i| found(&format!("berkas {i}"), 500)).collect();
        s.arrange(None);
        assert_eq!((s.shown.len(), s.shown[6].glyph), (MOST, "\u{E774}"), "baris web selalu ada di akhir");
    }

    #[test]
    fn baris_tanya_muncul_bila_kuncinya_ada() {
        let mut s = Search { query: "ibu kota peru".into(), asks: Some(("Gemini".into(), "Gemini Flash".into())), quick: (0..9).map(|i| found(&format!("hasil {i}"), 500 - i)).collect(), ..Default::default() };
        s.arrange(None);
        assert_eq!((s.shown.len(), s.shown[5].title.as_str(), &s.shown[5].run), (MOST, "Tanya Gemini: \"ibu kota peru\"", &Run::Ask("ibu kota peru".into())));
        s.query = "peru".into();
        s.arrange(None);
        assert!(s.shown.len() == MOST && s.shown.iter().all(|f| !matches!(f.run, Run::Ask(_))), "satu kata bukan pertanyaan");
    }

    fn typed(a: &mut App, text: &str, now: f64) -> Vec<String> {
        a.set_field(FIELD, text);
        a.with::<Search>(|s, a| s.edited(a, FIELD, now));
        a.part::<Search>().unwrap().shown.iter().map(|f| f.title.clone()).collect()
    }

    #[test]
    fn mengetik_lalu_memilih_dengan_papan_ketik() {
        super::super::trial("cari", |a| {
            a.with::<Search>(|s, a| s.sample(a, ""));
            // Aplikasi, lalu halaman dan bagian Pengaturan yang namanya sama.
            assert_eq!(typed(a, " kal ", 1000.0), ["Kalender", "Kalkulator", "Kalender", "Kalender", "Toko Kalung", "Cari \"kal\" di web"]);
            a.with::<Search>(|s, a| {
                assert_eq!(s.wake(a, 0.0), Some(1000.0 + PAUSE), "berkas menunggu ketikannya berhenti");
                assert!(s.key(a, FIELD, VK_UP.0, 0.0) && s.at == 5 && s.key(a, FIELD, VK_DOWN.0, 0.0) && s.at == 0, "berputar di kedua ujung");
                assert!(s.key(a, FIELD, VK_ESCAPE.0, 0.0) && s.shown.is_empty() && a.field(FIELD).is_empty());
                assert!(!s.key(a, FIELD, VK_ESCAPE.0, 0.0), "Esc berikutnya menutup notch");
            });
            a.set.search_files = false;
            typed(a, "kal", 0.0);
            assert_eq!(a.part::<Search>().unwrap().due, None);
            assert_eq!(typed(a, "waktu", 0.0)[..2], ["Waktu", "Waktu"], "halamannya, lalu bagian Pengaturannya");
            a.with::<Search>(|s, a| s.submit(a, FIELD, 5.0));
            assert!(a.is_open(Page::Timer) && a.field(FIELD).is_empty());
        });
    }

    #[test]
    fn hitungan_dan_kurs() {
        super::super::trial("kurs", |a| {
            a.set.currency_home = "IDR".into();
            assert_eq!(typed(a, "15% dari 80rb", 0.0)[0], "= 12.000");
            assert_eq!(typed(a, "100 usd", 0.0)[0], "Mengambil kurs…");
            let hear = |a: &mut App, r| a.with::<Search>(|s, a| s.heard(a, Box::new(NewRates(r)), 0.0));
            hear(a, None);
            assert_eq!(a.part::<Search>().unwrap().shown[0].title, "Kurs belum bisa diambil");
            hear(a, Rates::read(br#"{"base_code":"USD","time_last_update_unix":1798761600,"rates":{"USD":1,"IDR":16250,"MYR":4}}"#));
            assert_eq!(a.part::<Search>().unwrap().shown[0].title, "= 1.625.000 IDR");
            assert!(!a.store().load::<Saved>("kurs.json").rates.per_dollar.is_empty(), "dipakai lagi setelah KCG Notch dibuka ulang");
            assert!(typed(a, "50rb ke ringgit", 0.0)[0].ends_with("MYR"));
            a.set.currency_online = false;
            assert_eq!(typed(a, "100 usd", 0.0), ["Cari \"100 usd\" di web"]);
        });
    }

    #[test]
    #[ignore = "butuh internet"]
    fn kurs_sungguhan() {
        let rates = fetch().unwrap();
        assert!(rates.per_dollar["IDR"].parse::<f64>().unwrap() > 1000.0 && clock::unix_ms() / 1000 - rates.at < 3 * clock::DAY);
    }

    #[test]
    fn berkas_menjadi_baris() {
        let f = file(r"D:\Kerja\Laporan akhir.docx".into(), "laporan");
        assert_eq!((f.title.as_str(), f.detail.as_str(), f.score), ("Laporan akhir.docx", r"D:\Kerja", 849));
        assert_eq!(file(r"C:\a.txt".into(), "zzz").detail, r"C:\");
    }
}
