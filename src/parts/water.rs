//! Air minum: catatan hari ini, grafik sepekan, dan pengingatnya.
use super::{Part, kit};
use crate::{
    Act, Page,
    app::{Alert, App},
    clock::{DAY, day_of, local},
    core::{
        culture::{capital, clock, day_text, short_day},
        water::{Plan, Water, volume},
    },
    geom::{Rect, rect},
    gfx::Txt,
    lang::{f, t},
    settings::{Settings, Store, WaterStyle},
    ui::Ui,
};

pub struct Drink {
    log: Water,
    /// Minum atau pengingat terakhir hari ini.
    last: Option<i64>,
    snooze: Option<i64>,
    day: i64,
}

const SNOOZE: i64 = 10;

impl Drink {
    pub fn new(store: &Store) -> Drink {
        let (log, now): (Water, i64) = (store.load("air.json"), local());
        Drink { last: log.last(now), log, snooze: None, day: day_of(now) }
    }
    pub fn total(&self) -> i32 {
        self.log.total(day_of(local()))
    }
    /// 0 sampai 1.
    pub fn progress(&self, s: &Settings) -> f32 {
        (self.total() as f32 / s.water_goal as f32).min(1.0)
    }
    pub fn next(&self, s: &Settings, now: i64) -> Option<i64> {
        let plan = Plan { goal: s.water_goal, remind: s.water_remind, minutes: s.water_interval, from: s.water_from, to: s.water_to };
        plan.next(now, self.last, self.snooze, self.log.total(day_of(now)))
    }
    fn reload(&mut self, now: i64) {
        (self.last, self.day) = (self.log.last(now), day_of(now));
    }
}

fn act(what: &'static str, n: i64) -> Act {
    Act::Part("air", what, n)
}

impl Part for Drink {
    fn name(&self) -> &'static str {
        "air"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Water)
    }
    fn height(&self, _a: &App) -> f32 {
        262.0
    }

    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        let (s, now, total) = (&a.set, local(), self.total());
        let r = rect(34.0, r.y + 4.0, 638.0, 262.0 - 18.0 - r.y - 4.0);
        let of = f("dari {0}", &[&volume(s.water_goal)]);
        let left = if s.water_style == WaterStyle::Ring {
            let ring = rect(r.x, r.cy() - 73.0, 146.0, 146.0);
            ui.g.ring(ring, self.progress(s), ui.th.accent, ui.th.track);
            let y = kit::line(ui, &volume(total), ring.x, ring.cy() - 26.0, ring.w, ui.strong(26.0).center());
            kit::line(ui, &of, ring.x, y, ring.w, ui.dim(13.0).center());
            146.0
        } else {
            self.glasses(s, ui, r, total, &of);
            176.0
        };
        let side = rect(r.x + left + 30.0, r.y, r.w - left - 30.0, r.h);
        let head = if total >= s.water_goal { t("Target hari ini tercapai") } else { f("Kurang {0} lagi", &[&volume(s.water_goal - total)]) };
        let y = kit::line(ui, &head, side.x, side.y, side.w, ui.strong(17.0));
        let next = match self.next(s, now) {
            Some(at) if day_of(at) == day_of(now) => f("Pengingat berikutnya {0}", &[&clock(at)]),
            Some(at) => f("Pengingat berikutnya {0}", &[&f("besok {0}", &[&clock(at)])]),
            None => t("Pengingat mati. Nyalakan di Pengaturan."),
        };
        let y = kit::line(ui, &next, side.x, y + 2.0, side.w, ui.dim(13.0)) + 10.0;
        let mut x = kit::primary(ui, side.x, y, &format!("+ {}", volume(s.water_glass)), act("tambah", s.water_glass as i64));
        for ml in [100, 350, 500].into_iter().filter(|ml| *ml != s.water_glass) {
            x = kit::soft(ui, x + 6.0, y, &volume(ml), 10.0, act("tambah", ml as i64));
        }
        kit::icon(ui, rect(x + 4.0, y + 0.5, 34.0, 30.0), "\u{E7A7}", 15.0, &t("Batalkan catatan terakhir"), act("batal", 0), total > 0);
        self.chart(s, ui, rect(side.x, side.bottom() - 95.0, side.w, 95.0), now);
    }

    fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
        let now = local();
        match what {
            "tambah" => {
                self.log.add(n as i32, now);
                (self.last, self.snooze) = (Some(now), None);
            }
            "batal" => {
                if !self.log.undo(now) {
                    return;
                }
                self.reload(now);
            }
            "kosongkan" => {
                self.log.clear_day(now);
                self.reload(now);
            }
            "tunda" => return self.snooze = Some(now + SNOOZE * 60),
            _ => return,
        }
        a.store().save("air.json", &self.log);
    }

    fn second(&mut self, a: &mut App, now: f64) {
        let at = local();
        if self.day != day_of(at) {
            self.snooze = None;
            self.reload(at);
            a.refresh();
        }
        let s = &a.set;
        if !s.water_remind || self.next(s, at).is_none_or(|next| next > at) {
            return;
        }
        (self.last, self.snooze) = (Some(at), None);
        let alert = Alert {
            persistent: s.water_repeat,
            repeat_sound: s.water_repeat,
            desktop: s.water_desktop,
            actions: vec![(format!("+ {}", volume(s.water_glass)), ("air", "tambah", s.water_glass as i64)), (f("Tunda {0} menit", &[&SNOOZE]), ("air", "tunda", 0))],
            ..Alert::new("\u{EB42}", t("Waktunya minum"), f("Baru {0} dari {1} hari ini.", &[&volume(self.total()), &volume(s.water_goal)]))
        };
        a.announce(alert, now);
    }
}

