//! Pengaturan yang paling sering dipakai.
use crate::{
    Act,
    app::App,
    geom::{Rect, rect},
    settings::{Look, Slot},
    theme::{ACCENTS, rgb},
    ui::Ui,
    win::shell,
};

const ROW: f32 = 34.0;

pub fn paint(a: &App, ui: &mut Ui, r: Rect) {
    let (s, x) = (&a.set, 190.0);
    let mut y = r.y + 4.0;
    let mut row = |ui: &mut Ui, name: &str| {
        ui.text(name, rect(34.0, y, 150.0, 30.0), ui.dim(13.0));
        y += ROW;
        y - ROW
    };

    let at = row(ui, "Tema");
    let mut cx = x;
    for (look, name) in [(Look::Dark, "Gelap"), (Look::Light, "Terang"), (Look::Windows, "Ikut Windows")] {
        cx = ui.chip(cx, at, name, s.look == look, Act::Look(look), true);
    }
    for (i, c) in ACCENTS.into_iter().enumerate() {
        let b = rect(520.0 + i as f32 * 30.0, at, 30.0, 30.0);
        ui.g.dot(b.cx(), b.cy(), 8.0, rgb(c));
        if s.accent == c {
            ui.g.circle(b.cx(), b.cy(), 11.5, rgb(c), 1.5);
        }
        ui.hit(b, Act::Accent(c));
    }

    let at = row(ui, "Ukuran");
    let mut cx = x;
    for (n, name) in [(0, "Otomatis"), (100, "100%"), (115, "115%"), (130, "130%"), (150, "150%")] {
        cx = ui.chip(cx, at, name, s.scale == n, Act::Scale(n), true);
    }
    let at = row(ui, "Terbuka saat");
    let cx = ui.chip(x, at, "Ditunjuk", !s.by_click, Act::ByClick(false), true);
    ui.chip(cx, at, "Diklik", s.by_click, Act::ByClick(true), true);
    for (name, now, act) in [("Sisi kiri", s.left, Act::LeftSlot as fn(Slot) -> Act), ("Sisi kanan", s.right, Act::RightSlot as fn(Slot) -> Act)] {
        let at = row(ui, name);
        let mut cx = x;
        for (slot, label) in Slot::ALL {
            cx = ui.chip(cx, at, label, slot == now, act(slot), true);
        }
    }
    let at = row(ui, "Ingatkan salat");
    let mut cx = ui.chip(x, at, "Mati", !s.prayer_alerts, Act::PrayerAlerts(false), true);
    cx = ui.chip(cx, at, "Nyala", s.prayer_alerts, Act::PrayerAlerts(true), true) + 14.0;
    for (m, name) in [(0, "Tepat waktu"), (5, "+ 5 mnt sebelum"), (10, "+ 10 mnt sebelum")] {
        cx = ui.chip(cx, at, name, s.prayer_early == m, Act::Early(m), s.prayer_alerts);
    }
    let at = row(ui, "Tanggal Hijriah");
    let mut cx = x;
    for (d, name) in [(-1, "-1 hari"), (0, "Pas"), (1, "+1 hari")] {
        cx = ui.chip(cx, at, name, s.hijri_correction == d, Act::Hijri(d), true);
    }

    let mut at = y + 4.0;
    let starts = shell::starts();
    for (i, (name, on, act)) in [
        ("Mulai bersama Windows", starts, Act::Startup(!starts)),
        ("Sembunyi saat layar penuh", s.hide_fullscreen, Act::HideFullscreen(!s.hide_fullscreen)),
        ("Cari lirik di LRCLIB", s.lyrics_online, Act::LyricsOnline(!s.lyrics_online)),
    ]
    .into_iter()
    .enumerate()
    {
        let left = 34.0 + (i % 2) as f32 * 326.0;
        ui.text(name, rect(left, at, 230.0, 28.0), ui.plain(13.0));
        ui.switch(rect(left + 236.0, at, 40.0, 28.0), on, act);
        if i % 2 == 1 {
            at += 30.0;
        }
    }
}
