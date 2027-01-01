//! Peringatan HanzDeck hari ini dan notifikasi Windows yang diteruskan ke notch bila pengguna mengizinkan.
use super::Part;
use crate::{
    Act, Page, ScrollId,
    app::{Alert, App, Badge},
    clock,
    geom::{Rect, rect},
    gfx::Txt,
    lang::{f, t},
    options::{Editor, Rows},
    settings::{AlertSound, Settings},
    ui::Ui,
    win::{
        apps, icons,
        notices::{self, Notice},
    },
};
use std::{
    any::Any,
    collections::HashSet,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};
use windows::{
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW},
    },
    core::{HSTRING, w},
};

/// Peringatan yang tercatat di aktivitas hari ini.
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    key: u64,
    /// Jam setempat, detik sejak 1970.
    pub at: i64,
    pub icon: &'static str,
    pub title: String,
    pub text: String,
    persistent: bool,
    /// Penting, tetapi hilang sebelum sempat dilihat.
    pub missed: bool,
}

impl App {
    /// Mencatat peringatan dan mengembalikan nomornya; 0 bila tidak dicatat.
    pub fn record(&mut self, a: &Alert, hushed: bool) -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if !a.logged {
            return 0;
        }
        let (key, at) = (NEXT.fetch_add(1, Ordering::Relaxed), clock::local());
        self.today.retain(|e| e.missed || clock::day_of(e.at) == clock::day_of(at));
        self.today.insert(0, Entry { key, at, icon: a.icon, title: a.title.clone(), text: a.text.clone(), persistent: a.persistent, missed: a.persistent && hushed });
        self.today.truncate(100);
        key
    }
    /// Peringatan ini hilang sebelum sempat dilihat.
    pub fn miss(&mut self, key: u64) {
        if let Some(e) = self.today.iter_mut().find(|e| e.key == key && e.persistent) {
            e.missed = true;
            self.refresh();
        }
    }
    pub fn missed(&self) -> usize {
        self.today.iter().filter(|e| e.missed).count()
    }
    /// Yang terlewat tetap ada sampai dilihat, juga setelah harinya berganti.
    pub fn alerts_today(&self) -> impl Iterator<Item = &Entry> {
        let today = clock::day_of(clock::local());
        self.today.iter().filter(move |e| e.missed || clock::day_of(e.at) == today)
    }
}

/// Selama penanda perubahannya tidak terbaca, daftarnya dibaca lagi sesekali.
const FALLBACK: f64 = 30_000.0;

enum News {
    Access(bool),
    List(Option<Vec<Notice>>),
}

#[derive(Default)]
pub struct Notices {
    items: Vec<Notice>,
    /// Yang baru saja dimunculkan, supaya kartunya masih bisa membuka aplikasinya walau notifikasinya sudah dihapus.
    shown: Vec<Notice>,
    seen: HashSet<u32>,
    stamp: Option<(u32, u32)>,
    checked: f64,
    busy: bool,
    /// Daftar pertama sudah dibaca; yang sudah ada sebelum HanzDeck berjalan tidak dimunculkan lagi.
    primed: bool,
    denied: bool,
    /// Halamannya benar-benar dilihat, bukan hanya tampil sendiri sebentar.
    looked: bool,
}

fn act(what: &'static str, n: i64) -> Act {
    Act::Part("notifikasi", what, n)
}

