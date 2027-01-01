//! Halaman kalender: sebulan dengan agenda hari yang dipilih, atau sepekan.
use super::{Calendar, NEW, color, first_day, link_of};
use crate::{
    Act, ScrollId,
    app::App,
    clock::{DAY, date, day_of, local, weekday},
    core::{
        agenda::{Event, month_days, week_start},
        culture::{capital, clock, day_text, habits, short_day},
        holidays::{self, Kind},
        tasks::{Task, schedule},
    },
    geom::{Rect, rect},
    gfx::{Line, Txt},
    lang::{f, t},
    parts::kit,
    theme::{Color, DEEP_RED, ORANGE, RED, WHITE, rgb},
    ui::Ui,
};

const GRAY: Color = rgb(0x8E8E93);

fn act(what: &'static str, n: i64) -> Act {
    Act::Part("kalender", what, n)
}
pub fn same_month(a: i64, b: i64) -> bool {
    let (a, b) = (date(a), date(b));
    (a.0, a.1) == (b.0, b.1)
}

/// Satu isi kolom di tampilan pekan: judul, jam, dan warnanya.
type Short = (String, String, Color);

impl Calendar {
    fn marks(&self, a: &App, day: i64) -> Vec<(&'static str, Kind)> {
        holidays::on(day, a.set.indonesian_holidays, a.set.international_days)
    }
    /// Warna kalender asal acaranya.
    fn ink_of(&self, a: &App, e: &Event) -> Color {
        a.set.calendars.iter().find(|c| c.id == e.source).map_or(GRAY, |c| color(c, a.th.light))
    }

    pub fn paint_page(&self, a: &App, ui: &mut Ui, r: Rect) {
        let week = a.set.calendar_week_view;
        let r = rect(24.0, r.y + 4.0, 652.0, 372.0 - 14.0 - r.y - 4.0);
        let heading = if week { self.week_name(a) } else { capital(&day_text(self.month * DAY, "MMMM yyyy")) };
        let wide = (ui.g.width(&heading, ui.strong(15.0)) + 1.0).max(150.0);
        kit::icon(ui, rect(r.x, r.y, 34.0, 30.0), "\u{E76B}", 15.0, &t("Sebelumnya"), act("geser", -1), true);
        ui.text(&heading, rect(r.x + 34.0, r.y, wide, 30.0), ui.strong(15.0).center());
        kit::icon(ui, rect(r.x + 34.0 + wide, r.y, 34.0, 30.0), "\u{E76C}", 15.0, &t("Berikutnya"), act("geser", 1), true);
        let mut x = r.right();
        for (label, chosen, what) in [("Pekan", week, act("pekan", 1)), ("Bulan", !week, act("pekan", 0))] {
            let label = t(label);
            let w = ui.g.width(&label, if chosen { ui.strong(13.0) } else { ui.plain(13.0) }) + 20.0;
            x -= w;
            kit::chip(ui, rect(x, r.y + 1.3, w, 27.3), &label, chosen, what);
        }
        let label = t("Hari ini");
        let w = ui.g.width(&label, ui.plain(13.0)) + 20.0;
        ui.text_button(rect(x - w, r.y + 1.3, w, 27.3), &label, act("kini", 0), true);

        let body = rect(r.x, r.y + 38.0, r.w, r.h - 38.0);
        if week { self.paint_week(a, ui, body) } else { self.paint_month(a, ui, body) }
    }

    fn week_name(&self, a: &App) -> String {
        let start = week_start(self.selected, first_day(&a.set));
        let end = start + 6;
        if same_month(start, end) && habits().day_first {
            format!("{} - {}", date(start).2, day_text(end * DAY, "d MMMM yyyy"))
        } else {
            format!("{} - {}", day_text(start * DAY, "d MMM"), day_text(end * DAY, "d MMM yyyy"))
        }
    }

