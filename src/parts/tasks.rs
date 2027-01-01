//! Pengingat tugas: saat mulai, saat tenggat, dan jam pengingat untuk yang seharian. Halamannya ada di `pages::daily`.
use super::Part;
use crate::{
    app::{Alert, App},
    clock::{day_of, local},
    core::{
        culture::clock,
        repeat::Repeat,
        tasks::Task,
    },
    lang::{f, t},
};

#[derive(Default)]
pub struct TaskAlerts {
    /// Pengulangan yang baru dihentikan, untuk diurungkan.
    stopped: Option<(u64, Repeat)>,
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
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let (id, at) = (n as u64, local());
        match what {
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
        assert_eq!((day_of(now), clock(now)), (days(2026, 12, 24), "14.00".into()));
    }
}
