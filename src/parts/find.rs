//! Yang bisa ditemukan dari sebuah kolom cari: aplikasi, berkas, hitungan, mata uang, halaman, pengaturan, dan perintah singkat.
//! Dipakai bersama halaman Cari di notch dan Spotlight.
use super::{Part, chat::Chat, reminders, search::Search, spotlight::Spotlight};
use crate::{
    Page,
    app::{App, Hud},
    clock,
    core::{
        chat::{model, provider},
        culture,
        docking::KnownApp,
        quick::{self, QuickReminder, QuickTask},
        reminders::Reminder,
        search::{
            address, calculator,
            command::{self, Order},
            currency::{self, Rates},
            groups::Kind,
            pages, score,
        },
        shelf::name_of,
        start, tasks,
    },
    lang::{code, f, t},
    news::News,
    options::{self, SECTIONS},
    win::{
        apps::{self, Installed},
        http, region,
    },
};
use serde::{Deserialize, Serialize};
use std::{any::Any, path::Path};

/// Hasil yang tidak perlu dibandingkan kecocokannya selalu paling atas.
const FIRST: i32 = 2000;
/// Alamat yang diketik langsung, lalu perintah singkat.
const DIRECT: i32 = 1500;
const ORDERED: i32 = 700;

/// Yang terjadi saat sebuah hasil dipilih.
#[derive(Clone, PartialEq, Debug)]
pub enum Run {
    Copy(String),
    Open(String),
    Page(Page),
    Section(&'static str),
    Ask(String),
    ReadText,
    /// Menyimpan sesuatu, lalu mengabarkannya dengan kalimat ini.
    Keep(Deed, &'static str),
    /// Hanya keterangan: belum ada yang bisa dijalankan.
    Nothing,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Deed {
    /// Lamanya dalam milidetik.
    Timer(i64),
    Note(String),
    Remind(QuickReminder),
    Task(QuickTask),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub title: String,
    pub detail: String,
    pub glyph: &'static str,
    /// Ikon asli aplikasi atau berkas menurut alamatnya; None berarti memakai `glyph`.
    pub icon: Option<String>,
    pub score: i32,
    pub run: Run,
    pub kind: Kind,
    /// Aplikasi yang diwakili hasil ini.
    pub app: Option<KnownApp>,
    /// Alamat berkas, folder, atau program yang bisa ditunjukkan di File Explorer; kosong bila tidak ada.
    pub file: String,
}

impl Found {
    fn new(kind: Kind, title: String, detail: String, glyph: &'static str, score: i32, run: Run) -> Found {
        Found { title, detail, glyph, icon: None, score, run, kind, app: None, file: String::new() }
    }
    fn command(title: String, detail: String, glyph: &'static str, run: Run) -> Found {
        Found::new(Kind::Command, title, detail, glyph, ORDERED, run)
    }
    /// Belum bisa dipilih, misalnya karena kursnya masih diambil.
    pub fn waits(&self) -> bool {
        self.run == Run::Nothing
    }
    /// Hasilnya disalin, bukan dibuka.
    pub fn copies(&self) -> bool {
        matches!(self.run, Run::Copy(_))
    }
    /// Baris untuk berkas atau folder ini.
    pub fn file(path: String, folder: bool, query: &str) -> Found {
        let name = name_of(&path).to_owned();
        let place = match path[..path.len() - name.len()].trim_end_matches(['\\', '/']) {
            "" if path.starts_with('/') => "/",
            place => place,
        };
        // "C:" saja berarti folder lain, jadi garis miringnya dikembalikan.
        let place = if place.ends_with(':') { format!("{place}\\") } else { place.to_owned() };
        let fits = (score(&name, query) - 40).max(100);
        Found { icon: Some(path.clone()), file: path.clone(), ..Found::new(if folder { Kind::Folder } else { Kind::File }, name, place, "\u{E8A5}", fits, Run::Open(path)) }
    }
}

/// Kurs yang tersimpan, dan kapan diambil.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub read: i64,
    pub rates: Rates,
}

struct NewRates(Option<Rates>);

#[derive(Default)]
pub struct Finder {
    saved: Option<Saved>,
    tried: i64,
    busy: bool,
    failed: bool,
}

impl Finder {
    /// Konversi mata uang, atau keterangan selama kursnya diambil.
    fn exchange(&mut self, a: &App, query: &str) -> Option<Found> {
        let style = region::numbers();
        let ask = currency::parse(query, code(), &style).filter(|_| a.set.currency_online)?;
        self.ensure_rates(a);
        let row = |title: String, detail: String, run| Some(Found::new(Kind::Answer, title, detail, "\u{E8C7}", FIRST, run));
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
        std::thread::spawn(move || link.send(News::Part("temuan", Box::new(NewRates(fetch())))));
    }
}

impl Part for Finder {
    fn name(&self) -> &'static str {
        "temuan"
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let Ok(rates) = news.downcast::<NewRates>() else { return };
        (self.busy, self.failed) = (false, rates.0.is_none());
        if let Some(rates) = rates.0 {
            let saved = Saved { read: clock::unix_ms() / 1000, rates };
            a.store().save("kurs.json", &saved);
            self.saved = Some(saved);
        }
        // Kurs yang baru tiba langsung menggantikan baris yang menunggunya, setelah fitur ini kembali ke daftarnya.
        a.soon(move |a| {
            a.with::<Search>(|s, a| s.again(a, now));
            a.with::<Spotlight>(|s, a| s.again(a, now));
        });
    }
}

/// Hanya daftar kursnya yang diminta; yang diketik pengguna tidak ikut dikirim.
fn fetch() -> Option<Rates> {
    http::get("open.er-api.com", "/v6/latest/USD").ok().filter(|r| r.0 == 200).and_then(|r| Rates::read(&r.1))
}

/// Perintah yang diketik: tugas, pengingat, timer, atau catatan.
fn ordered(query: &str, now: i64) -> Option<Found> {
    let ask = command::read(query)?;
    let clocked = |at: i64| culture::clock(at);
    if ask.order == Order::Timer {
        let Some(length) = quick::length(&ask.text) else { return Some(Found::command(t("Timer"), t("Tulis lamanya, misalnya: timer 10 menit"), "\u{E916}", Run::Nothing)) };
        let whole = length / 3_600_000;
        let text = if whole >= 1 && length % 3_600_000 < 60_000 { f("{0} jam", &[&whole]) } else { f("{0} menit", &[&((length as f64 / 60_000.0).round_ties_even() as i64)]) };
        return Some(Found::command(f("Mulai timer {0}", &[&text]), f("Selesai pukul {0}", &[&clocked(now + length / 1000)]), "\u{E916}", Run::Keep(Deed::Timer(length), "Timer dimulai")));
    }
    if ask.order == Order::Note {
        return Some(Found::command(f("Catat: {0}", &[&ask.text]), t("Catatan baru"), "\u{E70B}", Run::Keep(Deed::Note(ask.text), "Catatan disimpan")));
    }
    if ask.order == Order::Reminder
        && let Some(r) = quick::reminder_in(ask.language, &ask.text)
    {
        let detail = reminders::describe(&Reminder::new(r.clone(), 0, now), now);
        return Some(Found::command(f("Ingatkan: {0}", &[&r.text]), detail, "\u{EA8F}", Run::Keep(Deed::Remind(r), "Pengingat ditambahkan")));
    }
    // Pengingat yang hanya sekali disimpan sebagai tugas berjam, yang juga memberi tahu saat waktunya tiba.
    let task = quick::task_in(ask.language, &ask.text, now);
    let mut schedule = tasks::schedule(task.start, task.due, task.all_day, now);
    if let Some(r) = task.repeat {
        schedule = format!("{schedule} ({})", r.text());
    }
    Some(if ask.order == Order::Task {
        let detail = if schedule.is_empty() { t("Tanpa jadwal") } else { schedule };
        Found::command(f("Tambah tugas: {0}", &[&task.title]), detail, "\u{E9D5}", Run::Keep(Deed::Task(task), "Tugas ditambahkan"))
    } else if task.when().is_none() {
        Found::command(f("Ingatkan: {0}", &[&task.title]), t("Tulis waktunya, misalnya: besok jam 8"), "\u{EA8F}", Run::Nothing)
    } else {
        Found::command(f("Ingatkan: {0}", &[&task.title]), schedule, "\u{EA8F}", Run::Keep(Deed::Task(task), "Pengingat ditambahkan"))
    })
}

/// Alamat situs atau folder yang diketik langsung.
fn direct(query: &str) -> Option<Found> {
    if let Some(site) = address::read(query) {
        return Some(Found::new(Kind::Answer, query.to_owned(), t("Buka situs ini"), "\u{E774}", DIRECT, Run::Open(site)));
    }
    let path = query.trim_matches('"');
    // Alamat jaringan tidak diperiksa, karena menunggunya bisa menahan ketikan.
    if path.starts_with(r"\\") || !Path::new(path).is_absolute() || !Path::new(path).exists() {
        return None;
    }
    let name = name_of(path.trim_end_matches(['\\', '/']));
    let title = if name.is_empty() || name.ends_with(':') { path } else { name };
    let kind = if Path::new(path).is_dir() { Kind::Folder } else { Kind::File };
    Some(Found { icon: Some(path.to_owned()), file: path.to_owned(), ..Found::new(kind, title.to_owned(), path.to_owned(), "\u{E8B7}", DIRECT, Run::Open(path.to_owned())) })
}

/// Bila ada yang jelas cocok, yang hanya mirip hurufnya dan pencopot aplikasi tidak ikut tampil.
fn relevant(mut all: Vec<Found>) -> Vec<Found> {
    const NOISE: i32 = 500;
    const CLEAR: i32 = 500;
    const WEAK: i32 = 300;
    for x in all.iter_mut().filter(|x| x.kind == Kind::App && start::is_noise(&x.title)) {
        x.score -= NOISE;
    }
    let least = if all.iter().any(|x| x.score >= CLEAR) { WEAK } else { 1 };
    all.retain(|x| x.score >= least);
    all
}

impl App {
    /// Yang bisa dijawab saat itu juga, belum diurutkan.
    pub fn find(&mut self, query: &str, apps: &[Installed]) -> Vec<Found> {
        let (style, mut all) = (region::numbers(), vec![]);
        if let Some(v) = calculator::evaluate(query, code(), &style) {
            let text = calculator::format(v, &style);
            all.push(Found::new(Kind::Answer, format!("= {text}"), t("Enter untuk menyalin"), "\u{E8EF}", FIRST, Run::Copy(text)));
        }
        self.with::<Finder>(|x, a| all.extend(x.exchange(a, query)));
        let read = t("Salin teks dari layar");
        let fits = score(&read, query);
        if fits > 150 {
            all.push(Found::new(Kind::Command, read, t("Tanpa internet"), "\u{E8D2}", fits, Run::ReadText));
        }
        for x in apps {
            let fits = score(&x.name, query);
            if fits > 0 {
                let app = KnownApp { name: x.name.clone(), target: x.target.clone(), path: x.path.clone() };
                all.push(Found { icon: Some(x.target.clone()), file: x.path.clone(), app: Some(app), ..Found::new(Kind::App, x.name.clone(), t("Aplikasi"), "\u{E71D}", fits + 20, Run::Open(x.target.clone())) });
            }
        }
        for (page, name, icon) in Page::NAV.into_iter().filter(|p| p.0 != Page::Search && self.has_page(p.0)) {
            let fits = score(&t(name), query);
            if fits > 150 {
                all.push(Found::new(Kind::Page, t(name), t("Halaman KCG Notch"), icon, fits, Run::Page(page)));
            }
        }
        for s in SECTIONS.iter().filter(|s| options::filled(self, s.title)) {
            let fits = score(&t(s.title), query);
            if fits > 150 {
                all.push(Found::new(Kind::Page, t(s.title), t("Pengaturan KCG Notch"), "\u{E713}", fits - 60, Run::Section(s.title)));
            }
        }
        all
    }
    /// Semua yang bisa ditemukan tanpa menunggu, untuk Spotlight: juga perintah, alamat yang diketik, dan pengaturan sistem.
    pub fn find_all(&mut self, query: &str, apps: &[Installed]) -> Vec<Found> {
        let mut all = self.find(query, apps);
        all.extend(ordered(query, clock::local()));
        all.extend(direct(query));
        for p in pages::all() {
            let fits = p.score(query);
            if fits > 200 {
                all.push(Found::new(Kind::Setting, t(p.name), t("Pengaturan Windows"), p.icon, fits - 40, Run::Open(format!("ms-settings:{}", p.address))));
            }
        }
        relevant(all)
    }
    /// Nama penyedia dan model Tanya AI, bila kuncinya sudah diisi.
    pub fn asks(&self) -> Option<(String, String)> {
        self.part::<Chat>().filter(|c| c.ready(&self.set)).map(|_| (provider(self.set.chat_provider).name.to_string(), model(&self.set).name))
    }

