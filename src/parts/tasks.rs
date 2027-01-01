//! Pengingat tugas: saat mulai, saat tenggat, dan jam pengingat untuk yang seharian. Halamannya ada di `pages::daily`.
use super::Part;
use crate::{
    FieldId,
    app::{Alert, App},
    clock::local,
    core::{repeat::Repeat, tasks::Task},
    lang::{f, t},
    win::window,
};

/// Lama tugas yang baru selesai tercoret sebelum barisnya menutup, lalu lama memudar dan menutupnya.
const WAIT: f64 = 320.0;
const FADE: f64 = 200.0;
const CLOSE: f64 = 240.0;

#[derive(Default)]
pub struct TaskAlerts {
    /// Pengulangan yang baru dihentikan, untuk diurungkan.
    stopped: Option<(u64, Repeat)>,
    /// Tugas yang barisnya sedang menutup, dan sejak kapan.
    closing: Vec<(u64, f64)>,
    /// Daftar tugas sebelum ada yang ditandai selesai; susunannya baru berubah setelah semua barisnya menutup.
    frozen: Vec<Task>,
}

const ICON: &str = "\u{E9D5}";

fn alert(task: Task, now: i64) -> Alert {
    let schedule = task.schedule(now);
    let far = |t: i64| (now - t).abs();
    let starting = task.start.is_some_and(|s| task.due.is_none_or(|d| far(s) < far(d)));
    let body = if task.all_day { f("Jadwalnya {0}", &[&task.days_inline(now)]) } else if starting { f("Mulai sekarang. {0}", &[&schedule]) } else { f("Tenggatnya {0}", &[&schedule]) };
    let id = task.id as i64;
    let mut actions = vec![(t("Selesai"), ("tugas", "selesai", id))];
    actions.extend([(5, "tunda5"), (10, "tunda10"), (15, "tunda15")].map(|(m, what)| (f("{0} menit", &[&m]), ("tugas", what, id))));
    Alert { persistent: true, actions, ..Alert::new(ICON, task.title, body) }
}

impl TaskAlerts {
    fn save(a: &App) {
        a.store().save("tugas.json", &a.tasks);
    }
    pub fn frozen(&self) -> Option<&Vec<Task>> {
        (!self.closing.is_empty()).then_some(&self.frozen)
    }
    pub fn is_closing(&self, id: u64) -> bool {
        self.closing.iter().any(|c| c.0 == id)
    }
    /// Kepekatan dan tinggi baris yang sedang menutup, 0 sampai 1.
    pub fn closing(&self, a: &App, id: u64) -> (f32, f32) {
        let Some((_, since)) = self.closing.iter().find(|c| c.0 == id) else { return (1.0, 1.0) };
        let at = |length: f64| ((a.now() - since - a.ms(WAIT)) / a.ms(length)).clamp(0.0, 1.0) as f32;
        let t = at(CLOSE);
        let eased = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 };
        (1.0 - at(FADE), 1.0 - eased)
    }
}

