//! Kalender: libur, acara dari berkas .ics dan langganan iCalendar, serta tugas berjadwal.
//!
//! Alamat langganan bisa membuka isi kalender pribadi, jadi disimpan di Credential Manager, bukan di berkas pengaturan.
pub mod feed;
mod page;

use super::Part;
use crate::{
    FieldId, Page,
    app::{Alert, App},
    clock::{DAY, day_of, local},
    core::{
        agenda::{self, Event},
        country,
        culture::clock,
        quick,
        repeat::add_months,
        script,
    },
    geom::Rect,
    lang::{f, t},
    news::News,
    options::{Editor, Rows},
    settings::{CalendarSource, DayOfWeek, Settings, Store, is_web},
    theme::{Color, rgb},
    ui::Ui,
    win::{home, http::Server, secrets::Secrets, shell},
};
use feed::Fetched;
use std::{any::Any, collections::HashMap, path::PathBuf};

pub const MOST_SOURCES: usize = 8;
/// Menit antara dua penyegaran yang berhasil.
const USUAL: i64 = 30;
const NEW: FieldId = FieldId::Part("kalender.baru");
const ADDRESS: FieldId = FieldId::Part("kalender.alamat");

/// Urutan warna yang sudah diperiksa untuk mata buta warna, versi latar gelap dan terang.
const DARK: [u32; MOST_SOURCES] = [0x338CED, 0xE76624, 0x00A888, 0xD28E05, 0xE24D8B, 0x0AAC23, 0x9887EF, 0xEB6263];
const LIGHT: [u32; MOST_SOURCES] = [0x257DE0, 0xF47230, 0x00B894, 0xF2A600, 0xEE7FAC, 0x008A17, 0x6A4CE2, 0xEC4647];

pub fn color(s: &CalendarSource, light: bool) -> Color {
    rgb(if light { LIGHT } else { DARK }[s.color.rem_euclid(MOST_SOURCES as i32) as usize])
}

enum Heard {
    /// Acara yang sudah dibaca, dan untuk permintaan ke berapa.
    Items(u32, Vec<Event>),
    Refreshed { status: Vec<(String, String)>, tags: Vec<(String, String)>, changed: bool, failed: bool },
    /// Kalender baru beserta namanya, atau alasan kegagalannya. Alamat langganannya sudah disimpan.
    Added(Result<CalendarSource, String>),
}

pub struct Calendar {
    /// Menurut waktu mulainya.
    items: Vec<Event>,
    /// Lama acara yang terpanjang, supaya acara suatu hari ditemukan tanpa memeriksa semuanya.
    longest: i64,
    /// Hari-hari yang dibaca; akhirnya tidak termasuk.
    range: (i64, i64),
    /// Kalender yang dipakai saat terakhir membaca.
    known: Vec<CalendarSource>,
    version: u32,
    today: i64,
    checked: i64,
    next: i64,
    failures: u32,
    refreshing: bool,
    status: HashMap<String, String>,
    tags: HashMap<String, String>,
    secrets: Secrets,
    folder: PathBuf,
    /// Hari di bulan yang dilihat, dan hari yang dipilih.
    month: i64,
    selected: i64,
    /// Kabar di bawah kolom alamat; None berarti penjelasan biasa.
    said: Option<String>,
    busy: bool,
    /// Tautan di tombol peringatan, karena acaranya bisa saja dibaca ulang sebelum tombolnya ditekan.
    links: Vec<String>,
    /// Server tiruan, supaya tesnya tidak menghubungi siapa pun.
    #[cfg(test)]
    fake: Option<Server>,
}

/// Jeda sebelum mencoba lagi: yang gagal dicoba lebih cepat, lalu makin jarang.
fn wait(failures: u32) -> i64 {
    if failures == 0 { USUAL } else { USUAL.min(1 << (failures.min(12) - 1)) }
}
fn secret(id: &str) -> String {
    format!("kalender/{id}")
}

