//! Hari ini sekilas: dua widget pilihan, acara dan tugas pekan ini, dan notifikasi terbaru. Juga mencatat riwayat baterai.
use super::{Part, calendar::Calendar, kit, notices::Notices, widget_art as art};
use crate::{
    Act, Page, ScrollId,
    app::App,
    clock::{DAY, day_of, local, unix_ms},
    core::culture::{capital, clock, day_text, plain_day},
    geom::{Rect, rect},
    gfx::Txt,
    lang::t,
    settings::{Store, WidgetKind, WidgetSize},
    theme::Color,
    ui::Ui,
};
use serde::{Deserialize, Serialize};

/// Baterai pada satu saat.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Power {
    /// Jam setempat, detik sejak 1970.
    pub at: i64,
    pub percent: u8,
    pub plugged: bool,
}

pub struct Today {
    power: Vec<Power>,
    checked: i64,
}

const CARD: f32 = 168.0;
const LINE: f32 = 29.0;

/// Satu rencana di daftar pekan ini.
struct Plan {
    order: i64,
    day: i64,
    title: String,
    time: String,
    /// Warna kalendernya; tugas tidak punya.
    color: Option<Color>,
}
/// Satu kabar: kapan, isinya, dan yang dibuka saat diklik.
struct Fresh {
    at: i64,
    text: String,
    open: Act,
}

fn page(p: Page) -> Act {
    Act::Part("app", "halaman", p as i64)
}

impl Today {
    pub fn new(store: &Store) -> Today {
        Today { power: store.load("baterai.json"), checked: 0 }
    }
    /// Riwayat baterai 24 jam terakhir.
    pub fn power(&self) -> &Vec<Power> {
        &self.power
    }
    /// Dicatat berkala, dan langsung saat pengisi daya dipasang atau dilepas. Benar bila ada titik baru.
    fn note(&mut self, percent: u8, plugged: bool, now: i64) -> bool {
        if self.power.last().is_some_and(|l| l.plugged == plugged && (0..600).contains(&(now - l.at))) {
            return false;
        }
        self.power.retain(|p| p.at >= now - DAY && p.at <= now);
        self.power.push(Power { at: now, percent, plugged });
        true
    }

    /// Tujuh hari mulai hari ini, menurut waktunya.
    fn plans(a: &App, now: i64) -> Vec<Plan> {
        let (today, mut all) = (day_of(now), vec![]);
        for day in today..today + 7 {
            if let Some(c) = a.part::<Calendar>() {
                all.extend(c.on(day).filter(|e| e.all_day || e.end > now).map(|e| Plan {
                    order: if e.all_day { day * DAY } else { e.start },
                    day,
                    title: e.title.clone(),
                    time: if e.all_day { t("Seharian") } else { clock(e.start) },
                    color: art::source_color(a, &e.source),
                }));
            }
            for task in a.tasks.between(day, day + 1).into_iter().filter(|t| t.done.is_none()) {
                let when = task.when().unwrap_or(day * DAY);
                all.push(Plan { order: if task.all_day { day * DAY } else { when }, day, title: task.title.clone(), time: if task.all_day { t("Seharian") } else { clock(when) }, color: None });
            }
        }
        all.sort_by_key(|p| p.order);
        all
    }
    /// Notifikasi Windows dan peringatan KCG Notch hari ini, terbaru lebih dulu.
    fn news(a: &App) -> Vec<Fresh> {
        let preview = a.set.notification_preview;
        let join = |title: &str, text: &str| if text.is_empty() { title.to_owned() } else { format!("{title}: {text}") };
        let mut all: Vec<Fresh> = a.alerts_today().map(|e| Fresh { at: e.at, text: join(&e.title, &e.text), open: page(Page::Notifications) }).collect();
        if let Some(n) = a.part::<Notices>() {
            all.extend(n.today(a).into_iter().map(|n| Fresh {
                at: n.at,
                text: if preview { join(&n.title, &n.text.replace('\n', " ")) } else { join(&n.app, &t("Notifikasi baru")) },
                open: Act::Part("notifikasi", "buka", n.id as i64),
            }));
        }
        all.sort_by_key(|n| -n.at);
        all.truncate(4);
        all
    }