impl Part for TaskAlerts {
    fn name(&self) -> &'static str {
        "tugas"
    }
    fn second(&mut self, a: &mut App, now: f64) {
        let at = local();
        // Selama pengingatnya dimatikan, saatnya tidak ditandai lewat; menyalakannya lagi menampilkan yang tertinggal.
        if !a.set.task_alerts {
            return;
        }
        let due = a.tasks.due(at, a.set.task_morning_hour);
        if due.is_empty() {
            return;
        }
        TaskAlerts::save(a);
        // Setelah laptop lama mati, satu ringkasan lebih berguna daripada deretan pesan.
        if due.len() > 2 {
            let names: Vec<&str> = due.iter().take(3).map(|t| t.title.as_str()).collect();
            return a.announce(Alert::new(ICON, f("{0} tugas perlu perhatian", &[&due.len()]), names.join(", ")), now);
        }
        for task in due {
            a.announce(alert(task, at), now);
        }
    }
    fn moving(&self, _now: f64) -> bool {
        !self.closing.is_empty()
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.closing.is_empty() {
            return;
        }
        if self.closing.iter().all(|c| now >= c.1 + a.ms(WAIT) + a.ms(CLOSE)) {
            (self.closing, self.frozen) = (vec![], vec![]);
        }
        a.redraw();
    }

    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let (id, at) = (n as u64, local());
        match what {
            "simpan" => return a.save_task(),
            "batal" => {
                if a.editing.take().is_some() {
                    a.set_field(FieldId::Task, "");
                }
                return;
            }
            "tandai" => {
                if window::lively() {
                    if self.closing.is_empty() {
                        self.frozen = a.tasks.items.clone();
                    }
                    self.closing.push((id, now));
                }
                a.tasks.set_done(id, true, at);
            }
            "selesai" => a.tasks.set_done(id, true, at),
            "tunda5" | "tunda10" | "tunda15" => a.tasks.snooze(id, at + what[5..].parse::<i64>().unwrap_or(5) * 60),
            "berhenti" => {
                self.stopped = a.tasks.stop_repeating(id).map(|r| (id, r));
                let title = a.tasks.items.iter().find(|t| t.id == id).map_or(String::new(), |t| t.title.clone());
                a.offer_undo(f("Tidak berulang lagi: {0}", &[&title]), ("tugas", "ulangi", 0), now);
            }
            "ulangi" => {
                if let Some((id, rule)) = self.stopped.take()
                    && let Some(t) = a.tasks.items.iter_mut().find(|t| t.id == id)
                {
                    t.repeat = Some(rule);
                }
            }
            _ => return,
        }
        TaskAlerts::save(a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clock::DAY, clock::days, core::quick, lang};

    #[test]
    fn isi_pengingat() {
        let _bahasa = lang::only("id");
        let now = days(2026, 12, 24) * DAY + 14 * 3600;
        let task = |s: &str| {
            let mut b = crate::core::tasks::Tasks::default();
            b.add(quick::task(s, now), now);
            b.items.remove(0)
        };
        let text = |s: &str, at: i64| alert(task(s), at).text;
        assert_eq!(text("rapat jam 3 sampai 4", now + 3600), "Mulai sekarang. 15.00 - 16.00");
        assert_eq!(text("rapat jam 3 sampai 4", now + 7200), "Tenggatnya 15.00 - 16.00");
        assert_eq!(text("bayar pajak besok", now), "Jadwalnya besok");
        assert_eq!(alert(task("bayar pajak besok"), now).actions.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["Selesai", "5 menit", "10 menit", "15 menit"]);
    }

    #[test]
    fn yang_ditandai_selesai_menutup_dulu() {
        let mut a = App::trial("tugas-tutup");
        let at = local();
        for s in ["satu", "dua"] {
            a.tasks.add(quick::task(s, at), at);
        }
        a.with::<TaskAlerts>(|p, a| {
            (p.frozen, p.closing) = (a.tasks.items.clone(), vec![(1, 0.0)]);
            a.tasks.set_done(1, true, at);
            assert!(p.frozen().unwrap().iter().all(|t| t.done.is_none()), "susunannya belum berubah");
            p.step(a, 100.0);
            assert!(p.moving(100.0) && p.is_closing(1) && !p.is_closing(2));
            p.step(a, 10_000.0);
            assert!(!p.moving(10_000.0) && p.frozen().is_none());
        });
        a.order(("tugas", "selesai", 2));
        assert_eq!(a.tasks.open().count(), 0);
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn berhenti_mengulang_bisa_diurungkan() {
        let mut a = App::trial("tugas-ulang");
        let at = local();
        a.tasks.add(quick::task("senam setiap jumat jam 6", at), at);
        let rule = a.tasks.items[0].repeat;
        a.order(("tugas", "berhenti", 1));
        assert!(a.tasks.items[0].repeat.is_none());
        a.order(("tugas", "ulangi", 0));
        assert!(rule.is_some() && a.tasks.items[0].repeat == rule);
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
