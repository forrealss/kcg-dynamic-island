//! Ukuran dan penempatan widget. Semua ukuran pas dengan kelipatan grid, jadi widget yang bersebelahan berjarak sama.
use crate::settings::{Widget, WidgetSize};

pub const CELL: f64 = 44.0;
pub const GAP: f64 = 8.0;
const SHORT: f64 = 4.0 * CELL - GAP;
const LONG: f64 = 8.0 * CELL - GAP;

/// Warna kartu yang bisa dipilih; yang pertama mengikuti tema.
pub const COLORS: [&str; 7] = ["", "#FFD666", "#FFB37A", "#FF9BAE", "#D3A6FF", "#8FC4FF", "#8FE0B0"];
pub const MOST: usize = 24;

/// Lebar dan tinggi, dalam satuan tampilan.
pub type Area = (f64, f64);

pub fn size(s: WidgetSize) -> Area {
    match s {
        WidgetSize::Small => (SHORT, SHORT),
        WidgetSize::Wide => (LONG, SHORT),
        WidgetSize::Tall => (SHORT, LONG),
        WidgetSize::Large => (LONG, LONG),
    }
}

/// Apakah keduanya berjarak kurang dari `gap`.
fn close((ax, ay, a): (f64, f64, WidgetSize), (bx, by, b): (f64, f64, WidgetSize), gap: f64) -> bool {
    let ((aw, ah), (bw, bh)) = (size(a), size(b));
    ax < bx + bw + gap && bx < ax + aw + gap && ay < by + bh + gap && by < ay + ah + gap
}
fn bounds(w: &Widget) -> (f64, f64, WidgetSize) {
    (w.x, w.y, w.size)
}

/// Posisi yang pasti terlihat di dalam area kerja; bila diminta, dirapatkan ke grid atau ke tepi terdekat.
pub fn place((x, y): (f64, f64), s: WidgetSize, area: Area, margin: f64, snap: bool) -> (f64, f64) {
    let axis = |at: f64, length: f64, area: f64| {
        let last = margin.max(area - margin - length);
        let at = at.clamp(margin.min(last), last);
        if !snap {
            return at;
        }
        let on_grid = margin + ((at - margin) / CELL).round_ties_even() * CELL;
        // Lebar layar jarang pas kelipatan grid, jadi tepi kanan dan bawah juga menjadi tempat merapat.
        if on_grid > last || (at - last).abs() < (at - on_grid).abs() { last } else { on_grid }
    };
    let (w, h) = size(s);
    (axis(x, w, area.0), axis(y, h, area.1))
}

/// Menggeser widget setelah jarak tepinya diubah. Tiap widget mengikuti grid asalnya, dari kiri atau dari kanan;
/// yang ditaruh bebas hanya dijaga supaya tidak lebih dekat ke tepi.
pub fn shift(widgets: &[Widget], before: f64, after: f64, area: impl Fn(&Widget) -> Area) -> Vec<Widget> {
    let on_grid = |distance: f64| (distance - (distance / CELL).round_ties_even() * CELL).abs() < 0.6;
    let axis = |at: f64, length: f64, space: f64| {
        let (mut first, last) = (on_grid(at - before), on_grid(space - before - length - at));
        if first && last {
            first = at + length / 2.0 <= space / 2.0;
        }
        if first { at + after - before } else if last { at + before - after } else { at }
    };
    let mut moved: Vec<Widget> = vec![];
    for (i, w) in widgets.iter().enumerate() {
        let ((wide, tall), room) = (size(w.size), area(w));
        let (mut x, mut y) = place((axis(w.x, wide, room.0), axis(w.y, tall, room.1)), w.size, room, after, false);
        // Kolomnya bisa jadi tidak muat lagi. Yang memang ditumpuk pengguna dibiarkan.
        let crowded = moved.iter().zip(widgets).any(|(o, old)| o.monitor == w.monitor && close(bounds(o), (x, y, w.size), 0.0) && !close(bounds(old), bounds(&widgets[i]), 0.0));
        if crowded {
            (x, y) = find_free(moved.iter().filter(|o| o.monitor == w.monitor), w.size, room, after);
        }
        moved.push(Widget { x, y, ..w.clone() });
    }
    moved
}

/// Tempat kosong pertama, dari kanan atas ke bawah lalu ke kiri; ikon desktop biasanya di kiri.
pub fn find_free<'a>(others: impl Iterator<Item = &'a Widget>, s: WidgetSize, area: Area, margin: f64) -> (f64, f64) {
    let taken: Vec<_> = others.map(bounds).collect();
    let (w, h) = size(s);
    let mut x = area.0 - margin - w;
    while x >= margin {
        let mut y = margin;
        while y + h <= area.1 - margin {
            if !taken.iter().any(|t| close(*t, (x, y, s), GAP - 0.5)) {
                return (x, y);
            }
            y += CELL;
        }
        x -= CELL;
    }
    (margin.max(area.0 - margin - w), margin)
}