    fn paint_month(&self, a: &App, ui: &mut Ui, r: Rect) {
        let days = month_days(self.month, first_day(&a.set));
        let tasks = a.tasks.between(days[0], days[41] + 1);
        let today = day_of(local());
        const WIDE: f32 = 48.0;
        for (i, day) in days[..7].iter().enumerate() {
            let c = if weekday(*day) == 0 { red(ui) } else { ui.th.dim };
            ui.text(&capital(&short_day(day * DAY)), rect(r.x + i as f32 * WIDE, r.y, WIDE, 16.0), Txt { color: c, ..ui.dim(12.0) }.center());
        }
        let grid = rect(r.x, r.y + 18.0, 7.0 * WIDE, r.h - 18.0);
        let tall = grid.h / 6.0;
        for (i, day) in days.iter().enumerate() {
            let cell = rect(grid.x + (i % 7) as f32 * WIDE, grid.y + (i / 7) as f32 * tall, WIDE, tall);
            self.paint_day(a, ui, cell, *day, today, &tasks);
        }
        self.paint_agenda(a, ui, rect(grid.right() + 22.0, r.y, r.w - grid.w - 22.0, r.h), today);
    }

    fn paint_day(&self, a: &App, ui: &mut Ui, r: Rect, day: i64, today: i64, tasks: &[&Task]) {
        let marks = self.marks(a, day);
        let (now, own) = (day == today, same_month(day, self.month));
        let is_red = weekday(day) == 0 || marks.iter().any(|m| m.1 == Kind::National);
        let share = if own { 1.0 } else { 0.55 };
        if day == self.selected {
            ui.g.fill(r, 10.0, ui.th.soft);
        }
        if ui.over(r) {
            ui.g.fill(r, 10.0, ui.th.hover);
        }
        let top = r.cy() - 16.5;
        let plain = Txt::new(13.5, ui.th.fg).center();
        let style = if now {
            ui.g.dot(r.cx(), top + 13.0, 13.0, if is_red { DEEP_RED } else { ui.th.accent }.fade(share));
            Txt { color: if is_red { WHITE } else { ui.th.on_accent }, ..plain }.bold()
        } else if is_red {
            Txt { color: red(ui), ..plain }.bold()
        } else {
            Txt { color: if own { ui.th.fg } else { ui.th.faint }, ..plain }
        };
        ui.text(&date(day).2.to_string(), rect(r.x, top, r.w, 26.0), Txt { color: style.color.fade(share), ..style });

        // Di bawah angkanya: garis libur, sampai tiga kalender, lalu satu titik untuk tugas.
        let mut dots: Vec<Color> = vec![];
        for e in self.on(day) {
            let c = self.ink_of(a, e);
            if c != GRAY && !dots.contains(&c) && dots.len() < 3 {
                dots.push(c);
            }
        }
        if tasks.iter().any(|t| t.done.is_none() && t.on(day)) {
            dots.push(ui.th.dim);
        }
        let mut x = r.cx() - (marks.len() as f32 * 12.0 + dots.len() as f32 * 8.0) / 2.0;
        for m in &marks {
            ui.g.fill(rect(x + 1.0, top + 28.5, 10.0, 4.0), 2.0, ink(ui, m.1).fade(share));
            x += 12.0;
        }
        for c in dots {
            ui.g.dot(x + 4.0, top + 30.5, 2.5, c.fade(share));
            x += 8.0;
        }
        if !marks.is_empty() {
            ui.tip(r, marks.iter().map(|m| format!("{}  ·  {}", t(m.1.name()), t(m.0))).collect::<Vec<_>>().join("\n"), false);
        }
        ui.hit(r, act("pilih", day));
    }