impl Calendar {
    pub fn new(store: &Store) -> Calendar {
        let (now, today) = (local(), day_of(local()));
        Calendar {
            items: vec![],
            longest: 0,
            range: (today - 45, today + 75),
            known: vec![],
            version: 0,
            today,
            checked: now,
            next: 0,
            failures: 0,
            refreshing: false,
            status: HashMap::new(),
            tags: HashMap::new(),
            secrets: Secrets::of(&store.0),
            folder: store.0.clone(),
            month: today,
            selected: today,
            said: None,
            busy: false,
            links: vec![],
            #[cfg(test)]
            fake: None,
        }
    }

    /// Acara pada hari ini (hari sejak 1970), menurut waktunya.
    /// Berubah setiap kali acaranya dibaca ulang.
    pub fn stamp(&self) -> (u32, usize, (i64, i64)) {
        (self.version, self.items.len(), self.range)
    }
    pub fn on(&self, day: i64) -> impl Iterator<Item = &Event> {
        let from = self.items.partition_point(|e| e.start < day * DAY - self.longest);
        self.items[from..].iter().take_while(move |e| e.start < (day + 1) * DAY).filter(move |e| e.on(day))
    }
    fn keep(&mut self, mut items: Vec<Event>) {
        items.sort_by_key(|e| e.start);
        self.longest = items.iter().map(|e| e.end - e.start).max().unwrap_or(0);
        self.items = items;
    }
    fn state(&self, s: &CalendarSource) -> String {
        self.status.get(&s.id).cloned().unwrap_or_else(|| t(if s.is_file { "Berkas impor" } else { "Belum diperbarui" }))
    }

    /// Memperluas rentang yang dibaca saat pengguna membuka bulan lain.
    pub fn ensure(&mut self, a: &App, from: i64, to: i64) {
        let (first, last) = self.range;
        if from < first || to > last {
            self.range = (if from < first { from - 31 } else { first }, if to > last { to + 31 } else { last });
            self.recompute(a);
        }
    }
    /// Membaca ulang bila daftar kalendernya berubah.
    fn sync(&mut self, a: &App) {
        if self.known != a.set.calendars {
            self.recompute(a);
        }
    }
    fn recompute(&mut self, a: &App) {
        self.known = a.set.calendars.clone();
        self.version += 1;
        let ids: Vec<String> = self.known.iter().filter(|c| c.enabled).map(|c| c.id.clone()).collect();
        if ids.is_empty() {
            return self.keep(vec![]);
        }
        let (link, folder, (from, to), version) = (a.link(), self.folder.clone(), self.range, self.version);
        std::thread::spawn(move || {
            let all: Vec<Event> = ids.iter().filter_map(|id| Some(agenda::read(&std::fs::read_to_string(feed::file(&folder, id)).ok()?, id, from, to))).flatten().collect();
            link.send(News::Part("kalender", Box::new(Heard::Items(version, all))));
        });
    }

    fn server(&self, real: Server) -> Server {
        #[cfg(test)]
        if let Some(s) = &self.fake {
            return s.clone();
        }
        real
    }

