//! Catatan minum dan kapan perlu diingatkan. Semua waktu adalah jam setempat, detik sejak 1970.
use super::culture::habits;
use crate::{
    clock::{DAY, day_of},
    lang::f,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plan {
    pub goal: i32,
    pub remind: bool,
    pub minutes: i32,
    pub from: i32,
    pub to: i32,
}

impl Plan {
    /// Pengingat berikutnya, atau None bila dimatikan. `last` minum atau pengingat terakhir, mana yang lebih baru.
    pub fn next(&self, now: i64, last: Option<i64>, snooze: Option<i64>, total: i32) -> Option<i64> {
        if !self.remind {
            return None;
        }
        let (today, interval) = (day_of(now) * DAY, self.minutes as i64 * 60);
        let (from, to) = (today + self.from as i64 * 3600, today + self.to as i64 * 3600);
        let tomorrow = from + DAY + interval;
        if total >= self.goal || now >= to {
            return Some(tomorrow);
        }
        if let Some(until) = snooze.filter(|s| *s > today) {
            return Some(if until < to { until } else { tomorrow });
        }
        let next = last.filter(|l| *l > from).unwrap_or(from) + interval;
        Some(if next <= to { next } else { tomorrow })
    }
}

/// Yang lebih lama dari grafiknya tidak pernah ditampilkan, jadi tidak disimpan.
const KEPT_DAYS: i64 = 8;

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Water {
    /// Saat minum dan banyaknya dalam mililiter.
    pub log: Vec<(i64, i32)>,
}

impl Water {
    pub fn add(&mut self, ml: i32, now: i64) {
        self.log.retain(|e| day_of(e.0) > day_of(now) - KEPT_DAYS);
        self.log.push((now, ml));
    }
    /// Membatalkan catatan terakhir hari ini.
    pub fn undo(&mut self, now: i64) -> bool {
        self.log.iter().rposition(|e| day_of(e.0) >= day_of(now)).map(|i| self.log.remove(i)).is_some()
    }
    pub fn clear_day(&mut self, now: i64) {
        self.log.retain(|e| day_of(e.0) < day_of(now));
    }
    /// Kapan terakhir minum hari ini.
    pub fn last(&self, now: i64) -> Option<i64> {
        self.log.iter().map(|e| e.0).filter(|t| day_of(*t) >= day_of(now)).max()
    }
    pub fn total(&self, day: i64) -> i32 {
        self.log.iter().filter(|e| day_of(e.0) == day).map(|e| e.1).sum()
    }
    /// Jumlah tujuh hari terakhir, hari ini paling akhir.
    pub fn week(&self, now: i64) -> [(i64, i32); 7] {
        std::array::from_fn(|i| {
            let day = day_of(now) - 6 + i as i64;
            (day, self.total(day))
        })
    }
}

/// "250 ml", "1,25 L".
pub fn volume(ml: i32) -> String {
    if ml < 1000 {
        return f("{0} ml", &[&ml]);
    }
    // Dua angka di belakang koma; yang tepat di tengah dibulatkan menjauhi nol.
    let n = (ml + 5) / 10;
    let text = format!("{}{}{:02}", n / 100, habits().decimal, n % 100);
    f("{0} L", &[&text.trim_end_matches('0').trim_end_matches(habits().decimal)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clock::days, lang};

    fn now() -> i64 {
        days(2026, 12, 24) * DAY + 14 * 3600 + 300
    }

    #[test]
    fn pengingat_menurut_jam_target_dan_tundaan() {
        let (plan, now) = (Plan { goal: 2000, remind: true, minutes: 60, from: 8, to: 21 }, now());
        let today = day_of(now) * DAY;
        assert_eq!(plan.next(now, Some(now), None, 500), Some(now + 3600));
        assert_eq!(plan.next(today + 6 * 3600, None, None, 0), Some(today + 9 * 3600));
        assert_eq!(plan.next(now, Some(now), Some(now + 600), 500), Some(now + 600));
        let tomorrow = Some(today + DAY + 9 * 3600);
        assert_eq!(plan.next(now, Some(now), None, 2000), tomorrow);
        let late = today + 20 * 3600 + 1800;
        assert_eq!(plan.next(late, Some(late), None, 0), tomorrow);
        assert_eq!(Plan { remind: false, ..plan }.next(now, None, None, 0), None);
    }

    #[test]
    fn dihitung_per_hari_dan_dibatalkan() {
        let (mut w, now) = (Water::default(), now());
        w.add(250, now - DAY);
        w.add(250, now);
        w.add(500, now + 60);
        assert_eq!(w.week(now).map(|d| d.1)[4..], [0, 250, 750]);
        assert_eq!(w.last(now), Some(now + 60));
        assert_eq!([w.undo(now), w.undo(now), w.undo(now)], [true, true, false], "catatan kemarin tidak ikut terhapus");
        assert_eq!(w.week(now).map(|d| d.1)[5..], [250, 0]);
        w.add(100, now + 20 * DAY);
        assert_eq!(w.log.len(), 1, "yang sudah lama dibuang");
    }

    #[test]
    fn volume_ditulis_ringkas() {
        let _bahasa = lang::only("id");
        assert_eq!([250, 1000, 1250, 1500, 1005, 6000].map(volume), ["250 ml", "1 L", "1,25 L", "1,5 L", "1,01 L", "6 L"]);
    }
}