    /// Nama hari yang dipilih, keterangan warnanya, agendanya, dan kolom untuk menambah tugas.
    fn paint_agenda(&self, a: &App, ui: &mut Ui, r: Rect, today: i64) {
        let y = kit::line(ui, &capital(&day_text(self.selected * DAY, "dddd, d MMMM")), r.x + 8.0, r.y, r.w - 8.0, ui.strong(15.0)) + 7.0;
        let (mut x, mut top, mut tall) = (r.x + 8.0, y, 0.0);
        for kind in Kind::ALL {
            if !if kind == Kind::International { a.set.international_days } else { a.set.indonesian_holidays } {
                continue;
            }
            let name = t(kind.name());
            let w = ui.g.width(&name, ui.dim(11.5));
            if x + 10.0 + w > r.right() {
                (x, top) = (r.x + 8.0, top + 15.3);
            }
            ui.g.dot(x + 3.0, top + 7.65, 3.0, ink(ui, kind));
            ui.text(&name, rect(x + 10.0, top, w, 15.3), ui.dim(11.5));
            (x, tall) = (x + 10.0 + w + 9.0, top + 15.3 - y);
        }
        let entry = rect(r.x, r.bottom() - 42.0, r.w, 42.0);
        a.paint_entry(ui, entry, NEW, &t("Tambah tugas di tanggal ini"), act("tambah", 0));

        let list = rect(r.x, y + tall + 9.0, r.w, entry.y - 8.0 - (y + tall + 9.0));
        let (marks, events) = (self.marks(a, self.selected), self.on(self.selected).collect::<Vec<_>>());
        let tasks: Vec<&Task> = a.tasks.between(self.selected, self.selected + 1).into_iter().filter(|t| t.on(self.selected)).collect();
        if marks.is_empty() && events.is_empty() && tasks.is_empty() {
            return ui.text(&t("Tidak ada agenda."), rect(list.x + 8.0, list.y + 2.0, list.w, 17.3), ui.dim(13.0));
        }
        ui.scroll(list, ScrollId::Part("kalender"), |ui, r| {
            let mut y = r.y;
            for (name, kind) in &marks {
                let name = t(name);
                let title = ui.strong(13.5).wrap().top();
                let h = ui.g.measure(&name, title, r.w - 32.0).1.max(18.0);
                let band = rect(r.x + 8.0, y, r.w - 14.0, h + 26.0);
                ui.g.fill(band, 9.0, ui.th.soft);
                ui.g.fill(rect(band.x, band.y, 3.0, band.h), 1.5, ink(ui, *kind));
                ui.text(&name, rect(band.x + 13.0, y + 5.0, r.w - 32.0, h), title);
                ui.text(&t(kind.name()), rect(band.x + 13.0, y + 5.0 + h, r.w - 32.0, 16.0), ui.dim(12.0));
                y += band.h + 6.0;
            }
            for (i, e) in events.iter().enumerate() {
                let row = rect(r.x, y, r.w, 44.0);
                self.paint_event(a, ui, row, e, i, today);
                y += 44.0;
            }
            for task in &tasks {
                self.paint_task(ui, rect(r.x, y, r.w, 38.0), task);
                y += 38.0;
            }
            y - r.y
        });
    }

    fn paint_event(&self, a: &App, ui: &mut Ui, r: Rect, e: &Event, i: usize, today: i64) {
        let time = if e.all_day {
            t("Seharian")
        } else if day_of(e.start) == day_of(e.end) {
            format!("{} - {}", clock(e.start), clock(e.end))
        } else {
            f("Mulai {0}", &[&schedule(None, Some(e.start), false, today * DAY)])
        };
        if ui.over(r) {
            ui.g.fill(r, 10.0, ui.th.hover);
        }
        ui.g.dot(r.x + 14.0, r.cy(), 4.0, self.ink_of(a, e));
        let text = rect(r.x + 28.0, r.y + 5.0, r.w - 38.0, 34.0);
        let y = kit::line(ui, &e.title, text.x, text.y, text.w, ui.plain(13.5));
        kit::line(ui, &if e.place.is_empty() { time } else { format!("{time}, {}", e.place) }, text.x, y, text.w, ui.dim(12.0));
        let source = a.set.calendars.iter().find(|c| c.id == e.source);
        ui.tip(r, source.map_or(e.title.clone(), |s| format!("{}\n{}", e.title, s.name)), false);
        if link_of(e).is_some() {
            ui.hit(r, act("tautan", i as i64));
        }
    }