    /// Menjalankan hasil yang dipilih; jendela pencarinya sudah menutup sendiri.
    pub fn carry_out(&mut self, found: &Found, now: f64) {
        match found.run.clone() {
            Run::Copy(text) => drop(self.copy(&text)),
            Run::Open(target) => open(&target, ""),
            Run::Page(p) => self.open_page(p, now),
            Run::Section(title) => self.open_options(Some(title)),
            Run::ReadText => self.order(("tangkap", "teks", 0)),
            Run::Ask(question) => self.ask(&question),
            Run::Keep(deed, done) => {
                match deed {
                    Deed::Timer(length) => self.run_timer(|t, unix| t.timer.begin(length, unix)),
                    Deed::Note(text) => drop(self.keep_note(0, &text)),
                    Deed::Remind(r) => self.remind(r),
                    Deed::Task(task) => self.add_task(task),
                }
                self.show_hud(Hud::text(found.glyph, t(done)), now);
            }
            Run::Nothing => {}
        }
    }
}

/// Baris tetap di akhir hasil: tanya AI bila kuncinya ada dan kalimatnya lebih dari satu kata.
pub fn ask_row(query: &str, asks: Option<&(String, String)>) -> Option<Found> {
    asks.filter(|_| query.contains(' ')).map(|(name, model)| Found::new(Kind::Web, f("Tanya {0}: \"{1}\"", &[name, &query]), model.clone(), "\u{E8F2}", 0, Run::Ask(query.to_owned())))
}
/// Baris terakhir: cari di web.
pub fn web_row(query: &str) -> Found {
    Found::new(Kind::Web, f("Cari \"{0}\" di web", &[&query]), "google.com".into(), "\u{E774}", 0, Run::Open(format!("https://www.google.com/search?q={}", http::escape(query))))
}

/// Membuka aplikasi, berkas, atau alamat; saat diuji tidak ada yang dibuka.
pub fn open(target: &str, arguments: &str) {
    if !cfg!(test) {
        apps::open(target, arguments);
    }
}

#[cfg(test)]
impl Finder {
    pub fn sample(&mut self) {
        self.saved = Some(Saved { read: clock::unix_ms() / 1000, rates: Rates::read(br#"{"base_code":"USD","time_last_update_unix":1798761600,"rates":{"USD":1,"IDR":16250,"MYR":4.05,"EUR":0.86}}"#).unwrap() });
    }
    /// Seolah-olah kursnya baru datang dari internet; None berarti gagal.
    pub fn receive(&mut self, a: &mut App, rates: Option<&[u8]>) {
        self.heard(a, Box::new(NewRates(rates.and_then(Rates::read))), 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::{super::trial, *};
    use crate::{
        clock::{DAY, days},
        core::quick::QuickTask,
    };

    fn apps(names: &[&str]) -> Vec<Installed> {
        names.iter().map(|n| Installed { name: (*n).into(), target: format!("{}{n}", apps::FOLDER), path: format!(r"C:\Program Files\{n}\{n}.exe") }).collect()
    }
    /// Jumat, 1 Januari 2027 pukul 09.00.
    fn now() -> i64 {
        days(2027, 1, 1) * DAY + 9 * 3600
    }

    #[test]
    fn perintah_singkat_menjadi_hasil() {
        let _bahasa = crate::lang::only("id");
        let of = |text: &str| ordered(text, now()).map(|x| (x.title, x.detail, x.run));
        let (title, detail, run) = of("tugas belanja besok jam 10").unwrap();
        assert_eq!((title.as_str(), detail.as_str()), ("Tambah tugas: Belanja", "Besok, 10.00"));
        assert_eq!(run, Run::Keep(Deed::Task(QuickTask { title: "Belanja".into(), due: Some(days(2027, 1, 2) * DAY + 36_000), ..Default::default() }), "Tugas ditambahkan"));
        assert_eq!(of("tugas belanja").unwrap().1, "Tanpa jadwal");
        let (title, detail, run) = of("timer 1 jam").unwrap();
        assert_eq!((title.as_str(), detail.as_str(), run), ("Mulai timer 1 jam", "Selesai pukul 10.00", Run::Keep(Deed::Timer(3_600_000), "Timer dimulai")));
        assert_eq!(of("timer 90 menit").unwrap().0, "Mulai timer 90 menit");
        assert_eq!(of("timer mie").unwrap().2, Run::Nothing, "lamanya belum ditulis");
        assert_eq!(of("catat ide baru").unwrap().2, Run::Keep(Deed::Note("ide baru".into()), "Catatan disimpan"));
        let (title, detail, run) = of("ingatkan minum obat setiap 2 jam").unwrap();
        assert!(title == "Ingatkan: Minum obat" && detail.starts_with("Setiap 2 jam, berikutnya") && matches!(run, Run::Keep(Deed::Remind(_), "Pengingat ditambahkan")));
        // Yang sekali saja disimpan sebagai tugas berjam.
        assert!(matches!(of("ingatkan saya untuk minum obat jam 20").unwrap().2, Run::Keep(Deed::Task(_), "Pengingat ditambahkan")));
        assert_eq!(of("ingatkan minum obat").unwrap().2, Run::Nothing);
        assert!(of("kalender").is_none());
    }

    #[test]
    fn perintahnya_benar_benar_dijalankan() {
        trial("temuan", |a| {
            let run = |a: &mut App, text: &str| {
                let found = ordered(text, clock::local()).unwrap();
                a.carry_out(&found, 0.0);
            };
            let open = a.tasks.open().count();
            run(a, "todo spotlight");
            assert_eq!(a.tasks.open().count(), open + 1);
            run(a, "catat ide baru");
            assert!(a.notes.items.iter().any(|n| n.text == "ide baru"));
            run(a, "timer 10 menit");
            assert!(a.timers.timer.running() && a.timers.timer.length == 600_000);
            run(a, "ingatkan berdiri setiap 30 menit");
            assert!(a.part::<reminders::Reminding>().unwrap().texts().contains(&"Berdiri".to_owned()));
        });
    }

    #[test]
    fn yang_jelas_cocok_menyingkirkan_yang_hanya_mirip() {
        trial("temuan-relevan", |a| {
            let of = |a: &mut App, text: &str, all: &[Installed]| a.find_all(text, all).into_iter().map(|x| (x.title, x.kind)).collect::<Vec<_>>();
            let list = apps(&["Notepad", "Uninstall Notepad", "Nitro Player Deck"]);
            assert_eq!(of(a, "notepad", &list), [("Notepad".to_owned(), Kind::App)], "pencopotnya tidak ikut");
            assert!(of(a, "ntpad", &list).iter().any(|x| x.0 == "Notepad"), "tanpa yang jelas, yang mirip tetap tampil");
            let all = of(a, "bluetooth", &[]);
            assert!(all.contains(&("Bluetooth".to_owned(), Kind::Setting)));
            assert_eq!(a.find_all("github.com/hanz", &[])[0].run, Run::Open("https://github.com/hanz".into()));
            let folder = a.folder();
            let found = a.find_all(&folder, &[]);
            assert!(found[0].kind == Kind::Folder && found[0].file == folder && found[0].run == Run::Open(folder));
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
        let f = Found::file(r"D:\Kerja\Laporan akhir.docx".into(), false, "laporan");
        assert_eq!((f.title.as_str(), f.detail.as_str(), f.score, f.kind), ("Laporan akhir.docx", r"D:\Kerja", 849, Kind::File));
        assert_eq!(Found::file(r"C:\a.txt".into(), false, "zzz").detail, r"C:\");
        assert_eq!(Found::file("/home/a/Foto".into(), true, "foto").kind, Kind::Folder);
    }
}