    fn refresh(&mut self, a: &App) {
        let all: Vec<(String, Option<String>)> = a.set.calendars.iter().filter(|c| !c.is_file && c.enabled).map(|c| (c.id.clone(), self.tags.get(&c.id).cloned())).collect();
        if all.is_empty() || std::mem::replace(&mut self.refreshing, true) {
            return;
        }
        let jobs: Vec<_> = all.into_iter().map(|(id, tag)| (self.secrets.read(&secret(&id)).and_then(|s| feed::address(&s)).map(|(s, path)| (self.server(s), path)), id, tag)).collect();
        let (link, folder) = (a.link(), self.folder.clone());
        std::thread::spawn(move || {
            let (mut status, mut tags, mut changed, mut failed) = (vec![], vec![], false, false);
            for (place, id, tag) in jobs {
                let Some((server, path)) = place else {
                    status.push((id, t("Alamatnya hilang. Hapus lalu tambahkan lagi.")));
                    continue;
                };
                let got = feed::fetch(&server, &path, tag.as_deref());
                failed |= got.is_err();
                let news = match got {
                    Err(e) => e,
                    Ok(got) => {
                        if let Fetched::New { text, tag } = got {
                            changed |= feed::keep(&folder, &id, &text).is_ok();
                            tags.extend(tag.map(|t| (id.clone(), t)));
                        }
                        f("Diperbarui {0}", &[&clock(local())])
                    }
                };
                status.push((id, news));
            }
            link.send(News::Part("kalender", Box::new(Heard::Refreshed { status, tags, changed, failed })));
        });
    }

    fn full(&mut self, a: &App) -> bool {
        let full = a.set.calendars.len() >= MOST_SOURCES;
        if full {
            self.said = Some(f("Paling banyak {0} kalender.", &[&MOST_SOURCES]));
        }
        full
    }
    /// Memeriksa alamatnya dulu, lalu menambahkannya bila benar berisi kalender.
    fn subscribe(&mut self, a: &App, text: &str, name: Option<String>) {
        let text = text.trim();
        let text = match text.get(..9) {
            Some(s) if s.eq_ignore_ascii_case("webcal://") => format!("https://{}", &text[9..]),
            _ => text.to_owned(),
        };
        let Some((server, path)) = feed::address(&text) else { return self.said = Some(t("Alamatnya harus diawali https:// atau webcal://")) };
        if self.busy || self.full(a) {
            return;
        }
        (self.busy, self.said) = (true, Some(t("Memeriksa alamatnya.")));
        let (host, server) = (server.host.clone(), self.server(server));
        let (link, folder, secrets) = (a.link(), self.folder.clone(), self.secrets.clone());
        std::thread::spawn(move || {
            let add = || {
                let Fetched::New { text: ics, .. } = feed::fetch(&server, &path, None)? else { return Err(t("Tidak bisa terhubung.")) };
                let s = CalendarSource { id: feed::new_id(), name: name.or_else(|| agenda::name(&ics)).unwrap_or(host), is_file: false, color: 0, enabled: true };
                if !secrets.write(&secret(&s.id), &text) {
                    return Err(t("Alamatnya tidak bisa disimpan di Windows."));
                }
                feed::keep(&folder, &s.id, &ics)
                    .inspect_err(|_| {
                        secrets.delete(&secret(&s.id));
                    })
                    .map(|()| s)
            };
            link.send(News::Part("kalender", Box::new(Heard::Added(add()))));
        });
    }
    fn import(&mut self, a: &App, path: String) {
        if self.full(a) {
            return;
        }
        let (link, folder) = (a.link(), self.folder.clone());
        std::thread::spawn(move || {
            let add = || {
                let long = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
                if long > feed::MOST_BYTES as u64 {
                    return Err(t("Berkasnya terlalu besar."));
                }
                let ics = script::decode(&std::fs::read(&path).map_err(|e| e.to_string())?);
                if !agenda::looks_valid(&ics) {
                    return Err(t("Berkas ini bukan kalender iCalendar."));
                }
                let stem = std::path::Path::new(&path).file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
                let s = CalendarSource { id: feed::new_id(), name: agenda::name(&ics).unwrap_or(stem), is_file: true, color: 0, enabled: true };
                feed::keep(&folder, &s.id, &ics).map(|()| s)
            };
            link.send(News::Part("kalender", Box::new(Heard::Added(add()))));
        });
    }

    fn select(&mut self, day: i64) {
        (self.selected, self.month) = (day, day);
    }
    /// Hari-hari yang sedang terlihat.
    fn seen(&self, s: &Settings) -> (i64, i64) {
        let first = first_day(s);
        if s.calendar_week_view {
            let from = agenda::week_start(self.selected, first);
            (from, from + 7)
        } else {
            let days = agenda::month_days(self.month, first);
            (days[0], days[41] + 1)
        }
    }
}