impl Notices {
    /// Notifikasi hari ini yang masih ada di Windows, terbaru lebih dulu.
    pub fn today(&self, a: &App) -> Vec<&Notice> {
        let today = clock::day_of(clock::local());
        if a.set.windows_notifications { self.items.iter().filter(|n| clock::day_of(n.at) == today).collect() } else { vec![] }
    }
    fn read(&mut self, a: &App) {
        if std::mem::replace(&mut self.busy, true) {
            return;
        }
        let link = a.link();
        std::thread::spawn(move || link.send(crate::news::News::Part("notifikasi", Box::new(News::List(notices::read())))));
    }
    fn ask(&self, a: &App) {
        let link = a.link();
        notices::request(move |ok| link.send(crate::news::News::Part("notifikasi", Box::new(News::Access(ok)))));
    }
    fn open(&self, id: u32) {
        if let Some(n) = self.items.iter().chain(&self.shown).find(|n| n.id == id).filter(|n| !n.app_id.is_empty()) {
            apps::open(&format!("{}{}", apps::FOLDER, n.app_id), "");
        }
    }
    fn dismiss(&mut self, ids: Vec<u32>) {
        self.items.retain(|n| !ids.contains(&n.id));
        if !cfg!(test) && !ids.is_empty() {
            notices::remove(ids);
        }
    }
    fn arrived(&mut self, a: &mut App, found: Vec<Notice>, now: f64) {
        let fresh: Vec<Notice> = found.iter().filter(|n| self.seen.insert(n.id)).cloned().collect();
        self.items = found;
        if std::mem::replace(&mut self.primed, true) && a.set.notification_popups {
            for n in to_show(&a.set, fresh, clock::local()) {
                let preview = a.set.notification_preview;
                let (title, text) = if preview { (n.title.clone(), n.text.clone()) } else { (n.app.clone(), t("Notifikasi baru")) };
                a.announce(
                    Alert {
                        // Windows sudah membunyikan suaranya sendiri.
                        sound: Some(AlertSound::None),
                        image: (!n.app_id.is_empty()).then(|| Badge::App(format!("{}{}", apps::FOLDER, n.app_id))),
                        logged: false,
                        click: Some(("notifikasi", "buka", n.id as i64)),
                        ..Alert::new("\u{E91C}", title, text)
                    },
                    now,
                );
                self.shown.push(n);
            }
            let old = self.shown.len().saturating_sub(8);
            self.shown.drain(..old);
        }
    }
}

/// Yang pantas dimunculkan: baru, bukan dari HanzDeck sendiri, dan tidak dibisukan. Paling banyak tiga, yang lebih lama lebih dulu.
fn to_show(s: &Settings, fresh: Vec<Notice>, now: i64) -> Vec<Notice> {
    let mut all: Vec<Notice> = fresh.into_iter().filter(|n| !matches!(n.app.as_str(), "HanzDeck" | "Lekuk") && !s.muted_apps.contains(&n.app) && now - n.at < 60).take(3).collect();
    all.reverse();
    all
}

const ROW: f32 = 46.0;
/// Tinggi baris yang punya keterangan; halamannya dihitung dengan 46.
const FULL: f32 = 46.6;

/// Satu baris daftar: tingginya menurut ada tidaknya keterangan.
struct Line<'a> {
    at: i64,
    title: &'a str,
    text: String,
    icon: &'a str,
    missed: bool,
    notice: Option<&'a Notice>,
}

impl Notices {
    fn lines<'a>(&'a self, a: &'a App) -> Vec<Line<'a>> {
        let preview = a.set.notification_preview;
        let mut all: Vec<Line> = a.alerts_today().map(|e| Line { at: e.at, title: &e.title, text: e.text.clone(), icon: e.icon, missed: e.missed, notice: None }).collect();
        all.extend(self.today(a).into_iter().map(|n| Line {
            at: n.at,
            title: if preview { &n.title } else { &n.app },
            text: if preview { n.text.replace('\n', " ") } else { t("Notifikasi baru") },
            icon: "\u{E91C}",
            missed: false,
            notice: Some(n),
        }));
        all.sort_by_key(|l| -l.at);
        all
    }
}

