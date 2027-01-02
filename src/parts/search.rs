//! Cari: aplikasi, berkas, hitungan, mata uang, halaman, dan pengaturan dari satu kolom di notch.
use super::{
    Part,
    find::{Found, Run, ask_row, web_row},
};
use crate::{
    Act, FieldId, Page,
    app::App,
    core::search::score,
    geom::{Rect, rect},
    lang::t,
    options::Rows,
    ui::Ui,
    win::{
        apps::{self, Installed},
        files, icons,
    },
};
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
}

impl Search {
    /// Baris hasilnya saja, tanpa kolom ketiknya.
    fn paint_list(&self, a: &App, ui: &mut Ui, r: Rect) {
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
    }
    /// Kurs atau daftar aplikasinya baru tiba.
    pub fn again(&mut self, a: &mut App, now: f64) {
        if !self.query.is_empty() {
            self.update(a, now);
        }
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
        let ask = ask_row(&self.query, self.asks.as_ref());
        // Baris tetap di akhir hasil: tanya AI bila kuncinya ada, lalu cari di web.
        all.truncate(MOST - 1 - usize::from(ask.is_some()));
        all.extend(ask);
        all.push(web_row(&self.query));
        self.at = keep.and_then(|k| all.iter().position(|f| *f == k)).unwrap_or(self.at).min(all.len() - 1);
        self.shown = all;
    }

    /// Yang bisa dijawab saat itu juga, yang paling cocok lebih dulu.
    fn look(&mut self, a: &mut App) -> Vec<Found> {
        self.asks = a.asks();
        let mut all = a.find(&self.query, self.apps.as_deref().map_or(&[], |x| x));
        all.sort_by_key(|f| -f.score);
        all.truncate(6);
        all
    }

    fn run(&mut self, a: &mut App, i: usize, now: f64) {
        let Some(found) = self.shown.get(i).cloned() else { return };
        match found.run {
            Run::Nothing => return,
            // Hasilnya dibuka di notch, jadi notch tidak ditutup dulu.
            Run::Page(_) | Run::Ask(_) => self.closed(a, now),
            _ => a.leave_notch(),
        }
        a.carry_out(&found, now);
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
            Ok(f) if f.query != self.query => return,
            Ok(f) => {
                let keep = self.shown.get(self.at).cloned();
                self.files = f.all.into_iter().filter(|p| !p.0.to_lowercase().ends_with(".lnk")).map(|(p, folder)| Found::file(p, folder, &self.query)).collect();
                return self.arrange(keep);
            }
            Err(news) => news,
        };
        if news.is::<apps::Changed>() {
            self.apps = apps::latest(&a.link(), "cari");
            self.again(a, now);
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

#[cfg(test)]
use super::find::Finder;
#[cfg(test)]
impl Search {
    /// Aplikasi, berkas, dan kurs karangan.
    pub fn sample(&mut self, a: &mut App, text: &str) {
        apps::sample(&["Kalkulator", "Kalender", "Kamera", "Catatan Kaki", "Musik Santai", "Peramban", "Toko Kalung"]);
        a.with::<Finder>(|f, _| f.sample());
        self.apps = apps::latest(&a.link(), "cari");
        a.set_field(FIELD, text);
        self.update(a, 0.0);
        self.due = None;
        if text == "kal" {
            self.files = [r"D:\Kerja\Kalender proyek.xlsx", r"D:\Foto\Liburan\kaldera.jpg"].map(|p| Found::file(p.into(), false, text)).into();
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
        Found { title: title.into(), icon: Some(title.into()), score, run: Run::Nothing, ..web_row("") }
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
            let hear = |a: &mut App, r: Option<&[u8]>| {
                a.with::<Finder>(|f, a| f.receive(a, r));
                a.run_soon();
            };
            hear(a, None);
            assert_eq!(a.part::<Search>().unwrap().shown[0].title, "Kurs belum bisa diambil");
            hear(a, Some(br#"{"base_code":"USD","time_last_update_unix":1798761600,"rates":{"USD":1,"IDR":16250,"MYR":4}}"#));
            assert_eq!(a.part::<Search>().unwrap().shown[0].title, "= 1.625.000 IDR");
            assert!(!a.store().load::<crate::parts::find::Saved>("kurs.json").rates.per_dollar.is_empty(), "dipakai lagi setelah KCG Notch dibuka ulang");
            assert!(typed(a, "50rb ke ringgit", 0.0)[0].ends_with("MYR"));
            a.set.currency_online = false;
            assert_eq!(typed(a, "100 usd", 0.0), ["Cari \"100 usd\" di web"]);
        });
    }
}
