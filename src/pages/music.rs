use crate::{
    Act, ScrollId,
    app::App,
    core::{culture::habits, lyrics::Found, media::clock},
    geom::{Rect, rect},
    gfx::Txt,
    lang::t as tr,
    parts::lyric::Lyric,
    settings::MusicStyle,
    theme::rgb,
    ui::Ui,
};

pub fn height(a: &App) -> f32 {
    match (&a.track, &a.lyrics) {
        (None, _) => 208.0,
        (_, Found::Ready(l)) if l.synced => 340.0,
        (_, Found::Ready(_)) => 360.0,
        _ => 270.0,
    }
}

pub fn paint(a: &App, ui: &mut Ui, r: Rect) {
    let Some(t) = &a.track else {
        let web = !a.set.music_web_url.is_empty();
        let y = ui.empty(r, &tr("Belum ada musik yang diputar"), &tr("Putar lagu di Spotify, browser, atau pemutar lain. Kontrolnya muncul di sini."), if web { 44.0 } else { 20.0 });
        if web {
            let label = tr("Buka pemutar web");
            let w = ui.fit(&label, 150.0);
            ui.primary_button(rect(r.cx() - w / 2.0, y + 12.0, w, 32.0), &label, Act::WebPlayer);
        }
        return;
    };
    let mut r = rect(r.x + 26.0, r.y + 2.0, r.w - 50.0, r.h - 16.0);
    let at = a.song_at();
    let line = r.cut_bottom(24.0);
    ui.text(&clock(at), rect(line.x, line.y, 44.0, line.h), ui.dim(12.0));
    let whole = if t.length > 0 { clock(t.length) } else { String::new() };
    ui.text(&whole, rect(line.right() - 44.0, line.y, 44.0, line.h), ui.dim(12.0).right());
    ui.slider(rect(line.x + 44.0, line.y, line.w - 88.0, line.h), if t.length > 0 { at as f32 / t.length as f32 } else { 0.0 }, Act::Seek, t.can_seek);
    r.cut_bottom(8.0);

    if a.set.music_style == MusicStyle::Cassette {
        cassette(ui, rect(r.x, r.cy() - 44.0, 136.0, 88.0), &t.title, if t.length > 0 { at as f32 / t.length as f32 } else { 0.0 }, at as f32 / 1000.0);
    } else {
        let cover = rect(r.x, r.cy() - 68.0, 136.0, 136.0);
        ui.g.fill(cover, 14.0, ui.th.soft);
        match &a.cover {
            Some((pic, _)) => ui.g.picture(pic, cover, 14.0),
            None => ui.glyph("\u{E8D6}", cover, 40.0, ui.th.faint),
        }
    }
    r.cut_left(158.0);

    let player = t.player();
    let source = ui.g.width(&player, ui.faint(12.0));
    ui.text(&player, rect(r.right() - source, r.y + 6.0, source + 1.0, 17.0), ui.faint(12.0));
    ui.text(&t.title, rect(r.x, r.y + 2.0, r.w - source - 12.0, 24.0), ui.strong(17.0));
    ui.text(&t.artist, rect(r.x, r.y + 26.0, r.w, 18.0), ui.dim(13.0));

    let keys = r.cut_bottom(34.0);
    for (b, icon, size, act, on, tip) in [
        (rect(keys.x - 8.0, keys.y + 2.0, 34.0, 30.0), "\u{E892}", 15.0, Act::Previous, t.can_previous, "Lagu sebelumnya"),
        (rect(keys.x + 26.0, keys.y, 40.0, 34.0), if t.playing { "\u{E769}" } else { "\u{E768}" }, 19.0, Act::Toggle, true, if t.playing { "Jeda" } else { "Putar" }),
        (rect(keys.x + 66.0, keys.y + 2.0, 34.0, 30.0), "\u{E893}", 15.0, Act::Next, t.can_next, "Lagu berikutnya"),
    ] {
        ui.icon_button(b, icon, size, ui.th.fg, act, on);
        ui.tip(b, tr(tip), false);
    }

    // Lirik melayang, dan kuncinya selama menyala.
    let mut keys = keys;
    let float = keys.cut_right(34.0);
    let lit = |on: bool| if on { ui.th.accent } else { ui.th.fg };
    let (on, locked) = (lit(a.set.floating_lyrics), lit(a.set.floating_lyrics_locked));
    ui.icon_button(rect(float.x, float.y + 2.0, 34.0, 30.0), "\u{E90A}", 15.0, on, Act::Part("lirik", "ganti", 0), true);
    ui.tip(rect(float.x, float.y + 2.0, 34.0, 30.0), tr("Lirik melayang"), false);
    if a.set.floating_lyrics {
        let b = keys.cut_right(30.0);
        ui.icon_button(rect(b.x, b.y + 2.0, 30.0, 30.0), "\u{E72E}", 13.0, locked, Act::Part("lirik", "ganti-kunci", 0), true);
        ui.tip(rect(b.x, b.y + 2.0, 30.0, 30.0), tr(if a.set.floating_lyrics_locked { "Buka kunci lirik melayang" } else { "Kunci lirik melayang" }), false);
    }

    r.cut_top(52.0);
    r.cut_bottom(4.0);
    match &a.lyrics {
        Found::Ready(l) if l.synced => {
            let shift = a.set.lyrics_offset_ms as i64;
            let label = if shift == 0 { tr("Lirik pas") } else { format!("{:+.1} {}", shift as f32 / 1000.0, tr("dtk")).replacen('.', &habits().decimal.to_string(), 1) };
            ui.icon_button(rect(keys.right() - 26.0, keys.y + 2.0, 26.0, 30.0), "\u{E710}", 11.0, ui.th.fg, Act::LyricShift(100), true);
            ui.tip(rect(keys.right() - 26.0, keys.y + 2.0, 26.0, 30.0), tr("Lirik lebih lambat"), false);
            ui.tip(rect(keys.right() - 112.0, keys.y + 2.0, 26.0, 30.0), tr("Lirik lebih cepat"), false);
            ui.text(&label, rect(keys.right() - 86.0, keys.y + 2.0, 60.0, 30.0), ui.dim(12.0).center());
            ui.icon_button(rect(keys.right() - 112.0, keys.y + 2.0, 26.0, 30.0), "\u{E738}", 11.0, ui.th.fg, Act::LyricShift(-100), true);

            if let Some(p) = a.part::<Lyric>() {
                p.paint_page(a, ui, rect(r.x, r.y, r.w, r.h), a.now());
            }
        }
        Found::Ready(l) => {
            let all = l.lines.iter().map(|l| l.1.as_str()).collect::<Vec<_>>().join("\n");
            ui.scroll(r, ScrollId::Words, |ui, r| {
                let t = ui.plain(14.0).wrap().top();
                let tall = ui.g.measure(&all, t, r.w - 12.0).1;
                ui.text(&all, rect(r.x, r.y, r.w - 12.0, tall), t);
                tall + 8.0
            });
        }
        other => {
            let text = match other {
                Found::Loading => tr("Mencari lirik…"),
                Found::Missing => tr("Lirik belum ditemukan untuk lagu ini."),
                Found::Instrumental => tr("Lagu instrumental."),
                Found::Offline => tr("Lirik tidak bisa diambil. Periksa koneksi internet."),
                _ => t.album.clone(),
            };
            ui.text(&text, rect(r.x, r.y, r.w, 22.0), ui.dim(13.0));
            if *other == Found::Offline {
                let label = tr("Coba lagi");
                ui.soft_button(rect(r.x, r.y + 28.0, ui.fit(&label, 90.0), 28.0), &label, Act::LyricRetry, true);
            }
        }
    }
}