impl Drink {
    /// Satu gelas untuk setiap kali minum; yang penuh membatalkan catatan terakhir bila diklik.
    fn glasses(&self, s: &Settings, ui: &mut Ui, r: Rect, total: i32, of: &str) {
        let count = ((s.water_goal + s.water_glass - 1) / s.water_glass).min(12);
        let full = (total / s.water_glass).min(count);
        let (wide, tall, across) = (28.8, 35.8, 6);
        let rows = (count + across - 1) / across;
        let y = r.cy() - (61.9 + rows as f32 * tall) / 2.0;
        let y = kit::line(ui, &volume(total), r.x, y, 176.0, ui.strong(26.0));
        let y = kit::line(ui, of, r.x, y, 176.0, ui.dim(13.0)) + 10.0;
        for i in 0..count {
            let b = rect(r.x + (i % across) as f32 * wide, y + (i / across) as f32 * tall, 27.8, 33.8);
            let (has, what) = (i < full, if i < full { act("batal", 0) } else { act("tambah", s.water_glass as i64) });
            if ui.over(b) {
                ui.g.fill(b, 10.0, ui.th.hover);
            }
            glass(ui, b.x + 3.0, b.y + 3.0, has);
            ui.tip(b, if has { t("Batalkan catatan terakhir") } else { f("Tambah {0}", &[&volume(s.water_glass)]) }, false);
            ui.hit(b, what);
        }
    }

    /// Kolom per hari dengan garis target; kolom terakhir adalah hari ini.
    fn chart(&self, s: &Settings, ui: &mut Ui, r: Rect, now: i64) {
        const PLOT: f32 = 74.0;
        let days = self.log.week(now);
        let label = volume(s.water_goal);
        let small = ui.dim(11.5);
        let wide = (r.w - ui.g.width(&label, small) - 6.0) / 7.0;
        let most = days.iter().map(|d| d.1).max().unwrap_or(0).max(s.water_goal) as f32 * 1.02;
        let (scale, floor) = ((PLOT - 16.0) / most, r.y + PLOT);
        ui.g.fill(rect(r.x, floor - 1.0, wide * 7.0, 1.0), 0.0, ui.th.track);
        for (i, (day, ml)) in days.into_iter().enumerate() {
            let (cell, today) = (rect(r.x + i as f32 * wide, r.y, wide, PLOT), i == 6);
            if ml > 0 {
                let h = (ml as f32 * scale).max(3.0);
                let (k, x, y) = (h.min(4.0), cell.cx() - 7.0, floor - h);
                let c = if today { ui.th.accent } else { ui.th.faint.fade(0.6) };
                ui.g.shape(&format!("M0,{h} L0,{k} A{k},{k} 0 0 1 {k},0 L{},0 A{k},{k} 0 0 1 14,{k} L14,{h} Z", 14.0 - k), x, y, 1.0, c);
            }
            let name = if today { t("Hari ini") } else { capital(&short_day(day * DAY)) };
            ui.text(&name, rect(cell.x - 6.0, floor + 5.0, wide + 12.0, 16.0), if today { Txt { color: ui.th.fg, ..small } } else { small }.center());
            ui.tip(cell, format!("{}: {}", capital(&day_text(day * DAY, "dddd, d MMM")), volume(ml)), true);
        }
        let y = s.water_goal as f32 * scale;
        let mut x = r.x;
        while x < r.x + wide * 7.0 {
            ui.g.fill(rect(x, floor - y - 0.75, 6.0f32.min(r.x + wide * 7.0 - x), 1.5), 0.0, ui.th.dim);
            x += 10.5;
        }
        ui.text(&label, rect(r.x + wide * 7.0 + 6.0, floor - (y - 8.0).max(0.0) - 15.3, 90.0, 15.3), small);
    }

