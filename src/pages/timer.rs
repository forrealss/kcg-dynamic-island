use crate::{
    Act, Clockwork,
    app::App,
    clock::{offset, unix_ms},
    core::{culture::clock, timers::{Phase, countdown, precise}},
    geom::{Rect, rect},
    gfx::Txt,
    lang::{f, t as tr},
    settings::PomodoroStyle,
    theme::{BLUE, Color},
    ui::Ui,
};

const PRESETS: [i64; 8] = [1, 3, 5, 10, 15, 25, 45, 60];

pub fn paint(a: &App, ui: &mut Ui, r: Rect) {
    let (now, t, kind) = (unix_ms(), &a.timers, a.kind);
    let mut r = rect(r.x + 24.0, r.y + 8.0, r.w - 48.0, r.h - 24.0);
    let tabs = r.cut_top(29.3);
    let mut x = tabs.x;
    for (k, name) in [(Clockwork::Timer, "Timer"), (Clockwork::Pomodoro, "Pomodoro"), (Clockwork::Stopwatch, "Stopwatch")] {
        x = ui.chip(x, tabs.y, &tr(name), k == kind, Act::Kind(k), true);
    }
    let foot = r.cut_bottom(30.0);
    let until = |ends: i64| clock(ends / 1000 + offset());

    let (running, active) = match kind {
        Clockwork::Timer => (t.timer.running(), t.timer.active()),
        Clockwork::Pomodoro => (t.pomodoro.clock.running(), t.pomodoro.clock.active() || t.pomodoro.done > 0),
        Clockwork::Stopwatch => (t.stopwatch.running(), t.stopwatch.active()),
    };
    let mut body = rect(r.x + 12.0, r.y, r.w - 18.0, r.h);
    let label = tr(if running { "Jeda" } else if active { "Lanjutkan" } else { "Mulai" });
    let wide = (ui.g.width(&label, ui.strong(13.0)) + 32.0).max(86.0);
    let run = body.cut_right(wide).center(wide, 31.3);
    ui.primary_button(run, &label, Act::Run);
    body.cut_right(10.0);
    let mut key = |ui: &mut Ui, icon, act, on, tip: &str| {
        let b = body.cut_right(34.0).center(34.0, 30.0);
        ui.icon_button(b, icon, 15.0, ui.th.fg, &tr(tip), act, on);
    };
    key(ui, "\u{E777}", Act::Reset, active, "Ulang dari awal");
    match kind {
        Clockwork::Timer => {
            key(ui, "\u{E710}", Act::AddMinutes(1), true, "Tambah 1 menit");
            key(ui, "\u{E738}", Act::AddMinutes(-1), true, "Kurangi 1 menit");
        }
        Clockwork::Pomodoro => key(ui, "\u{E893}", Act::Extra, true, "Lewati ke berikutnya"),
        Clockwork::Stopwatch => key(ui, "\u{E7C1}", Act::Extra, running, "Catat putaran"),
    }

    let big = |ui: &Ui, text: &str, caption: &str, body: Rect| {
        let top = body.cy() - ui.g.snap(41.2);
        ui.text(text, rect(body.x, top, body.w, 62.0), Txt::clock(58.0, 62.0, ui.th.fg));
        ui.text(caption, rect(body.x + 2.0, top + 65.0, body.w, 17.3), ui.dim(13.0));
    };
    match kind {
        Clockwork::Timer => {
            let caption = match t.timer.ends {
                Some(e) => f("Selesai pukul {0}", &[&until(e)]),
                None if t.timer.active() => tr("Dijeda"),
                None => tr("Pilih durasi, lalu mulai"),
            };
            big(ui, &countdown(t.timer.remaining(now)), &caption, body);
            let mut x = foot.x + 4.0;
            for m in PRESETS {
                x = ui.small_chip(x, foot.y, &if m == 60 { tr("1 jam") } else { f("{0} mnt", &[&m]) }, t.timer.length == m * 60_000, Act::Preset(m), !t.timer.active());
            }
        }
        Clockwork::Pomodoro => {
            let p = &t.pomodoro;
            let left = p.clock.remaining(now);
            let c = if p.phase == Phase::Focus { ui.th.accent } else { BLUE };
            let gone = if p.clock.active() { 1.0 - left as f32 / p.clock.length as f32 } else { 0.0 };
            let wheel = a.set.pomodoro_style == PomodoroStyle::Wheel;
            if wheel {
                let ring = rect(body.x, body.cy() - 59.0, 118.0, 118.0);
                ui.g.ring(ring, 1.0 - gone, c, ui.th.track);
                ui.text(&countdown(left), ring.center(118.0, 30.0), Txt::clock(26.0, 30.0, ui.th.fg).center());
                body.cut_left(140.0);
                ui.text(&tr(p.phase.name()), rect(body.x, body.cy() - 21.5, body.w, 22.6), ui.strong(17.0));
            } else {
                blocks(ui, rect(body.x, body.cy() - 52.0, 104.0, 104.0), gone, (p.clock.length as f32 / 60_000.0).ceil() as usize, c);
                body.cut_left(124.0);
                ui.text(&countdown(left), rect(body.x, body.cy() - 46.5, body.w, 50.0), Txt::clock(46.0, 50.0, ui.th.fg));
                ui.text(&tr(p.phase.name()), rect(body.x, body.cy() + 3.5, body.w, 22.6), ui.strong(17.0));
            }
            let caption = match p.clock.ends {
                Some(e) => f("Sampai pukul {0}", &[&until(e)]),
                None if p.clock.active() => tr("Dijeda"),
                None => tr("Siap dimulai"),
            };
            ui.text(&caption, rect(body.x + 2.0, body.cy() + if wheel { 4.1 } else { 29.1 }, body.w, 17.3), ui.dim(13.0));
            let every = a.plan().every;
            let done = p.done_shown(every);
            for i in 0..every {
                ui.g.fill(rect(foot.x + 12.0 + i as f32 * 40.0, foot.y + 15.1, 34.0, 6.0), 3.0, if i < done { ui.th.accent } else { ui.th.track });
            }
            ui.text(&f("{0} dari {1} sesi fokus", &[&done, &every]), rect(foot.x + 18.0 + every as f32 * 40.0, foot.y + 7.0, 240.0, 17.3), ui.dim(13.0));
        }
        Clockwork::Stopwatch => {
            let (s, n) = (&t.stopwatch, t.stopwatch.laps.len());
            let caption = if n > 0 { f("{0} putaran", &[&n]) } else if s.active() && !running { tr("Dijeda") } else { String::new() };
            big(ui, &precise(s.elapsed(now)), &caption, body);
            let mut x = foot.x + 12.0;
            for i in (0..n).rev().take(4) {
                let text = format!("{}.  {}", i + 1, precise(s.laps[i] - if i > 0 { s.laps[i - 1] } else { 0 }));
                let w = ui.g.width(&text, ui.dim(13.0));
                ui.text(&text, rect(x, foot.y + 7.0, w, 17.3), ui.dim(13.0));
                x += w + 18.0;
            }
        }
    }
}

/// Satu kotak kecil untuk tiap menit, terisi satu per satu dari bawah.
fn blocks(ui: &Ui, r: Rect, done: f32, minutes: usize, c: Color) {
    let mut count = minutes.max(1);
    while count > 64 {
        count = count.div_ceil(2);
    }
    let columns = (count as f32).sqrt().ceil();
    let gap = (r.w / columns * 0.2).max(2.0);
    let size = (r.w - gap * (columns - 1.0)) / columns;
    let corner = (size * 0.24).max(1.5);
    let rows = (count as f32 / columns).ceil();
    let top = r.cy() - (rows * (size + gap) - gap) / 2.0;
    for i in 0..count {
        let b = rect(r.x + (i % columns as usize) as f32 * (size + gap), top + (i / columns as usize) as f32 * (size + gap), size, size);
        ui.g.fill(b, corner, ui.th.track);
        let filled = (done * count as f32 - i as f32).clamp(0.0, 1.0);
        if filled > 0.0 {
            ui.g.clip(rect(b.x, b.bottom() - size * filled, size, size * filled));
            ui.g.fill(b, corner, c);
            ui.g.unclip();
        }
    }
}