impl Part for Notices {
    fn name(&self) -> &'static str {
        "notifikasi"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Notifications)
    }
    fn height(&self, a: &App) -> f32 {
        let rows = self.lines(a).len() as f32;
        (50.0 + 4.0 + 38.0 + if rows == 0.0 { 34.0 } else { rows * ROW } + if a.set.windows_notifications { 0.0 } else { 68.0 } + 14.0).clamp(190.0, 336.0)
    }

    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        let mut r = rect(r.x + 24.0, r.y + 4.0, r.w - 48.0, r.h - 18.0);
        let lines = self.lines(a);
        let mut top = r.cut_top(38.0);
        top.h = 32.0;
        top.cut_left(8.0);
        let (quiet, label, clear) = (a.set.quiet_mode, t("Mode tenang"), t("Bersihkan"));
        let word = top.cut_right(ui.g.width(&label, ui.dim(13.0)));
        ui.text(&label, word, ui.dim(13.0));
        top.cut_right(8.0);
        switch(ui, top.cut_right(36.0).center(36.0, 20.0), quiet, Act::Quiet(!quiet));
        top.cut_right(14.0);
        let b = top.cut_right(ui.g.width(&clear, ui.plain(13.0)) + 20.0);
        ui.text_button(b, &clear, act("bersihkan", 0), !lines.is_empty());
        ui.text(&t("Aktivitas hari ini"), top, ui.strong(15.0));

        if !a.set.windows_notifications {
            let label = t(if self.denied { "Buka pengaturan" } else { "Izinkan" });
            let wide = ui.g.width(&label, ui.strong(13.0)) + 32.0;
            let text = if self.denied { "Windows belum memberi izin. Aktifkan akses notifikasi untuk aplikasi desktop di Pengaturan Windows." } else { "Tampilkan juga notifikasi Windows di notch. Isinya hanya dibaca di komputer ini." };
            let text = t(text);
            let card = r.cut_bottom(ui.g.measure(&text, ui.dim(13.0).wrap(), r.w - 42.0 - wide).1.max(31.3) + 20.0);
            r.cut_bottom(8.0);
            ui.card(card);
            let mut inside = card.inset(14.0, 10.0);
            ui.primary_button(inside.cut_right(wide).center(wide, 31.3), &label, act("izinkan", 0));
            inside.cut_right(14.0);
            ui.text(&text, inside, ui.dim(13.0).wrap());
        }
        if lines.is_empty() {
            let text = t("Belum ada apa-apa. Pengingat, timer, dan notifikasi yang muncul hari ini tercatat di sini.");
            return ui.text(&text, rect(r.x + 8.0, r.y + 4.0, r.w - 16.0, r.h), ui.dim(13.0).wrap().top());
        }
        ui.scroll(r, ScrollId::Part("notifikasi"), |ui, r| {
            let mut y = r.y;
            for l in &lines {
                let tall = if l.text.is_empty() { 38.0 } else { FULL };
                self.paint_line(a, ui, l, rect(r.x, y, r.w, tall));
                y += tall;
            }
            y - r.y
        });
    }

    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        match what {
            "bersihkan" => {
                a.today.clear();
                let all = self.today(a).iter().map(|n| n.id).collect();
                self.dismiss(all);
            }
            "izinkan" if self.denied => apps::open("ms-settings:privacy-notifications", ""),
            "izinkan" => a.change(|s| s.windows_notifications = true),
            "buka" => self.open(n as u32),
            "hapus" => self.dismiss(vec![n as u32]),
            "jangan-ganggu" => apps::open("ms-settings:notifications", ""),
            _ => {}
        }
        self.looked |= a.is_open(Page::Notifications);
        let _ = now;
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let Ok(news) = news.downcast::<News>() else { return };
        match *news {
            News::Access(true) => {
                self.denied = false;
                self.read(a);
            }
            News::Access(false) => {
                // Setelannya dikembalikan, supaya tidak tampak menyala padahal tidak ada yang bisa dibaca.
                self.denied = true;
                a.change(|s| s.windows_notifications = false);
                if a.options.is_some() {
                    explain(a.options_hwnd());
                }
            }
            News::List(found) => {
                self.busy = false;
                if let Some(found) = found {
                    self.arrived(a, found, now);
                }
            }
        }
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, _now: f64) {
        let on = a.set.windows_notifications;
        if on && !before.windows_notifications {
            self.ask(a);
        }
        if !on {
            (self.items, self.stamp, self.primed) = (vec![], None, false);
        }
    }

    fn opened(&mut self, a: &mut App, _now: f64) {
        self.looked = a.pointed();
    }
    fn selected(&mut self, _a: &mut App, _now: f64) {
        self.looked = true;
    }
    fn closed(&mut self, a: &mut App, _now: f64) {
        // Yang terlewat tetap ditandai bila halaman ini hanya tampil sendiri sebentar.
        if std::mem::take(&mut self.looked) {
            a.today.iter_mut().for_each(|e| e.missed = false);
        }
    }
    fn step(&mut self, a: &mut App, _now: f64) {
        self.looked |= a.is_open(Page::Notifications) && a.pointed();
    }
    fn second(&mut self, a: &mut App, now: f64) {
        if !a.set.windows_notifications || self.busy || cfg!(test) {
            return;
        }
        // Membaca daftarnya mahal, jadi hanya saat penandanya berubah; tanpa penanda, cukup sesekali.
        let stamp = notices::stamp();
        if self.primed && (if stamp.is_none() { now - self.checked < FALLBACK } else { stamp == self.stamp }) {
            return;
        }
        (self.stamp, self.checked) = (stamp, now);
        self.read(a);
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Notifikasi"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Notifikasi Windows");
        r.toggle("Teruskan ke notch", s.windows_notifications, |s, v| s.windows_notifications = v);
        r.note("Dibaca hanya di komputer ini dan tidak disimpan. Supaya notifikasi tidak muncul dobel, nyalakan \"Jangan ganggu\" di Windows; notifikasinya tetap masuk ke notch.");
        if !s.windows_notifications {
            return;
        }
        r.toggle("Munculkan sebagai peringatan", s.notification_popups, |s, v| s.notification_popups = v);
        r.toggle("Tampilkan isi notifikasi", s.notification_preview, |s, v| s.notification_preview = v);
        r.call("Jangan ganggu di Windows", "Buka", ("notifikasi", "jangan-ganggu", 0));
        let mut names: Vec<String> = self.today(a).iter().map(|n| n.app.clone()).chain(s.muted_apps.iter().cloned()).filter(|n| !n.is_empty()).collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        if names.is_empty() {
            return;
        }
        r.head("Aplikasi yang boleh muncul");
        for name in names {
            let on = !s.muted_apps.contains(&name);
            let app = name.clone();
            r.item(
                name,
                Editor::Switch {
                    on,
                    enabled: true,
                    set: Rc::new(move |s| {
                        s.muted_apps.retain(|m| *m != app);
                        if on {
                            s.muted_apps.push(app.clone());
                        }
                    }),
                },
            );
        }
    }
}