pub fn first_day(s: &Settings) -> usize {
    s.week_start as usize
}

/// Tautan acaranya, atau tempatnya bila itu sebuah alamat web.
fn link_of(e: &Event) -> Option<&str> {
    [e.link.as_str(), e.place.as_str()].into_iter().find(|s| is_web(s))
}

impl Part for Calendar {
    fn name(&self) -> &'static str {
        "kalender"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Calendar)
    }
    fn height(&self, _a: &App) -> f32 {
        372.0
    }
    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        self.paint_page(a, ui, r);
    }

    fn opened(&mut self, a: &mut App, _now: f64) {
        let (from, to) = self.seen(&a.set);
        self.ensure(a, from, to);
    }
    fn closed(&mut self, _a: &mut App, _now: f64) {
        quick::forget();
    }
    fn submit(&mut self, a: &mut App, field: FieldId, now: f64) {
        if field == NEW {
            self.act(a, "tambah", 0, now);
        }
    }

    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        match what {
            "geser" if a.set.calendar_week_view => self.select(self.selected + 7 * n),
            "geser" => self.month = day_of(add_months(self.month * DAY, n)),
            "kini" => self.select(day_of(local())),
            // Hari di bulan lain sekaligus memindahkan bulannya.
            "pilih" if page::same_month(n, self.month) => self.selected = n,
            "pilih" => self.select(n),
            "buka" => {
                self.select(n);
                a.change(|s| s.calendar_week_view = false);
            }
            "pekan" => a.change(|s| s.calendar_week_view = n == 1),
            "tautan" => {
                if let Some(link) = self.on(self.selected).nth(n as usize).and_then(link_of) {
                    shell::open(link);
                }
            }
            "acara" => {
                if let Some(link) = self.links.get(n as usize) {
                    shell::open(link);
                }
            }
            "tambah" => {
                let text = a.field(NEW).to_owned();
                if text.trim().is_empty() {
                    return;
                }
                let at = local();
                let task = quick::task_on(&text, self.selected * DAY, at);
                a.set_field(NEW, "");
                a.tasks.add(task, at);
                a.store().save("tugas.json", &a.tasks);
            }

            "langganan" => {
                let text = a.field(ADDRESS).to_owned();
                self.subscribe(a, &text, None);
            }
            "libur" => {
                let code = home::code();
                if let Some(url) = country::holidays(&code) {
                    self.subscribe(a, &url, Some(f("Hari libur {0}", &[&home::name(&code)])));
                }
            }
            "impor" => {
                a.hold(true, now);
                let path = shell::pick_kinds(a.options_hwnd(), &t("Pilih berkas kalender"), &[("iCalendar", "*.ics")]);
                let now = a.now();
                a.release(now);
                if let Some(path) = path {
                    self.import(a, path);
                }
            }
            "hapus" => {
                let Some(s) = a.set.calendars.get(n as usize).cloned() else { return };
                self.secrets.delete(&secret(&s.id));
                let _ = std::fs::remove_file(feed::file(&self.folder, &s.id));
                a.change(|x| x.calendars.retain(|c| c.id != s.id));
                self.sync(a);
            }
            "tampil" => {
                a.change(|s| {
                    if let Some(c) = s.calendars.get_mut(n as usize) {
                        c.enabled = !c.enabled;
                    }
                });
                self.sync(a);
                self.refresh(a);
            }
            _ => return,
        }
        let (from, to) = self.seen(&a.set);
        self.ensure(a, from, to);
    }

    fn second(&mut self, a: &mut App, now: f64) {
        let at = local();
        self.sync(a);
        if self.today != day_of(at) {
            let old = std::mem::replace(&mut self.today, day_of(at));
            if self.selected == old {
                self.select(self.today);
            }
            self.ensure(a, self.today - 7, self.today + 45);
            a.refresh();
        }
        if at >= self.next {
            self.refresh(a);
        }
        let (from, early) = (std::mem::replace(&mut self.checked, at), a.set.event_alert_minutes as i64 * 60);
        // Lewat dari lima menit, misalnya karena laptop tidur, pengingatnya tidak lagi berguna.
        if early == 0 || at - from > 300 {
            return;
        }
        for e in self.items.iter().filter(|e| !e.all_day && e.start - early > from && e.start - early <= at) {
            let mut text = f("Mulai pukul {0}", &[&clock(e.start)]);
            if !e.place.is_empty() {
                text += &format!("  ·  {}", e.place);
            }
            let mut actions = vec![];
            if let Some(link) = link_of(e) {
                let n = self.links.iter().position(|l| l == link).unwrap_or_else(|| {
                    self.links.push(link.to_owned());
                    self.links.len() - 1
                });
                actions.push((t("Buka tautan"), ("kalender", "acara", n as i64)));
            }
            a.announce(Alert { persistent: true, actions, ..Alert::new("\u{E787}", e.title.clone(), text) }, now);
        }
    }

    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        let Ok(news) = news.downcast::<Heard>() else { return };
        match *news {
            Heard::Items(version, all) => {
                if version == self.version {
                    self.keep(all);
                }
            }
            Heard::Refreshed { status, tags, changed, failed } => {
                self.status.extend(status);
                self.tags.extend(tags);
                // Saat baru masuk Windows internetnya sering belum siap, jadi yang gagal dicoba lagi lebih cepat.
                self.failures = if failed { self.failures + 1 } else { 0 };
                (self.next, self.refreshing) = (local() + wait(self.failures) * 60, false);
                if changed {
                    self.recompute(a);
                }
            }
            Heard::Added(got) => {
                self.busy = false;
                match got {
                    Err(e) => self.said = Some(e),
                    Ok(mut s) => {
                        let used: Vec<i32> = a.set.calendars.iter().map(|c| c.color).collect();
                        s.color = (0..MOST_SOURCES as i32).find(|c| !used.contains(c)).unwrap_or(0);
                        if !s.is_file {
                            self.status.insert(s.id.clone(), f("Diperbarui {0}", &[&clock(local())]));
                            a.set_field(ADDRESS, "");
                        }
                        self.said = None;
                        a.change(|x| x.calendars.push(s));
                        self.sync(a);
                    }
                }
            }
        }
        a.refresh();
    }

    fn settings_changed(&mut self, a: &mut App, _before: &Settings, _now: f64) {
        self.sync(a);
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Kalender"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Kalender");
        r.toggle("Libur nasional dan cuti bersama Indonesia", s.indonesian_holidays, |s, v| s.indonesian_holidays = v);
        r.toggle("Hari peringatan internasional", s.international_days, |s, v| s.international_days = v);
        r.choice("Hari pertama pekan", &[("Senin", DayOfWeek::Monday), ("Minggu", DayOfWeek::Sunday)], s.week_start, |s, v| s.week_start = v);
        r.range("Ingatkan acara lebih awal", (0, 60, 5), s.event_alert_minutes, |v| format!("{v}{}", t(" mnt")), |s, v| s.event_alert_minutes = v);
        r.head("Kalender yang ditampilkan");
        if s.calendars.is_empty() {
            r.note("Belum ada. Tugas berjadwal selalu tampil di kalender.");
        }
        for (i, c) in s.calendars.iter().enumerate() {
            let n = i as i64;
            let item = r.item(c.name.clone(), Editor::Listed { on: c.enabled, switch: ("kalender", "tampil", n), remove: ("kalender", "hapus", n) });
            (item.status, item.dot) = (self.state(c), Some(color(c, a.th.light)));
        }
        r.head("Tambah kalender");
        r.item("", Editor::Ask { id: ADDRESS, now: a.field(ADDRESS).to_owned(), enabled: !self.busy, button: ("Langganan", ("kalender", "langganan", 0)) });
        r.tell(self.said.clone().unwrap_or_else(|| t("Tempel alamat https:// atau webcal://. Alamatnya disimpan aman di Windows.")));
        r.call("Berkas .ics dari komputer ini", "Impor", ("kalender", "impor", 0));
        let code = home::code();
        if country::holidays(&code).is_some() {
            r.call(f("Hari libur {0}, dari Google", &[&home::name(&code)]), "Tambah", ("kalender", "libur", 0));
        }
        r.head("Google Calendar dan Outlook");
        r.note("Google: buka calendar.google.com, Setelan, pilih kalendernya, lalu salin \"Alamat rahasia dalam format iCal\".");
        r.note("Outlook: buka outlook.com, Setelan, Kalender, Kalender bersama, terbitkan kalender, lalu salin tautan ICS.");
        r.note("Dengan cara ini kalender hanya dibaca dan diperbarui tiap 30 menit. Masuk langsung ke akun Google atau Microsoft belum tersedia karena butuh pendaftaran aplikasi atas nama pemiliknya.");
    }
}