/// Menyusun ulang semua widget dari pojok kanan atas layar utama.
pub fn arrange(widgets: &[Widget], area: Area, margin: f64) -> Vec<Widget> {
    let mut placed: Vec<Widget> = vec![];
    for w in widgets {
        let (x, y) = find_free(placed.iter(), w.size, area, margin);
        placed.push(Widget { x, y, monitor: String::new(), ..w.clone() });
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::WidgetKind;

    const ROOM: Area = (1536.0, 824.0);
    const M: f64 = 16.0;

    fn new(x: f64, y: f64, size: WidgetSize, id: &str) -> Widget {
        Widget { id: id.into(), kind: WidgetKind::Note, size, x, y, monitor: String::new(), color: String::new(), note: 0, folder: String::new(), cities: vec![], items: vec![] }
    }
    fn small(x: f64, y: f64, id: &str) -> Widget {
        new(x, y, WidgetSize::Small, id)
    }

    #[test]
    fn yang_bersebelahan_berjarak_satu_celah() {
        assert_eq!((size(WidgetSize::Small), size(WidgetSize::Large)), ((168.0, 168.0), (344.0, 344.0)));
        assert_eq!(2.0 * size(WidgetSize::Small).0 + GAP, size(WidgetSize::Wide).0);
        for s in [WidgetSize::Small, WidgetSize::Wide, WidgetSize::Tall, WidgetSize::Large] {
            let (w, h) = crate::parts::widget_art::extent(s);
            assert_eq!((w as f64, h as f64), size(s), "gambarnya seukuran jendelanya");
        }
    }

    #[test]
    fn yang_dilepas_merapat_dan_tetap_terlihat() {
        let cases = [
            ((0.0, 0.0), (16.0, 16.0)),
            ((70.0, 60.0), (60.0, 60.0)),
            ((1349.0, 645.0), (1352.0, 640.0)),
            ((9999.0, 9999.0), (1352.0, 640.0)),
            ((-500.0, -80.0), (16.0, 16.0)),
        ];
        for (at, to) in cases {
            assert_eq!(place(at, WidgetSize::Small, ROOM, M, true), to, "{at:?}");
        }
        assert_eq!(place((71.5, 63.0), WidgetSize::Small, ROOM, M, false), (71.5, 63.0));
        assert_eq!(place((300.0, 300.0), WidgetSize::Large, (320.0, 320.0), M, true), (M, M), "layarnya lebih kecil dari widgetnya");
    }

    #[test]
    fn jarak_tepi_menggeser_tiap_widget_dengan_tepinya_sendiri() {
        // Kiri atas, kanan atas, dan yang ditaruh bebas di tengah.
        let all = [small(M, M, "kiri"), small(ROOM.0 - M - 168.0, M, "kanan"), small(701.5, 333.0, "bebas")];
        let moved = shift(&all, M, 40.0, |_| ROOM);
        assert_eq!(moved.iter().map(|w| (w.x, w.y)).collect::<Vec<_>>(), [(40.0, 40.0), (ROOM.0 - 40.0 - 168.0, 40.0), (701.5, 333.0)]);
        assert_eq!(shift(&moved, 40.0, M, |_| ROOM), all, "kembali tepat ke tempat semula");

        // Satu kolom penuh tidak muat lagi dengan jarak yang lebih besar; tidak ada yang bertumpuk.
        let column: Vec<Widget> = (0..4).map(|i| small(M, M + i as f64 * 176.0, &i.to_string())).collect();
        let tight = shift(&column, M, 60.0, |_| (ROOM.0, 4.0 * 176.0 + M));
        for i in 0..4 {
            assert!(tight[..i].iter().all(|o| !close(bounds(o), bounds(&tight[i]), 0.0)), "{i}");
        }
    }

    #[test]
    fn widget_baru_mengisi_tempat_kosong_dari_kanan_atas() {
        let mut placed: Vec<Widget> = vec![];
        for s in [WidgetSize::Wide, WidgetSize::Small, WidgetSize::Small, WidgetSize::Large, WidgetSize::Tall] {
            let (x, y) = find_free(placed.iter(), s, ROOM, M);
            placed.push(new(x, y, s, &placed.len().to_string()));
        }
        assert_eq!((placed[0].x, placed[0].y), (ROOM.0 - M - 344.0, M));
        assert_eq!((placed[1].x, placed[1].y), (ROOM.0 - M - 168.0, M + 176.0));
        for (i, w) in placed.iter().enumerate() {
            let (wide, tall) = size(w.size);
            assert!(w.x >= M && w.y >= M && w.x + wide <= ROOM.0 - M && w.y + tall <= ROOM.1 - M);
            assert!(placed[..i].iter().all(|o| !close(bounds(o), bounds(w), GAP - 0.5)));
        }
        assert_eq!(find_free([].iter(), WidgetSize::Large, (200.0, 200.0), M), (M, M), "tetap diberi tempat walau tidak muat");
    }

    #[test]
    fn susun_ulang_mengembalikan_semuanya_ke_layar_utama() {
        let note = Widget { monitor: r"\\.\DISPLAY9".into(), note: 7, color: "#FFD666".into(), ..small(9000.0, 9000.0, "a") };
        let all = arrange(&[note, small(9000.0, 9000.0, "b")], ROOM, M);
        assert_eq!((all[0].note, all[0].color.as_str(), all[0].monitor.as_str()), (7, "#FFD666", ""));
        assert_ne!(all[0].y, all[1].y);
    }
}