    fn list(a: &App, ui: &mut Ui, r: Rect, now: i64) -> f32 {
        let (mut plans, news) = (Today::plans(a, now), Today::news(a));
        // Keduanya terlihat tanpa digulir selama isinya tidak banyak.
        plans.truncate(match news.len() {
            0 => 5,
            1 => 4,
            _ => 3,
        });
        let mut y = heading(ui, r, r.y, "Pekan ini", Page::Calendar);
        if plans.is_empty() {
            y = quiet(ui, r, y, "Belum ada acara atau tugas pekan ini.");
        }
        for p in &plans {
            let day = match p.day - day_of(now) {
                0 => t("Hari ini"),
                1 => t("Besok"),
                _ => capital(&plain_day(p.day * DAY, "ddd d")),
            };
            let mark = Some(p.color.unwrap_or(ui.th.accent));
            y = line(ui, rect(r.x, y, r.w, LINE), mark, &p.title, &format!("{day}, {}", p.time), page(if p.color.is_some() { Page::Calendar } else { Page::Tasks }));
        }
        y = heading(ui, r, y + 8.0, "Notifikasi terbaru", Page::Notifications);
        if news.is_empty() {
            y = quiet(ui, r, y, "Belum ada notifikasi hari ini.");
        }
        for n in news {
            y = line(ui, rect(r.x, y, r.w, LINE), None, &n.text, &clock(n.at), n.open);
        }
        y - r.y
    }
}

fn heading(ui: &mut Ui, r: Rect, y: f32, text: &str, to: Page) -> f32 {
    let b = rect(r.x, y, r.w, 24.0);
    ui.row(b, false, page(to));
    ui.text(&t(text), b.inset(10.0, 0.0), ui.dim(12.5).bold());
    b.bottom()
}
fn quiet(ui: &Ui, r: Rect, y: f32, text: &str) -> f32 {
    ui.text(&t(text), rect(r.x + 10.0, y + 3.0, r.w - 10.0, 17.3), ui.faint(13.0));
    y + 25.3
}
fn line(ui: &mut Ui, r: Rect, mark: Option<Color>, title: &str, side: &str, open: Act) -> f32 {
    ui.row(r, false, open);
    let mut at = r.inset(10.0, 0.0);
    let w = ui.g.width(side, ui.dim(12.0));
    ui.text(side, at.cut_right(w), ui.dim(12.0).right());
    at.cut_right(10.0);
    if let Some(c) = mark {
        ui.g.fill(at.cut_left(4.0).center(4.0, 17.0), 2.0, c);
        at.cut_left(10.0);
    }
    ui.text(title, at, Txt { wrap: false, ..ui.plain(13.5) });
    r.bottom()
}

impl Part for Today {
    fn name(&self) -> &'static str {
        "hariini"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Today)
    }
    fn height(&self, _a: &App) -> f32 {
        50.0 + 6.0 + 32.0 + CARD + 16.0
    }
    fn spare(&self, _a: &App) -> f32 {
        8.0
    }

    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        let now = local();
        let y = kit::line(ui, &capital(&day_text(now, "dddd, d MMMM")), 28.0, r.y + 6.0, 342.0, ui.strong(16.0)) + 10.0;
        for (i, kind) in a.set.today_widgets.iter().take(2).enumerate() {
            let card = rect(24.0 + i as f32 * (CARD + 10.0), y, CARD, CARD);
            let mut face = card;
            if let Some(to) = art::page_of(*kind) {
                let open = page(to);
                // Kartunya sedikit mengecil selama ditekan.
                if ui.pressed.as_ref() == Some(&open) && ui.over(card) {
                    face = card.inset(2.5, 2.5);
                }
                ui.hit(card, open);
            }
            ui.g.fill(face, 18.0, ui.th.soft);
            art::paint(a, ui, *kind, WidgetSize::Small, None, card);
        }
        let list = rect(388.0, r.y + 6.0, 300.0, r.bottom() - 16.0 - r.y - 6.0);
        ui.scroll(list, ScrollId::Part("hariini"), |ui, r| Today::list(a, ui, rect(r.x, r.y, r.w - 12.0, r.h), now));
    }

    fn opened(&mut self, a: &mut App, _now: f64) {
        if a.set.today_widgets.contains(&WidgetKind::Weather) {
            a.ensure_weather(false);
        }
    }

    /// Tombol di widget timer; yang diatur adalah penghitung yang sedang berjalan.
    fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
        let (unix, plan) = (unix_ms(), a.plan());
        let s = &mut a.timers;
        let pomodoro = !s.timer.active() && s.pomodoro.clock.active();
        let watch = !s.timer.active() && !pomodoro && s.stopwatch.active();
        match what {
            "jalan" if watch => s.stopwatch.toggle(unix),
            "jalan" => {
                let clock = if pomodoro { &mut s.pomodoro.clock } else { &mut s.timer };
                if clock.running() { clock.pause(unix) } else { clock.start(unix) }
            }
            "ulang" if pomodoro => s.pomodoro.reset(&plan),
            "ulang" if watch => s.stopwatch = Default::default(),
            "ulang" => s.timer.reset(),
            "menit" => {
                s.timer.reset();
                s.timer.length = n.clamp(1, 1440) * 60_000;
                s.timer.start(unix);
            }
            _ => return,
        }
        a.store().save("waktu.json", &a.timers);
    }

    fn second(&mut self, a: &mut App, _now: f64) {
        let now = local();
        if let (Some(percent), true) = (a.stats.battery, (now - self.checked).abs() >= 20) {
            self.checked = now;
            if self.note(percent, a.stats.plugged, now) {
                a.store().save("baterai.json", &self.power);
            }
        }
        if a.is_open(Page::Today) && a.set.today_widgets.contains(&WidgetKind::Weather) {
            a.ensure_weather(false);
        }
    }
}

