use super::quick::{Quick, Repeat};
use crate::clock::{DAY, day_of, hm, near_date};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub title: String,
    /// Jam setempat, detik sejak 1970.
    pub when: Option<i64>,
    pub all_day: bool,
    pub repeat: Option<Repeat>,
    pub done: Option<i64>,
    /// Pengingatnya sudah tampil.
    pub alerted: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Group {
    Overdue,
    Today,
    Tomorrow,
    Later,
    Someday,
    Done,
}

impl Group {
    pub const ALL: [(Group, &str); 6] =
        [(Group::Overdue, "Terlambat"), (Group::Today, "Hari ini"), (Group::Tomorrow, "Besok"), (Group::Later, "Mendatang"), (Group::Someday, "Tanpa jadwal"), (Group::Done, "Selesai")];
}

const KEPT_DONE: usize = 5;

impl Task {
    pub fn group(&self, now: i64) -> Group {
        let Some(when) = self.when.filter(|_| self.done.is_none()) else { return if self.done.is_some() { Group::Done } else { Group::Someday } };
        match day_of(when) - day_of(now) {
            d if d < 0 || d == 0 && !self.all_day && when < now => Group::Overdue,
            0 => Group::Today,
            1 => Group::Tomorrow,
            _ => Group::Later,
        }
    }
    pub fn schedule(&self, now: i64) -> String {
        schedule(self.when, self.all_day, now)
    }
    /// `morning` adalah jam pengingat untuk tugas seharian.
    fn alert_at(&self, morning: i32) -> Option<i64> {
        self.when.map(|w| if self.all_day { w + morning as i64 * 3600 } else { w })
    }
}

pub fn schedule(when: Option<i64>, all_day: bool, now: i64) -> String {
    when.map_or(String::new(), |w| if all_day { near_date(w, now) } else { format!("{}, {}", near_date(w, now), hm(w)) })
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Tasks {
    last: u64,
    pub items: Vec<Task>,
}

impl Tasks {
    pub fn add(&mut self, q: Quick, now: i64) {
        self.last += 1;
        let mut t = Task { id: self.last, title: q.title, when: q.when, all_day: q.all_day, repeat: q.repeat, done: None, alerted: false };
        // Saat pengingat yang sudah lewat ketika dibuat tidak perlu berbunyi.
        t.alerted = t.when.is_some_and(|w| w <= now);
        self.items.push(t);
        self.sort();
    }
    /// Tugas berulang yang selesai langsung membuat jadwal berikutnya.
    pub fn set_done(&mut self, id: u64, done: bool, now: i64) {
        let Some(t) = self.items.iter_mut().find(|t| t.id == id) else { return };
        t.done = done.then_some(now);
        let follow = (done && t.repeat.is_some()).then(|| t.clone());
        if let Some(t) = follow
            && let (Some(r), Some(when)) = (t.repeat, t.when)
        {
            let after = when.max(if t.all_day { day_of(now) * DAY } else { now });
            self.last += 1;
            self.items.push(Task { id: self.last, when: Some(r.next(when, after)), done: None, alerted: false, ..t });
            if let Some(old) = self.items.iter_mut().find(|t| t.id == id) {
                old.repeat = None; // supaya membatalkan selesainya tidak membuat dua pengulangan
            }
        }
        self.sort();
        // Hanya beberapa yang terakhir selesai yang disimpan.
        let mut seen = 0;
        self.items.retain(|t| {
            seen += usize::from(t.done.is_some());
            t.done.is_none() || seen <= KEPT_DONE
        });
    }
    pub fn remove(&mut self, id: u64) -> Option<Task> {
        self.items.iter().position(|t| t.id == id).map(|i| self.items.remove(i))
    }
    pub fn restore(&mut self, t: Task) {
        self.items.push(t);
        self.sort();
    }
    /// Yang harus dikerjakan hari ini, termasuk yang terlambat.
    pub fn left_today(&self, now: i64) -> usize {
        self.items.iter().filter(|t| matches!(t.group(now), Group::Overdue | Group::Today)).count()
    }
    /// Tugas yang pengingatnya baru saja tiba; masing-masing hanya sekali.
    pub fn due(&mut self, now: i64, morning: i32) -> Vec<Task> {
        let mut all = vec![];
        for t in &mut self.items {
            if t.done.is_none() && !t.alerted && t.alert_at(morning).is_some_and(|a| a <= now) {
                t.alerted = true;
                all.push(t.clone());
            }
        }
        all
    }
    /// Bagian yang sudah selesai hari ini dibanding semua tugas, 0 sampai 1.
    pub fn progress(&self, now: i64) -> f32 {
        let done = self.items.iter().filter(|t| t.done.is_some_and(|d| day_of(d) == day_of(now))).count();
        let all = done + self.items.iter().filter(|t| t.done.is_none()).count();
        if all == 0 { 0.0 } else { done as f32 / all as f32 }
    }
    fn sort(&mut self) {
        self.items.sort_by_key(|t| (t.done.is_some(), t.done.map_or(0, |d| -d), t.when.is_none(), t.when, t.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clock::days, core::quick::read};

    fn now() -> i64 {
        days(2027, 1, 1) * DAY + 14 * 3600
    }

    #[test]
    fn kelompok_dan_urutan() {
        let (mut b, now) = (Tasks::default(), now());
        for t in ["nanti saja", "rapat besok jam 10", "jemput jam 15.00", "pajak 28 des"] {
            b.add(read(t, now), now);
        }
        assert_eq!(b.items.iter().map(|t| t.group(now)).collect::<Vec<_>>(), [Group::Today, Group::Tomorrow, Group::Later, Group::Someday]);
        assert_eq!(b.items[0].group(now + 2 * 3600), Group::Overdue);
        assert_eq!(b.items[1].schedule(now), "Besok, 10.00");
        assert_eq!(b.left_today(now), 1);
    }

    #[test]
    fn pengingat_hanya_sekali() {
        let (mut b, now) = (Tasks::default(), now());
        b.add(read("angkat jemuran 10 menit lagi", now), now);
        assert!(b.due(now + 599, 8).is_empty());
        assert_eq!(b.due(now + 600, 8).len(), 1);
        assert!(b.due(now + 700, 8).is_empty());
    }

    #[test]
    fn tugas_berulang_membuat_jadwal_berikutnya() {
        let (mut b, now) = (Tasks::default(), now());
        b.add(read("minum obat setiap hari jam 21", now), now);
        let first = b.items[0].clone();
        b.set_done(first.id, true, now);
        assert_eq!(b.items.len(), 2);
        assert_eq!(b.items[0].when, first.when.map(|w| w + DAY));
        assert!(b.items[0].repeat.is_some() && b.items[1].repeat.is_none());
        b.set_done(first.id, false, now);
        b.set_done(first.id, true, now);
        assert_eq!(b.items.len(), 2, "menandai ulang tidak menggandakan");
    }

    #[test]
    fn hapus_dan_urungkan() {
        let (mut b, now) = (Tasks::default(), now());
        b.add(read("satu", now), now);
        b.add(read("dua", now), now);
        let gone = b.remove(1).unwrap();
        b.restore(gone);
        assert_eq!(b.items[0].title, "satu");
    }
}
