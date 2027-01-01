use crate::{
    Act, ScrollId,
    app::App,
    core::{lyrics::Found, media::clock},
    geom::{Rect, rect},
    gfx::Txt,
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
        ui.empty(r, "Belum ada musik yang diputar", "Putar lagu di Spotify, browser, atau pemutar lain. Kontrolnya muncul di sini.", 20.0);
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

    let cover = rect(r.x, r.cy() - 68.0, 136.0, 136.0);
    ui.g.fill(cover, 14.0, ui.th.soft);
    match &a.cover {
        Some((pic, _)) => ui.g.picture(pic, cover, 14.0),
        None => ui.glyph("\u{E8D6}", cover, 40.0, ui.th.faint),
    }
    r.cut_left(158.0);

    let player = t.player();
    let source = ui.g.width(&player, ui.faint(12.0));
    ui.text(&player, rect(r.right() - source, r.y + 6.0, source + 1.0, 17.0), ui.faint(12.0));
    ui.text(&t.title, rect(r.x, r.y + 2.0, r.w - source - 12.0, 24.0), ui.strong(17.0));
    ui.text(&t.artist, rect(r.x, r.y + 26.0, r.w, 18.0), ui.dim(13.0));

    let keys = r.cut_bottom(34.0);
    ui.icon_button(rect(keys.x - 8.0, keys.y + 2.0, 34.0, 30.0), "\u{E892}", 15.0, ui.th.fg, Act::Previous, t.can_previous);
    ui.icon_button(rect(keys.x + 26.0, keys.y, 40.0, 34.0), if t.playing { "\u{E769}" } else { "\u{E768}" }, 19.0, ui.th.fg, Act::Toggle, true);
    ui.icon_button(rect(keys.x + 66.0, keys.y + 2.0, 34.0, 30.0), "\u{E893}", 15.0, ui.th.fg, Act::Next, t.can_next);

    r.cut_top(52.0);
    r.cut_bottom(4.0);
    match &a.lyrics {
        Found::Ready(l) if l.synced => {
            let shift = a.set.lyrics_offset;
            let label = if shift == 0 { "Lirik pas".into() } else { format!("{:+.1} dtk", shift as f32 / 1000.0).replace('.', ",") };
            ui.icon_button(rect(keys.right() - 26.0, keys.y + 2.0, 26.0, 30.0), "\u{E710}", 11.0, ui.th.fg, Act::LyricShift(100), true);
            ui.text(&label, rect(keys.right() - 86.0, keys.y + 2.0, 60.0, 30.0), ui.dim(12.0).center());
            ui.icon_button(rect(keys.right() - 112.0, keys.y + 2.0, 26.0, 30.0), "\u{E738}", 11.0, ui.th.fg, Act::LyricShift(-100), true);

            let now = l.index(at + shift);
            let first = now.unwrap_or(0).saturating_sub(1);
            let mut y = r.y;
            for (i, (start, words)) in l.lines.iter().enumerate().skip(first) {
                let sung = now == Some(i);
                let t = if sung { ui.strong(21.0).wrap().top() } else { Txt { color: ui.th.faint, ..ui.plain(15.0) }.wrap().top() };
                let words = if words.is_empty() { "♪" } else { words };
                let tall = ui.g.measure(words, t, r.w).1;
                if y + tall > r.bottom() + 4.0 {
                    break;
                }
                let area = rect(r.x, y, r.w, tall);
                let t = if a.track.as_ref().is_some_and(|t| t.can_seek) && !sung && ui.over(area) { Txt { color: ui.th.fg, ..t } } else { t };
                ui.text(words, area, t);
                ui.hit(area, Act::LyricAt(*start));
                y += tall + 7.0;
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
                Found::Loading => "Mencari lirik…",
                Found::Missing => "Lirik belum ditemukan untuk lagu ini.",
                Found::Instrumental => "Lagu instrumental.",
                Found::Offline => "Lirik tidak bisa diambil. Periksa koneksi internet.",
                _ => &t.album,
            };
            ui.text(text, rect(r.x, r.y, r.w, 22.0), ui.dim(13.0));
            if *other == Found::Offline {
                ui.soft_button(rect(r.x, r.y + 28.0, 90.0, 28.0), "Coba lagi", Act::LyricRetry, true);
            }
        }
    }
}