/// Kaset retro: pitanya berpindah dari kiri ke kanan selama lagunya berjalan, dan gigi rodanya berputar.
fn cassette(ui: &Ui, r: Rect, title: &str, played: f32, seconds: f32) {
    let g = ui.g;
    g.fill(r, 9.0, rgb(0x2B2D33));
    g.frame(r.inset(0.5, 0.5), 9.0, rgb(0x4A4D56), 1.0);
    let label = rect(r.x + 9.0, r.y + 8.0, r.w - 18.0, 52.0);
    g.fill(label, 5.0, rgb(0xF1EBDD));
    g.fill(rect(label.x, label.bottom() - 15.0, label.w, 9.0), 0.0, ui.th.accent);
    g.text(title, rect(label.x + 7.0, label.y + 3.0, label.w - 14.0, 15.0), Txt::new(10.5, rgb(0x2A2A2E)).bold());
    let window = rect(r.cx() - 36.0, label.y + 20.0, 72.0, 24.0);
    g.fill(window, 12.0, rgb(0x1B1C20));
    for (side, share) in [(-1.0, 1.0 - played), (1.0, played)] {
        let (x, y) = (r.cx() + side * 22.0, window.cy());
        g.dot(x, y, 7.0 + 4.0 * share.clamp(0.0, 1.0), rgb(0x5A3B2A));
        g.dot(x, y, 6.0, rgb(0xE9E4D8));
        for i in 0..3 {
            let angle = seconds * 1.8 + i as f32 * std::f32::consts::TAU / 3.0;
            g.line((x + angle.cos() * 2.2, y + angle.sin() * 2.2), (x + angle.cos() * 4.6, y + angle.sin() * 4.6), rgb(0x1B1C20), 1.6);
        }
    }
    for x in [r.cx() - 30.0, r.cx() - 10.0, r.cx() + 10.0, r.cx() + 30.0] {
        g.dot(x, r.bottom() - 11.0, 2.4, rgb(0x15161A));
    }
}
