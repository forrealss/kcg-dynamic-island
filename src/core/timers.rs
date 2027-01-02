//! Hitung mundur berdasarkan waktu selesai, bukan jumlah detak, sehingga tetap tepat setelah laptop tidur. Semua dalam milidetik.
use serde::{Deserialize, Serialize};

const MIN: i64 = 60_000;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Countdown {
    pub length: i64,
    pub ends: Option<i64>,
    /// Sisa saat dijeda; None berarti belum dimulai.
    pub paused: Option<i64>,
}

impl Default for Countdown {
    fn default() -> Self {
        Countdown { length: 5 * MIN, ends: None, paused: None }
    }
}

impl Countdown {
    pub fn running(&self) -> bool {
        self.ends.is_some()
    }
    pub fn active(&self) -> bool {
        self.running() || self.paused.is_some()
    }
    pub fn remaining(&self, now: i64) -> i64 {
        self.ends.map(|e| e - now).or(self.paused).unwrap_or(self.length).max(0)
    }
    pub fn start(&mut self, now: i64) {
        self.ends = self.ends.or(Some(now + self.remaining(now)));
        self.paused = None;
    }
    pub fn pause(&mut self, now: i64) {
        if self.running() {
            self.paused = Some(self.remaining(now));
            self.ends = None;
        }
    }
    pub fn reset(&mut self) {
        (self.ends, self.paused) = (None, None);
    }
    /// Mulai dari awal dengan lama ini, paling sebentar semenit dan paling lama sehari.
    pub fn begin(&mut self, length: i64, now: i64) {
        self.reset();
        self.length = length.clamp(MIN, 24 * 60 * MIN);
        self.start(now);
    }
    pub fn add(&mut self, minutes: i64, now: i64) {
        let by = minutes * MIN;
        if let Some(e) = &mut self.ends {
            *e = (*e + by).max(now);
        } else if let Some(p) = &mut self.paused {
            *p = (*p + by).max(0);
        } else {
            self.length = (self.length + by).clamp(MIN, 24 * 60 * MIN);
        }
    }
    /// Berjalan lagi selama sekian menit dari sekarang, misalnya dari peringatan waktunya habis.
    pub fn extend(&mut self, minutes: i64, now: i64) {
        (self.ends, self.paused) = (Some(now + minutes * MIN), None);
    }
    /// Benar tepat sekali, saat waktunya habis.
    pub fn tick(&mut self, now: i64) -> bool {
        let over = self.ends.is_some_and(|e| now >= e);
        if over {
            self.reset();
        }
        over
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Focus,
    Short,
    Long,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Focus => "Fokus",
            Phase::Short => "Jeda pendek",
            Phase::Long => "Jeda panjang",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub focus: i64,
    pub short: i64,
    pub long: i64,
    /// Banyaknya sesi fokus sebelum jeda panjang.
    pub every: u32,
    /// Fase berikutnya langsung berjalan.
    pub auto: bool,
}

impl Plan {
    fn length(&self, p: Phase) -> i64 {
        MIN * match p {
            Phase::Focus => self.focus,
            Phase::Short => self.short,
            Phase::Long => self.long,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Pomodoro {
    pub clock: Countdown,
    pub phase: Phase,
    /// Sesi fokus yang selesai dalam putaran ini.
    pub done: u32,
}

impl Pomodoro {
    /// Mengikuti perubahan durasi selama fasenya belum dimulai.
    pub fn prepare(&mut self, plan: &Plan) {
        if !self.clock.active() {
            self.clock.length = plan.length(self.phase);
        }
    }
    pub fn reset(&mut self, plan: &Plan) {
        *self = Pomodoro::default();
        self.prepare(plan);
    }
    /// Fase yang baru saja selesai.
    pub fn tick(&mut self, plan: &Plan, now: i64) -> Option<Phase> {
        self.clock.tick(now).then(|| {
            let over = self.phase;
            self.advance(plan);
            if plan.auto {
                self.clock.start(now);
            }
            over
        })
    }
    pub fn skip(&mut self, plan: &Plan, now: i64) {
        let running = self.clock.running();
        self.clock.reset();
        self.advance(plan);
        if running {
            self.clock.start(now);
        }
    }
    fn advance(&mut self, plan: &Plan) {
        if self.phase == Phase::Focus {
            self.done += 1;
            self.phase = if self.done.is_multiple_of(plan.every) { Phase::Long } else { Phase::Short };
        } else {
            if self.phase == Phase::Long {
                self.done = 0;
            }
            self.phase = Phase::Focus;
        }
        self.clock.length = plan.length(self.phase);
    }
    pub fn done_shown(&self, every: u32) -> u32 {
        if self.phase == Phase::Long { every } else { self.done % every }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Stopwatch {
    pub started: Option<i64>,
    pub before: i64,
    pub laps: Vec<i64>,
}

impl Stopwatch {
    pub fn running(&self) -> bool {
        self.started.is_some()
    }
    pub fn active(&self) -> bool {
        self.running() || self.before > 0
    }
    pub fn elapsed(&self, now: i64) -> i64 {
        self.before + self.started.map_or(0, |s| (now - s).max(0))
    }
    pub fn toggle(&mut self, now: i64) {
        if self.running() {
            self.before = self.elapsed(now);
            self.started = None;
        } else {
            self.started = Some(now);
        }
    }
    pub fn lap(&mut self, now: i64) {
        if self.active() {
            self.laps.push(self.elapsed(now));
        }
    }
}

/// Keadaan semua penghitung waktu, disimpan agar tetap berjalan setelah aplikasi dibuka ulang.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Timers {
    pub timer: Countdown,
    pub pomodoro: Pomodoro,
    pub stopwatch: Stopwatch,
}

impl Timers {
    /// Yang sedang berjalan, untuk notch tertutup.
    pub fn running_text(&self, now: i64) -> Option<String> {
        if self.timer.running() {
            Some(countdown(self.timer.remaining(now)))
        } else if self.pomodoro.clock.running() {
            Some(countdown(self.pomodoro.clock.remaining(now)))
        } else {
            self.stopwatch.running().then(|| clock(self.stopwatch.elapsed(now)))
        }
    }
}

/// Dibulatkan ke atas supaya hitung mundur selesai tepat di 00:00.
pub fn countdown(ms: i64) -> String {
    clock((ms + 999) / 1000 * 1000)
}
pub fn clock(ms: i64) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}
pub fn precise(ms: i64) -> String {
    format!("{},{}", clock(ms), ms % 1000 / 100)
}

#[cfg(test)]
mod tests {
    use super::*;
    const PLAN: Plan = Plan { focus: 25, short: 5, long: 15, every: 4, auto: true };

    #[test]
    fn hitung_mundur_dijeda_dan_dilanjutkan() {
        let mut c = Countdown::default();
        c.start(0);
        assert_eq!(c.remaining(60_000), 4 * MIN);
        c.pause(60_000);
        assert_eq!(c.remaining(999_000), 4 * MIN);
        c.start(1_000_000);
        assert!(!c.tick(1_000_000 + 4 * MIN - 1));
        assert!(c.tick(1_000_000 + 4 * MIN));
        assert!(!c.tick(9_000_000) && !c.active());
        c.add(-10, 0);
        assert_eq!(c.length, MIN);
    }

    #[test]
    fn tetap_tepat_setelah_laptop_tidur() {
        let mut c = Countdown::default();
        c.start(0);
        assert!(c.tick(3_600_000), "selesai begitu laptop bangun");
    }

    #[test]
    fn putaran_pomodoro() {
        let (mut p, mut now) = (Pomodoro::default(), 0);
        p.reset(&PLAN);
        p.clock.start(now);
        let mut seen = vec![];
        for _ in 0..8 {
            now = p.clock.ends.unwrap();
            seen.push(p.tick(&PLAN, now).unwrap());
        }
        use Phase::*;
        assert_eq!(seen, [Focus, Short, Focus, Short, Focus, Short, Focus, Long]);
        assert_eq!((p.phase, p.done), (Focus, 0));
    }

    #[test]
    fn stopwatch_dan_putaran() {
        let mut s = Stopwatch::default();
        s.toggle(0);
        s.lap(1500);
        s.toggle(2000);
        s.toggle(10_000);
        assert_eq!(s.elapsed(10_500), 2500);
        assert_eq!(precise(s.laps[0]), "00:01,5");
        assert_eq!((countdown(1), countdown(0), clock(3_725_000)), ("00:01".into(), "00:00".into(), "1:02:05".into()));
    }
}
