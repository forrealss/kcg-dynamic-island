use crate::{
    Act, ScrollId,
    app::App,
    core::{culture::habits, lyrics::Found, media::clock},
    geom::{Rect, rect},
    gfx::{Face, Line, Txt},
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
        let r = rect(r.x + 26.0, r.y + 2.0, r.w - 50.0, r.h - 16.0);
        let y = ui.empty(r, &tr("Belum ada musik yang diputar"), &tr("Putar lagu di Spotify, browser, atau pemutar lain. Kontrolnya muncul di sini."), if web { 43.3 } else { 0.0 });
        if web {
            ui.primary_mid(r.cx(), y + 12.0, &tr("Buka pemutar web"), Act::WebPlayer);
        }
        return;
    };
    let mut r = rect(r.x + 26.0, r.y + 2.0, r.w - 50.0, r.h - 16.0);
    let at = a.song_at();
    let line = r.cut_bottom(22.0);
    ui.text(&clock(at), rect(line.x, line.y, 44.0, line.h), ui.dim(12.0).digits());
    let whole = if t.length > 0 { clock(t.length) } else { String::new() };
    ui.text(&whole, rect(line.right() - 44.0, line.y, 44.0, line.h), ui.dim(12.0).right().digits());
    ui.slider(rect(line.x + 44.0, line.y, line.w - 88.0, line.h), if t.length > 0 { at as f32 / t.length as f32 } else { 0.0 }, Act::Seek, t.can_seek);
    r.cut_bottom(10.0);

    if a.set.music_style == MusicStyle::Cassette {
        cassette(ui, rect(r.x, r.cy() - 44.0, 136.0, 88.0), &t.title, (at % 4000) as f32 / 4000.0);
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
    ui.text(&player, rect(r.right() - source, r.y + 6.0, source, 16.0), ui.faint(12.0).right());
    ui.text(&t.title, rect(r.x, r.y + 2.0, r.w - source - 12.0, 22.6), ui.strong(17.0));
    ui.text(&t.artist, rect(r.x, r.y + 25.6, r.w - source - 12.0, 17.3), ui.dim(13.0));

    let keys = r.cut_bottom(34.0);
    for (b, icon, size, act, on, tip) in [
        (rect(keys.x - 8.0, keys.y + 2.0, 34.0, 30.0), "\u{E892}", 15.0, Act::Previous, t.can_previous, "Lagu sebelumnya"),
        (rect(keys.x + 26.0, keys.y, 40.0, 34.0), if t.playing { "\u{E769}" } else { "\u{E768}" }, 19.0, Act::Toggle, true, if t.playing { "Jeda" } else { "Putar" }),
        (rect(keys.x + 66.0, keys.y + 2.0, 34.0, 30.0), "\u{E893}", 15.0, Act::Next, t.can_next, "Lagu berikutnya"),
    ] {
        ui.icon_button(b, icon, size, ui.th.fg, &tr(tip), act, on);
    }

    // Lirik melayang, dan kuncinya selama menyala.
    let mut keys = keys;
    let float = keys.cut_right(34.0);
    let lit = |on: bool| if on { ui.th.accent } else { ui.th.fg };
    let (on, locked) = (lit(a.set.floating_lyrics), lit(a.set.floating_lyrics_locked));
    ui.icon_button(rect(float.x, float.y + 2.0, 34.0, 30.0), "\u{E90A}", 15.0, on, &tr("Lirik melayang"), Act::Part("lirik", "ganti", 0), true);
    if a.set.floating_lyrics {
        let b = keys.cut_right(30.0);
        ui.icon_button(rect(b.x, b.y + 2.0, 30.0, 30.0), "\u{E72E}", 13.0, locked, &tr(if a.set.floating_lyrics_locked { "Buka kunci lirik melayang" } else { "Kunci lirik melayang" }), Act::Part("lirik", "ganti-kunci", 0), true);
    }

    r.cut_top(50.9);
    r.cut_bottom(4.0);
    match &a.lyrics {
        Found::Ready(l) if l.synced => {
            let shift = a.set.lyrics_offset_ms as i64;
            let label = if shift == 0 { tr("Lirik pas") } else { format!("{:+.1} {}", shift as f32 / 1000.0, tr("dtk")).replacen('.', &habits().decimal.to_string(), 1) };
            ui.icon_button(rect(keys.right() - 26.0, keys.y + 2.0, 26.0, 30.0), "\u{E710}", 11.0, ui.th.fg, &tr("Lirik lebih lambat"), Act::LyricShift(100), true);
            let wide = ui.g.width(&label, ui.dim(12.0)).max(54.0);
            ui.text(&label, rect(keys.right() - 26.0 - wide, keys.y + 2.0, wide, 30.0), ui.dim(12.0).center());
            ui.icon_button(rect(keys.right() - 52.0 - wide, keys.y + 2.0, 26.0, 30.0), "\u{E738}", 11.0, ui.th.fg, &tr("Lirik lebih cepat"), Act::LyricShift(-100), true);

            if let Some(p) = a.part::<Lyric>() {
                p.paint_page(a, ui, rect(r.x, r.y, r.w, r.h), a.now());
            }
        }
        Found::Ready(l) => {
            let all = l.lines.iter().map(|l| l.1.as_str()).collect::<Vec<_>>().join("\n");
            ui.scroll(rect(r.x, r.y, r.w, r.h - 2.0), ScrollId::Words, |ui, r| {
                let t = ui.plain(14.0).wrap().top().line(Line::Least(21.0));
                let tall = ui.g.measure(&all, t, r.w - 12.0).1;
                ui.text(&all, rect(r.x, r.y, r.w - 12.0, tall), t);
                tall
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
            // Di tengah ruang yang tersisa antara judul dan tombolnya.
            let offline = *other == Found::Offline;
            let y = r.cy() - 2.0 - if offline { 48.6 } else { 17.3 } / 2.0;
            ui.text(&text, rect(r.x, y, r.w, 17.3), ui.dim(13.0));
            if offline {
                let label = tr("Coba lagi");
                ui.soft_button(rect(r.x, y + 23.3, ui.g.width(&label, ui.plain(13.0)) + 20.0, 25.3), &label, Act::LyricRetry, true);
            }
        }
    }
}

/// Kaset yang gulungannya berputar selama lagu berjalan; `turn` bagian putarannya, 0 sampai 1.
fn cassette(ui: &Ui, r: Rect, title: &str, turn: f32) {
    let g = ui.g;
    let (shell, paper, ink, window, tape, reel) = (rgb(0x2B2B30), rgb(0xF1E9D8), rgb(0x2A2520), rgb(0x151518), rgb(0x4A362B), rgb(0xF5F5F7));
    g.fill(r, 9.0, shell);
    let label = rect(r.x + 9.0, r.y + 8.0, r.w - 18.0, r.h - 26.0);
    g.fill(label, 4.0, paper);
    g.fill(rect(label.x, label.bottom() - 12.0, label.w, 6.0), 0.0, ui.th.accent);
    g.text(title, rect(label.x + 6.0, label.y + 3.0, label.w - 12.0, 13.0), Txt { face: Face::Classic, ..Txt::new(9.5, ink) }.bold().top());
    let hole = rect(r.x + 30.0, r.y + 27.0, r.w - 60.0, 26.0);
    g.fill(hole, 13.0, window);
    for (x, rolled) in [(hole.x + 13.0, 12.5), (hole.right() - 13.0, 9.0)] {
        let y = hole.cy();
        g.dot(x, y, rolled, tape);
        g.dot(x, y, 7.5, reel);
        for i in 0..6 {
            // Gigi di tepi dalam gulungannya: 1,8 x 3,4, mulai dari jari-jari 7,5.
            let (sin, cos) = ((turn + i as f32 / 6.0) * std::f32::consts::TAU).sin_cos();
            let at = |side: f32, out: f32| (x + cos * side + sin * out, y + sin * side - cos * out);
            g.polygon(&[at(-0.9, 7.5), at(0.9, 7.5), at(0.9, 4.1), at(-0.9, 4.1)], window);
        }
        g.dot(x, y, 3.0, window);
    }
    g.polygon(&[(r.x + 34.0, r.bottom() - 13.0), (r.right() - 34.0, r.bottom() - 13.0), (r.right() - 27.0, r.bottom()), (r.x + 27.0, r.bottom())], window);
}