    fn paint_task(&self, ui: &mut Ui, r: Rect, task: &Task) {
        let done = task.done.is_some();
        if ui.over(r) {
            ui.g.fill(r, 10.0, ui.th.hover);
        }
        ui.check(rect(r.x + 4.0, r.cy() - 14.0, 28.0, 28.0), done, Act::Done(task.id, !done));
        let mut text = rect(r.x + 36.0, r.y, r.w - 46.0, r.h);
        let time = task.time_on(self.selected);
        if !time.is_empty() {
            let w = ui.g.width(&time, ui.dim(13.0)) + 1.0;
            ui.text(&time, text.cut_right(w), ui.dim(13.0));
        }
        if let Some(repeat) = task.repeat.filter(|_| !done) {
            let b = text.cut_right(20.0);
            ui.glyph("\u{E8EE}", rect(b.x + 8.0, b.y, 12.0, b.h), 12.0, ui.th.dim);
            ui.tip(b, repeat.text(), false);
        }
        let style = if done { ui.faint(13.5) } else { ui.plain(13.5) };
        ui.text(&task.title, text, style);
        if done {
            let w = ui.g.width(&task.title, style).min(text.w);
            ui.g.line((text.x, text.cy() + 1.0), (text.x + w, text.cy() + 1.0), ui.th.faint, 1.0);
        }
    }

    fn paint_week(&self, a: &App, ui: &mut Ui, r: Rect) {
        const MOST: usize = 5;
        let (start, today) = (week_start(self.selected, first_day(&a.set)), day_of(local()));
        for i in 0..7 {
            let day = start + i;
            let card = rect(r.x + i as f32 * r.w / 7.0 + 2.0, r.y, r.w / 7.0 - 4.0, r.h);
            ui.g.fill(card, 10.0, if day == today { ui.th.soft } else { ui.th.wash });
            if ui.over(card) {
                ui.g.fill(card, 10.0, ui.th.hover);
            }
            ui.hit(card, act("buka", day));
            let marks = self.marks(a, day);
            let mut style = if day == today { ui.strong(13.0) } else { ui.dim(13.0) };
            if weekday(day) == 0 || marks.iter().any(|m| m.1 == Kind::National) {
                style.color = red(ui);
            } else if day == today && !ui.th.light {
                style.color = ui.th.accent;
            }
            ui.text(&format!("{} {}", capital(&short_day(day * DAY)), date(day).2), rect(card.x, card.y + 6.0, card.w, 17.3), style.center());

            let mut all: Vec<Short> = marks.iter().map(|m| (t(m.0), t(m.1.name()), ink(ui, m.1))).collect();
            all.extend(self.on(day).map(|e| (e.title.clone(), if e.all_day { String::new() } else { clock(e.start) }, self.ink_of(a, e))));
            all.extend(a.tasks.between(day, day + 1).into_iter().filter(|t| t.done.is_none() && t.on(day)).map(|t| (t.title.clone(), t.time_on(day), ui.th.dim)));
            let (mut y, shown) = (card.y + 12.0 + ui.g.snap(17.3), if all.len() > MOST { MOST - 1 } else { MOST });
            for (title, time, c) in all.iter().take(shown) {
                y += 5.0;
                let x = card.x + 17.0;
                let w = card.w - 21.0;
                let top = y;
                ui.g.dot(card.x + 8.0, y + 9.0, 3.0, *c);
                if !time.is_empty() {
                    y = kit::line(ui, time, x, y, w, ui.dim(11.5));
                }
                let name = ui.plain(12.5).wrap().top().line(Line::Block(16.0));
                let h = ui.g.measure(title, name, w).1.min(32.0);
                ui.g.paragraph(title, rect(x, y, w, h), name);
                y += h;
                ui.tip(rect(card.x, top, card.w, y - top), if time.is_empty() { title.clone() } else { format!("{time}  {title}") }, false);
            }
            if all.len() > shown {
                ui.text(&f("+{0} lagi", &[&(all.len() - shown)]), rect(card.x + 15.0, y + 4.0, card.w - 15.0, 16.0), ui.dim(12.0));
            }
        }
    }
}

fn red(ui: &Ui) -> Color {
    if ui.th.light { DEEP_RED } else { RED }
}
fn ink(ui: &Ui, kind: Kind) -> Color {
    match kind {
        Kind::National => red(ui),
        Kind::Leave => ORANGE,
        Kind::International => rgb(0xAD82FF),
    }
}