impl Notices {
    fn paint_line(&self, a: &App, ui: &mut Ui, l: &Line, row: Rect) {
        if let Some(n) = l.notice {
            ui.row(row, false, act("buka", n.id as i64));
            ui.tip(row, f("Buka {0}", &[&n.app]), false);
        } else if ui.over(row) {
            ui.g.fill(row, 10.0, ui.th.hover);
        }
        let mut r = row.inset(10.0, 0.0);
        let badge = r.cut_left(24.0);
        r.cut_left(12.0);
        let accent = ui.th.accent;
        match l.notice.filter(|n| !n.app_id.is_empty()) {
            Some(n) => {
                if let Some(p) = icons::get(&a.link(), "notifikasi", &format!("{}{}", apps::FOLDER, n.app_id), 44) {
                    ui.g.picture(&p, icons::inside(&p, badge.center(22.0, 22.0)), 0.0);
                }
            }
            None => ui.glyph(l.icon, rect(badge.x, badge.y, 17.0, badge.h), 17.0, if l.missed { ui.th.accent } else { ui.th.fg }),
        }
        if let Some(n) = l.notice {
            let b = rect(r.right() - 22.0, row.cy() - 13.0, 26.0, 26.0);
            ui.icon_button(b, "\u{E711}", 11.0, ui.th.fg, &t("Hapus notifikasi"), act("hapus", n.id as i64), true);
            r.cut_right(28.0);
        }
        let (hour, now) = (clock::hm(l.at), clock::local());
        let when = if clock::day_of(l.at) == clock::day_of(now) { hour } else { format!("{}, {hour}", clock::near_date(l.at, now)) };
        let (when, style) = if l.missed { (f("Terlewat, {0}", &[&when]), Txt::new(12.0, accent)) } else { (when, ui.dim(12.0)) };
        ui.text(&when, r.cut_right(ui.g.width(&when, style)), style.right());
        r.cut_right(8.0);
        if l.text.is_empty() {
            return ui.text(l.title, r, ui.plain(13.5));
        }
        ui.text(l.title, rect(r.x, row.y + 6.0, r.w, 18.0), ui.plain(13.5));
        ui.text(&l.text, rect(r.x, row.y + 24.0, r.w, 16.6), ui.dim(12.5));
    }
}

/// Saklar kecil di dalam notch.
pub fn switch(ui: &mut Ui, r: Rect, on: bool, act: Act) {
    ui.g.fill(r, 10.0, if on { ui.th.accent } else { ui.th.track });
    ui.g.dot(if on { r.right() - 10.0 } else { r.x + 10.0 }, r.cy(), 7.0, if on { ui.th.on_accent } else { ui.th.fg });
    ui.hit(r.inset(-4.0, -6.0), act);
}