#[cfg(test)]
impl Today {
    /// Riwayat baterai karangan: turun, diisi lagi, lalu sempat mati.
    pub fn sample(&mut self) {
        let now = local();
        // Turun sejak pagi, sempat diisi, lalu ada jeda saat komputer mati.
        let level = |i: i64| match i {
            0..40 => 92 - i,
            40..100 => 45 + (i - 78) * 2,
            _ => 89 - (i - 100) / 2,
        };
        self.power = (0..138).filter(|i| !(40..79).contains(i)).map(|i| Power { at: now - (138 - i) * 600, percent: level(i) as u8, plugged: (79..100).contains(&i) }).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{core::quick, lang};

    #[test]
    fn riwayat_baterai_berkala_dan_saat_pengisi_daya_berganti() {
        let mut p = Today { power: vec![], checked: 0 };
        let now = 1_000_000;
        assert!(p.note(80, false, now) && !p.note(79, false, now + 599) && p.note(79, false, now + 600));
        assert!(p.note(79, true, now + 610), "pengisi dayanya baru dipasang");
        assert!(p.note(90, true, now + 610 + DAY) && p.power.len() == 2, "yang lebih dari sehari dibuang");
        assert!(p.note(50, true, now), "jam komputernya dimundurkan");
        assert_eq!(p.power.len(), 1);
    }

    #[test]
    fn rencana_sepekan_terurut_dan_diberi_warna() {
        let _bahasa = lang::only("id");
        let mut a = App::trial("hari-ini");
        a.with::<Calendar>(|c, a| c.sample(a));
        let now = day_of(local()) * DAY + 8 * 3600;
        for s in ["Lapor pajak besok jam 9", "Siram tanaman hari ini", "Liburan 20 hari lagi", "Tanpa jadwal"] {
            a.tasks.add(quick::task(s, now), now);
        }
        let all = Today::plans(&a, now);
        let show: Vec<(&str, &str, bool)> = all.iter().map(|p| (p.title.as_str(), p.time.as_str(), p.color.is_some())).take(6).collect();
        assert_eq!(
            show,
            [
                ("Siram tanaman", "Seharian", false),
                ("Rapat mingguan", "09.00", true),
                ("Tinjauan desain", "13.30", true),
                ("Libur bersama", "Seharian", true),
                ("Lapor pajak", "09.00", false),
                ("Ulang tahun Ibu", "18.00", true),
            ]
        );
        assert!(all.iter().all(|p| p.title != "Liburan" && p.title != "Tanpa jadwal"));
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn tombol_timer_mengatur_yang_sedang_berjalan() {
        let mut a = App::trial("hari-ini-timer");
        a.order(("hariini", "menit", 25));
        assert!(a.timers.timer.running() && a.timers.timer.length == 25 * 60_000);
        a.order(("hariini", "jalan", 0));
        assert!(a.timers.timer.active() && !a.timers.timer.running());
        a.order(("hariini", "ulang", 0));
        assert!(!a.timers.timer.active());
        a.timers.stopwatch.toggle(unix_ms() - 5000);
        a.order(("hariini", "jalan", 0));
        assert!(!a.timers.timer.active() && !a.timers.stopwatch.running() && a.timers.stopwatch.active());
        a.order(("hariini", "ulang", 0));
        assert!(!a.timers.stopwatch.active());
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