#[cfg(test)]
impl Calendar {
    /// Dua kalender karangan dengan beberapa acara di sekitar hari ini.
    pub fn sample(&mut self, a: &mut App) {
        let today = day_of(local());
        let source = |id: &str, name: &str, color| CalendarSource { id: id.into(), name: name.into(), is_file: true, color, enabled: true };
        a.set.calendars = vec![source("kerja", "Kerja", 0), source("keluarga", "Keluarga", 3)];
        self.known = a.set.calendars.clone();
        let event = |title: &str, day: i64, from: i64, long: i64, source: &str, place: &str, link: &str| {
            let start = (today + day) * DAY + from * 60;
            Event { title: title.into(), start, end: start + long * 60, all_day: long == 1440, source: source.into(), place: place.into(), link: link.into() }
        };
        self.keep(vec![
            event("Tinjauan desain halaman depan", 0, 570, 60, "kerja", "Ruang Melati", "https://contoh.test/rapat"),
            event("Telepon dengan klien", 0, 1300, 60, "kerja", "", ""),
            event("Ulang tahun Sari", 1, 0, 1440, "keluarga", "", ""),
            event("Kontrol gigi", 2, 960, 45, "keluarga", "Klinik Sehat", ""),
            event("Presentasi bulanan", 4, 600, 90, "kerja", "Ruang Anggrek", ""),
            event("Jemput Ibu di stasiun", 4, 1080, 60, "keluarga", "", ""),
            event("Rapat anggaran", 4, 780, 60, "kerja", "", ""),
            event("Latihan koor", 4, 1170, 90, "keluarga", "", ""),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::http::fake;

    fn ics(name: &str, title: &str, at: i64) -> String {
        let (y, m, d) = crate::clock::date(day_of(at));
        let s = at.rem_euclid(DAY);
        format!("BEGIN:VCALENDAR\r\nX-WR-CALNAME:{name}\r\nBEGIN:VEVENT\r\nUID:1\r\nDTSTART:{y}{m:02}{d:02}T{:02}{:02}{:02}\r\nDURATION:PT1H\r\nSUMMARY:{title}\r\nLOCATION:https://contoh.test/rapat\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n", s / 3600, s / 60 % 60, s % 60)
    }
    fn with<T>(a: &mut App, f: impl FnOnce(&mut Calendar, &mut App) -> T) -> T {
        let mut got = None;
        a.with::<Calendar>(|c, a| got = Some(f(c, a)));
        got.unwrap()
    }

    #[test]
    fn berlangganan_diperbarui_lalu_dihapus() {
        let soon = local() + 2 * DAY;
        let (server, seen) = fake::serve(move |n, _, s| match n {
            0 => fake::answer(s, 200, "ETag: \"a\"\r\n", &ics("Kerja", "Rapat", soon)),
            1 => fake::answer(s, 200, "ETag: \"b\"\r\n", &ics("Kerja", "Rapat pindah", soon)),
            2 => fake::answer(s, 304, "", ""),
            _ => fake::answer(s, 500, "", ""),
        });
        let mut a = App::trial("kalender");
        with(&mut a, |c, _| (c.fake, c.next) = (Some(server), i64::MAX));
        a.set_field(ADDRESS, "contoh.test/a.ics");
        a.order(("kalender", "langganan", 0));
        assert_eq!(with(&mut a, |c, _| c.said.clone()).as_deref(), Some("Alamatnya harus diawali https:// atau webcal://"));
        a.set_field(ADDRESS, " webcal://contoh.test/rahasia.ics ");
        a.order(("kalender", "langganan", 0));
        assert!(with(&mut a, |c, _| c.busy && c.said.as_deref() == Some("Memeriksa alamatnya.")));
        let titles = |a: &App| a.part::<Calendar>().unwrap().items.iter().map(|e| e.title.clone()).collect::<Vec<_>>();
        a.until("acaranya terbaca", |a| titles(a) == ["Rapat"]);
        let source = a.set.calendars[0].clone();
        assert!(source.name == "Kerja" && !source.is_file && source.color == 0 && a.field(ADDRESS).is_empty());
        let saved = serde_json::to_string(&a.set).unwrap();
        assert!(!saved.contains("rahasia"), "alamatnya tidak pernah masuk setelan");
        assert_eq!(with(&mut a, |c, _| c.secrets.read(&secret(&source.id))).as_deref(), Some("https://contoh.test/rahasia.ics"));

        with(&mut a, |c, a| c.refresh(a));
        a.until("acaranya diperbarui", |a| titles(a) == ["Rapat pindah"]);
        with(&mut a, |c, a| c.refresh(a));
        a.until("tidak berubah", |a| !a.part::<Calendar>().unwrap().refreshing);
        assert!(seen.lock().unwrap()[2].0.contains("If-None-Match: \"b\""));
        with(&mut a, |c, a| c.refresh(a));
        a.until("galat tercatat", |a| a.part::<Calendar>().unwrap().failures == 1);
        with(&mut a, |c, a| {
            assert_eq!(c.state(&a.set.calendars[0]), "Server menjawab 500. Periksa alamatnya.");
            assert!((c.next - local() - 60).abs() <= 1, "dicoba lagi semenit kemudian");
        });
        assert_eq!(titles(&a), ["Rapat pindah"], "yang lama tetap dipakai");

        a.order(("kalender", "tampil", 0));
        assert!(!a.set.calendars[0].enabled && titles(&a).is_empty());
        let file = feed::file(std::path::Path::new(&a.folder()), &source.id);
        assert!(file.exists());
        a.order(("kalender", "hapus", 0));
        assert!(a.set.calendars.is_empty() && !file.exists() && with(&mut a, |c, _| c.secrets.read(&secret(&source.id))).is_none());
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn berkas_diimpor_dan_yang_bukan_kalender_ditolak() {
        let mut a = App::trial("kalender-impor");
        let here = std::path::Path::new("tests/data/libur.ics").canonicalize().unwrap();
        with(&mut a, |c, a| c.import(a, here.display().to_string()));
        a.until("kalendernya masuk", |a| a.set.calendars.len() == 1);
        assert!(a.set.calendars[0].name == "Hari libur di Indonesia" && a.set.calendars[0].is_file);
        assert_eq!(with(&mut a, |c, a| c.state(&a.set.calendars[0])), "Berkas impor");
        with(&mut a, |c, a| c.import(a, std::path::Path::new("Cargo.toml").canonicalize().unwrap().display().to_string()));
        a.until("ditolak", |a| a.part::<Calendar>().unwrap().said.is_some());
        assert_eq!(with(&mut a, |c, _| c.said.clone()).as_deref(), Some("Berkas ini bukan kalender iCalendar."));
        a.set.calendars = (0..8).map(|i| CalendarSource { id: i.to_string(), name: i.to_string(), is_file: true, color: i, enabled: false }).collect();
        with(&mut a, |c, a| c.import(a, String::new()));
        assert_eq!(with(&mut a, |c, _| c.said.clone()).as_deref(), Some("Paling banyak 8 kalender."));
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn acara_diingatkan_sekali_sebelum_mulai() {
        let mut a = App::trial("kalender-ingat");
        with(&mut a, |c, a| {
            let at = local();
            c.keep(agenda::read(&ics("x", "Rapat", at + 600), "x", day_of(at) - 1, day_of(at) + 2));
            c.checked = at - 1;
            c.second(a, 0.0);
            let alert = a.alert.clone().unwrap();
            assert_eq!((alert.title.as_str(), alert.text), ("Rapat", format!("Mulai pukul {}  ·  https://contoh.test/rapat", clock(at + 600))));
            assert!(alert.persistent && alert.actions[0].0 == "Buka tautan" && c.links == ["https://contoh.test/rapat"]);
            a.alert = None;
            c.second(a, 0.0);
            assert!(a.alert.is_none());
            // Laptop baru bangun setelah acaranya lama lewat.
            c.checked = at - 3600;
            c.second(a, 0.0);
            assert!(a.alert.is_none());
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn berpindah_bulan_pekan_dan_menambah_tugas() {
        let mut a = App::trial("kalender-halaman");
        let today = day_of(local());
        let at = |a: &App| a.part::<Calendar>().map(|c| (c.month, c.selected, c.range)).unwrap();
        for _ in 0..4 {
            a.order(("kalender", "geser", 1));
        }
        let (month, selected, range) = at(&a);
        assert!(month > today + 100 && selected == today && range.1 > today + 105, "rentangnya ikut diperluas");
        a.order(("kalender", "pilih", today + 100));
        a.set_field(NEW, "bayar sewa jam 9");
        a.order(("kalender", "tambah", 0));
        assert_eq!(a.tasks.items[0].due, Some((today + 100) * DAY + 9 * 3600));
        a.order(("kalender", "kini", 0));
        assert_eq!(at(&a).0, today);
        a.order(("kalender", "pekan", 1));
        a.order(("kalender", "geser", -1));
        assert!(a.set.calendar_week_view && at(&a).1 == today - 7);
        a.order(("kalender", "buka", today - 5));
        assert!(!a.set.calendar_week_view && at(&a).1 == today - 5);
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn acara_suatu_hari_ditemukan_juga_yang_panjang() {
        let mut a = App::trial("kalender-hari");
        with(&mut a, |c, _| {
            let event = |title: &str, start: i64, end: i64| Event { title: title.into(), start, end, all_day: false, source: String::new(), place: String::new(), link: String::new() };
            c.keep(vec![event("d", 5 * DAY + 10, 5 * DAY + 10), event("a", DAY, 20 * DAY), event("c", 4 * DAY, 5 * DAY), event("b", 2 * DAY, 2 * DAY + 60), event("e", 6 * DAY, 7 * DAY)]);
            let on = |day| c.on(day).map(|e| e.title.as_str()).collect::<String>();
            assert_eq!([0, 1, 2, 4, 5, 6, 19, 20].map(on), ["", "a", "ab", "ac", "ad", "ae", "a", ""]);
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn jeda_coba_lagi_makin_panjang() {
        assert_eq!([0, 1, 2, 3, 5, 6, 40].map(wait), [30, 1, 2, 4, 16, 30, 30]);
    }
}