/// Jendela Pengaturan tetap bisa digambar selagi penjelasannya terbuka.
fn explain(owner: HWND) {
    let owner = owner.0 as isize;
    std::thread::spawn(move || {
        let text = HSTRING::from(t("Windows belum memberi izin. Aktifkan akses notifikasi untuk aplikasi desktop di Pengaturan Windows."));
        unsafe { MessageBoxW(Some(HWND(owner as *mut _)), &text, w!("HanzDeck"), MB_OK | MB_ICONINFORMATION) };
    });
}

#[cfg(test)]
impl Notices {
    /// Notifikasi karangan; yang sebenarnya tidak pernah dibaca saat memotret.
    pub fn sample(&mut self) {
        let now = clock::local();
        let one = |id, app: &str, title: &str, text: &str, ago: i64| Notice { id, app: app.into(), app_id: format!("contoh.{}", app.to_lowercase()), title: title.into(), text: text.into(), at: now - ago * 60 };
        self.items = vec![one(2, "Outlook", "Undangan: Tinjauan desain", "Hari ini pukul 13.30 di ruang Melati", 2), one(1, "WhatsApp", "Rani", "Jadi ketemu jam 7 malam ini?", 4)];
        for n in &self.items {
            icons::sample(&format!("{}{}", apps::FOLDER, n.app_id), 44);
            icons::sample(&format!("{}{}", apps::FOLDER, n.app_id), 56);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: u32, app: &str, at: i64) -> Notice {
        Notice { id, app: app.into(), app_id: String::new(), title: "Judul".into(), text: String::new(), at }
    }

    #[test]
    fn yang_terlewat_ditandai_sampai_dilihat() {
        super::super::trial("terlewat", |a| {
            a.set.quiet_mode = true;
            a.announce(Alert { persistent: true, ..Alert::new("", "Timer selesai", "") }, 0.0);
            a.announce(Alert::new("", "Minum", ""), 0.0);
            assert_eq!((a.alerts_today().count(), a.missed(), a.alert.is_none()), (2, 1, true), "mode tenang tetap mencatat");
            a.with::<Notices>(|n, a| {
                n.opened(a, 0.0);
                n.closed(a, 0.0);
                assert_eq!(a.missed(), 1, "halamannya hanya tampil sendiri sebentar");
                n.selected(a, 0.0);
                n.closed(a, 0.0);
                assert_eq!(a.missed(), 0);
                n.act(a, "bersihkan", 0, 0.0);
                assert!(n.lines(a).is_empty());
            });
        });
    }

    #[test]
    fn notifikasi_baru_menjadi_kartu() {
        super::super::trial("kartu", |a| {
            a.set.windows_notifications = true;
            let now = clock::local();
            let arrive = |a: &mut App, all: Vec<Notice>| a.with::<Notices>(|n, a| n.arrived(a, all, 0.0));
            arrive(a, vec![notice(1, "Surat", now)]);
            assert!(a.alert.is_none(), "yang sudah ada sebelum HanzDeck berjalan tidak dimunculkan");
            arrive(a, vec![notice(2, "Obrolan", now), notice(1, "Surat", now)]);
            let card = a.alert.take().unwrap();
            assert_eq!((card.title.as_str(), card.click, card.logged), ("Judul", Some(("notifikasi", "buka", 2)), false));
            a.set.notification_preview = false;
            arrive(a, vec![notice(3, "Obrolan", now)]);
            let card = a.alert.take().unwrap();
            assert_eq!((card.title.as_str(), card.text.as_str()), ("Obrolan", "Notifikasi baru"));
            assert_eq!(a.part::<Notices>().unwrap().today(a).len(), 1);
            a.change(|s| s.windows_notifications = false);
            assert!(a.part::<Notices>().unwrap().items.is_empty(), "isinya tidak disimpan setelah dimatikan");
        });
    }

    #[test]
    fn hanya_yang_baru_dan_tidak_dibisukan_yang_dimunculkan() {
        let s = Settings { muted_apps: vec!["Permainan".into()], ..Default::default() };
        let fresh = vec![notice(6, "Obrolan", 1000), notice(5, "HanzDeck", 1000), notice(4, "Permainan", 999), notice(3, "Surat", 998), notice(2, "Kalender", 990), notice(1, "Obrolan", 985), notice(0, "Surat", 900)];
        assert_eq!(to_show(&s, fresh, 1000).iter().map(|n| n.id).collect::<Vec<_>>(), [2, 3, 6]);
    }
}