    #[cfg(test)]
    pub fn sample(&mut self) {
        let now = local();
        let noon = day_of(now) * DAY + 12 * 3600;
        self.log = Water { log: [1500, 2250, 1250, 2000, 750, 1750].into_iter().enumerate().map(|(i, ml)| (noon - (6 - i as i64) * DAY, ml)).chain([(now - 60, 1000), (now, 250)]).collect() };
        self.reload(now);
    }
}

/// Gelas selebar 21, dengan sudut bawah yang melengkung.
fn glass(ui: &Ui, x: f32, y: f32, full: bool) {
    // Lengkung sudutnya: dua kurva kuadrat kecil.
    let bend = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| {
        (0..=4).map(move |i| {
            let k = i as f32 / 4.0;
            let mix = |a: f32, b: f32, c: f32| (1.0 - k) * (1.0 - k) * a + 2.0 * k * (1.0 - k) * b + k * k * c;
            (mix(a.0, b.0, c.0), mix(a.1, b.1, c.1))
        })
    };
    let points: Vec<(f32, f32)> = [(1.0, 1.0), (21.0, 1.0)].into_iter().chain(bend((18.6, 25.0), (18.4, 27.0), (16.4, 27.0))).chain(bend((5.6, 27.0), (3.6, 27.0), (3.4, 25.0))).chain([(1.0, 1.0)]).map(|p| (x + p.0, y + p.1)).collect();
    if full {
        let d: String = points.iter().enumerate().map(|(i, p)| format!("{}{},{} ", if i == 0 { 'M' } else { 'L' }, p.0, p.1)).collect();
        ui.g.shape(&(d + "Z"), 0.0, 0.0, 1.0, ui.th.accent);
    }
    ui.g.curve(&points, if full { ui.th.accent } else { ui.th.faint }, 1.6);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drink(a: &mut App, f: impl FnOnce(&mut Drink, &mut App)) {
        a.with::<Drink>(f);
    }

    #[test]
    fn mencatat_membatalkan_dan_mengosongkan() {
        let mut a = App::trial("air");
        for ml in [250, 500] {
            a.order(("air", "tambah", ml));
        }
        let total = |a: &App| a.part::<Drink>().unwrap().total();
        assert_eq!((total(&a), a.part::<Drink>().unwrap().progress(&a.set)), (750, 0.375));
        a.order(("air", "batal", 0));
        assert_eq!(total(&a), 250);
        let again = Drink::new(a.store());
        assert_eq!((again.total(), again.last.is_some()), (250, true), "tersimpan di disk");
        a.order(("air", "kosongkan", 0));
        assert_eq!((total(&a), a.part::<Drink>().unwrap().last), (0, None));
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn diingatkan_sekali_lalu_bisa_ditunda_atau_dijawab() {
        let mut a = App::trial("air-ingat");
        let at = local();
        // Jam aktifnya dibuat sepanjang hari, supaya tes ini tidak bergantung pada jam berapa dijalankan.
        (a.set.water_remind, a.set.water_from, a.set.water_to, a.set.water_interval, a.set.water_repeat) = (true, 0, 24, 15, true);
        drink(&mut a, |d, _| d.last = Some(at - 3600));
        if day_of(at - 3600) != day_of(at) || day_of(at + 1200) != day_of(at) {
            return; // dekat tengah malam, pengingatnya memang pindah ke besok
        }
        drink(&mut a, |d, a| d.second(a, 0.0));
        let alert = a.alert.clone().unwrap();
        assert_eq!((alert.title.as_str(), alert.text.as_str()), ("Waktunya minum", "Baru 0 ml dari 2 L hari ini."));
        assert!(alert.persistent && alert.repeat_sound && !alert.desktop);
        assert_eq!(alert.actions.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["+ 250 ml", "Tunda 10 menit"]);
        a.alert = None;
        drink(&mut a, |d, a| d.second(a, 0.0));
        assert!(a.alert.is_none(), "yang berikutnya baru setelah jaraknya lewat");
        a.order(("air", "tunda", 0));
        assert_eq!(a.part::<Drink>().unwrap().next(&a.set, at).map(|n| (n - at) / 60), Some(10));
        a.order(("air", "tambah", 250));
        assert_eq!(a.part::<Drink>().unwrap().next(&a.set, at).map(|n| (n - at) / 60), Some(15));
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
