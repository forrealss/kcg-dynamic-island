//! Semua aplikasi di Spotlight: pilihan jenisnya, yang disematkan di baris teratas, lalu sisanya menurut nama.
use super::{GRID, WIDE, act, ring};
use crate::{
    app::App,
    core::{
        docking::KnownApp,
        search::{
            kinds::{self, AppKind},
            score,
        },
        start,
    },
    geom::{Rect, rect},
    gfx::Txt,
    lang::t,
    motion::{Anim, Ease},
    parts::dock_icons::dock_icon,
    settings::DockItem,
    ui::Ui,
    win::{apps::Installed, icons, keys::*},
};
use std::{cell::Cell, collections::HashSet};

const ACROSS: usize = 7;
/// Lebar dan tinggi tiap selnya, dan sisi ikonnya.
const CELL: (f32, f32) = (100.0, 92.0);
const ICON: f32 = 46.0;
/// Jarak baris jenisnya dari atas, dan tepi kiri dan kanannya.
const ABOVE: f32 = 10.0;
const SIDE: f32 = 16.0;
const CHIP: f32 = 27.3;
/// Ruang di kiri dan atas isi daftarnya, supaya bingkai sel yang dipilih tidak terpotong.
const SLACK: f32 = 3.0;

enum Row {
    /// Dari sel nomor sekian sampai sebelum sekian.
    Cells(usize, usize),
    /// Garis di antara yang disematkan dan sisanya.
    Rule,
    Nothing,
}

pub struct Drawer {
    pub known: Vec<(KnownApp, AppKind)>,
    kinds: Vec<AppKind>,
    kind: Option<AppKind>,
    rows: Vec<(f32, f32, Row)>,
    /// Isi semua selnya menurut urutan tampilnya; yang disematkan muncul dua kali.
    pub cells: Vec<KnownApp>,
    /// Yang paling cocok dengan ketikannya; dibuka dengan Enter.
    pub first: Option<KnownApp>,
    /// Geseran baris jenisnya, dan paling jauh sampai mana.
    slide: Anim,
    most: Cell<f32>,
}
impl Default for Drawer {
    fn default() -> Drawer {
        Drawer { known: vec![], kinds: vec![], kind: None, rows: vec![], cells: vec![], first: None, slide: Anim::still(0.0), most: Cell::new(0.0) }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}
pub fn pin_of<'a>(a: &'a App, app: &KnownApp) -> Option<&'a DockItem> {
    a.set.start_pins.iter().find(|p| same(&p.target, &app.target))
}

impl Drawer {
    /// Benar bila daftarnya memang berubah.
    pub fn load(&mut self, apps: &[Installed]) -> bool {
        let mut seen = HashSet::new();
        let fresh = apps.iter().filter(|x| !start::is_noise(&x.name) && seen.insert((&x.name, &x.target)));
        let next: Vec<_> = fresh.map(|x| (KnownApp { name: x.name.clone(), target: x.target.clone(), path: x.path.clone() }, kinds::of(&x.name, &x.path))).collect();
        let changed = next != self.known;
        if changed {
            self.kinds = next.iter().map(|x| x.1).collect();
            self.kinds.sort();
            self.kinds.dedup();
            self.known = next;
        }
        changed
    }
    /// Kembali ke semua jenis, saat daftarnya baru dibuka.
    pub fn open(&mut self, a: &App) {
        (self.kind, self.slide) = (None, Anim::still(0.0));
        self.fill(a, "");
    }
    /// Pilihan jenisnya diklik: 0 berarti semua.
    pub fn choose(&mut self, a: &App, n: usize, query: &str) {
        self.kind = n.checked_sub(1).and_then(|i| self.kinds.get(i).copied());
        self.fill(a, query);
    }

    pub fn fill(&mut self, a: &App, query: &str) {
        let query = query.trim();
        let all = self.known.iter().filter(|x| self.kind.is_none_or(|k| k == x.1)).map(|x| &x.0);
        let shown: Vec<KnownApp> = if query.is_empty() {
            all.cloned().collect()
        } else {
            let mut fits: Vec<(i32, &KnownApp)> = all.map(|x| (score(&x.name, query), x)).filter(|x| x.0 > 0).collect();
            fits.sort_by_key(|x| -x.0);
            fits.into_iter().map(|x| x.1.clone()).collect()
        };
        self.first = if query.is_empty() { None } else { shown.first().cloned() };
        (self.cells, self.rows) = (vec![], vec![]);
        // Yang disematkan berada di baris paling atas, terpisah garis dari sisanya.
        let pins = &a.set.start_pins;
        if query.is_empty() && self.kind.is_none() && !pins.is_empty() {
            let known = &self.known;
            self.cells = pins.iter().map(|p| known.iter().find(|x| same(&x.0.target, &p.target)).map_or_else(|| KnownApp { name: p.name.clone(), target: p.target.clone(), ..Default::default() }, |x| x.0.clone())).collect();
            self.lines(0);
            self.push(13.0, Row::Rule);
        }
        let from = self.cells.len();
        if shown.is_empty() {
            self.push(32.0, Row::Nothing);
        }
        self.cells.extend(shown);
        self.lines(from);
    }
    fn push(&mut self, tall: f32, row: Row) {
        let y = self.rows.last().map_or(0.0, |r| r.0 + r.1);
        self.rows.push((y, tall, row));
    }
    fn lines(&mut self, from: usize) {
        for i in (from..self.cells.len()).step_by(ACROSS) {
            self.push(CELL.1, Row::Cells(i, (i + ACROSS).min(self.cells.len())));
        }
    }

    /// Daerah selnya di dalam badan panelnya.
    pub fn view(body: Rect) -> Rect {
        let top = ABOVE + CHIP + 6.0 - SLACK;
        rect(body.x + SIDE - SLACK, body.y + top, body.w - SIDE - 4.0 + SLACK, body.h - top - 8.0)
    }
    /// Kotak sel ini dari atas isi daftarnya.
    pub fn place(&self, i: usize) -> Option<Rect> {
        self.rows.iter().find_map(|(y, tall, row)| match row {
            Row::Cells(from, to) if (*from..*to).contains(&i) => Some(rect(SLACK + (i - from) as f32 * CELL.0, SLACK + y, CELL.0, *tall)),
            _ => None,
        })
    }
    /// Sel yang dituju tombol panah dari sel ini; None berarti kembali ke kolom ketiknya.
    pub fn next(&self, i: usize, key: VIRTUAL_KEY) -> Option<usize> {
        let last = self.cells.len().saturating_sub(1);
        match key {
            VK_LEFT => Some(i.saturating_sub(1)),
            VK_RIGHT => Some((i + 1).min(last)),
            _ => {
                let lines: Vec<(usize, usize)> = self.rows.iter().filter_map(|r| if let Row::Cells(from, to) = r.2 { Some((from, to)) } else { None }).collect();
                let at = lines.iter().position(|l| (l.0..l.1).contains(&i))?;
                let column = i - lines[at].0;
                let to = if key == VK_DOWN { lines.get(at + 1) } else { at.checked_sub(1).and_then(|n| lines.get(n)) };
                // Dari baris teratas, panah atas kembali ke kolom ketiknya.
                to.map(|l| (l.0 + column).min(l.1 - 1)).or((key == VK_DOWN).then_some(i))
            }
        }
    }
    /// Roda mouse di atas baris jenisnya; benar bila memang ada yang bisa digeser.
    pub fn wheel(&mut self, a: &App, by: f32, now: f64) -> bool {
        let most = self.most.get();
        if most <= 0.0 {
            return false;
        }
        // Roda yang diputar cepat tetap pelan: tujuannya tidak pernah lebih jauh dari dua gerigi.
        let here = self.slide.at(now);
        let to = (self.slide.to() - by * 40.0).clamp((here - 80.0).max(0.0), (here + 80.0).min(most));
        self.slide.go(now, to, a.ms(420.0), Ease::Smooth);
        true
    }
    /// Baris jenisnya lebih lebar dari tempatnya.
    pub fn slides(&self) -> bool {
        self.most.get() > 0.0
    }
    /// Baris jenisnya diseret sejauh `by`.
    pub fn drag(&mut self, by: f32, now: f64) {
        self.slide = Anim::still((self.slide.at(now) - by).clamp(0.0, self.most.get()));
    }
    /// Nomor pilihan jenisnya sekarang, 0 untuk semua.
    #[cfg(test)]
    pub fn chosen(&self) -> usize {
        self.kind.and_then(|k| self.kinds.iter().position(|x| *x == k)).map_or(0, |i| i + 1)
    }
    pub fn moving(&self, now: f64) -> bool {
        self.slide.moving(now)
    }
    /// Titik ini ada di baris jenisnya.
    pub fn on_kinds(body: Rect, y: f32) -> bool {
        (body.y..body.y + ABOVE + CHIP + 6.0).contains(&y)
    }

    /// `k` skala layarnya, dan `focus` sel yang dipilih dengan papan ketik.
    pub fn paint(&self, a: &App, ui: &mut Ui, body: Rect, k: f32, focus: Option<usize>, now: f64) {
        let row = rect(body.x + SIDE, body.y + ABOVE, body.w - 2.0 * SIDE, CHIP);
        let shift = self.slide.at(now).min(self.most.get());
        ui.g.clip(row);
        let mut x = row.x - shift;
        for (i, kind) in [None].into_iter().chain(self.kinds.iter().copied().map(Some)).enumerate() {
            let label = kind.map_or_else(|| t("Semua"), |k| t(k.name()));
            // Yang tergeser keluar tidak ikut menerima klik.
            let wide = ui.g.width(&label, if kind == self.kind { ui.strong(13.0) } else { ui.dim(13.0) }) + 20.0;
            let seen = x + wide > row.x && x < row.right();
            x = if seen { ui.small_chip(x, row.y, &label, kind == self.kind, act("jenis", i), true) } else { x + wide } + 4.0;
        }
        ui.g.unclip();
        self.most.set((x + shift - row.x - row.w).max(0.0));

        let view = Drawer::view(body);
        ui.scroll(view, GRID, |ui, r| {
            let mut chosen = None;
            for (y, tall, row) in &self.rows {
                let line = rect(r.x + SLACK, r.y + SLACK + y, r.w - SLACK, *tall);
                if line.bottom() <= view.y || line.y >= view.bottom() {
                    continue;
                }
                match row {
                    Row::Cells(from, to) => {
                        for i in *from..*to {
                            let b = rect(line.x + (i - from) as f32 * CELL.0, line.y, CELL.0, CELL.1);
                            self.cell(a, ui, b, i, k);
                            if focus == Some(i) {
                                chosen = Some(b);
                            }
                        }
                    }
                    Row::Rule => ui.g.fill(rect(line.x + 6.0, line.y + 4.0, line.w - 20.0, 1.0), 0.0, ui.th.track),
                    Row::Nothing => ui.text(&t("Tidak ada aplikasi yang cocok"), rect(line.x + 10.0, line.y + 14.0, line.w - 10.0, 18.0), ui.dim(13.0).top()),
                }
            }
            // Bingkainya digambar terakhir, supaya tidak tertutup sel di sebelahnya.
            if let Some(b) = chosen {
                ring(ui, b);
            }
            self.rows.last().map_or(0.0, |r| r.0 + r.1) + SLACK
        });
    }
    fn cell(&self, a: &App, ui: &mut Ui, b: Rect, i: usize, k: f32) {
        let app = &self.cells[i];
        if app.name.chars().count() > 14 {
            ui.tip(b, &app.name, false);
        }
        ui.right(b, act("menu", i));
        let share = ui.row(b, false, act("aplikasi", i));
        let name = Txt::new(12.0, ui.th.fg.fade(share)).center().top().flush();
        let inside = ui.g.middle(b, ICON, ICON + 7.0 + ui.g.snap(name.tall()));
        let custom = pin_of(a, app).map_or("", |p| &p.icon);
        if let Some(p) = dock_icon(a, &app.target, &app.name, custom, (ICON * k.max(1.25)).ceil() as u32) {
            ui.g.alpha.set(share);
            ui.g.picture(&p, icons::inside(&p, rect(inside.x, inside.y, ICON, ICON)), 0.0);
            ui.g.alpha.set(1.0);
        }
        ui.text(&app.name, rect(b.x + 5.0, inside.y + ICON + 7.0, b.w - 10.0, 17.0), name);
    }
}

/// Selnya memenuhi lebar panelnya.
const _: () = assert!(ACROSS as f32 * CELL.0 <= WIDE - SIDE - 24.0);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::trial;

    fn installed(names: &[&str]) -> Vec<Installed> {
        names.iter().map(|n| Installed { name: (*n).into(), target: (*n).into(), path: String::new() }).collect()
    }

    #[test]
    fn disusun_dengan_sematan_di_baris_teratas() {
        trial("laci", |a| {
            let mut d = Drawer::default();
            let names = ["Aneh", "Blender", "Chrome", "Discord", "Edge", "Figma", "Uninstall Aneh", "Spotify", "Word"];
            assert!(d.load(&installed(&names)) && !d.load(&installed(&names)), "yang sama tidak dihitung berubah");
            assert_eq!(d.known.len(), 8, "pencopot aplikasi tidak ikut");
            a.set.start_pins = ["Word", "Chrome", "Sudah dicopot"].map(|n| DockItem::app(n, n)).into();
            d.open(a);
            let name = |d: &Drawer, i: usize| d.cells[i].name.clone();
            assert_eq!((d.cells.len(), name(&d, 0), name(&d, 2), name(&d, 3)), (11, "Word".into(), "Sudah dicopot".into(), "Aneh".into()));
            // Dari sematan kedua turun ke sel di bawahnya, lalu ke baris yang lebih pendek, dan kembali ke atas.
            assert_eq!((d.next(1, VK_DOWN), d.next(4, VK_DOWN), d.next(10, VK_DOWN)), (Some(4), Some(10), Some(10)));
            assert_eq!((d.next(4, VK_UP), d.next(9, VK_UP), d.next(1, VK_UP)), (Some(1), Some(2), None));
            assert_eq!((d.next(0, VK_LEFT), d.next(2, VK_RIGHT), d.next(10, VK_RIGHT)), (Some(0), Some(3), Some(10)));
            d.fill(a, "chr");
            assert_eq!((d.cells.len(), d.first.as_ref().map(|x| x.name.as_str())), (1, Some("Chrome")), "sematan tidak tampil selagi mencari");
            d.fill(a, "zzz");
            assert!(d.cells.is_empty() && d.first.is_none() && matches!(d.rows[..], [(_, _, Row::Nothing)]));
            // Jenisnya hanya yang ada isinya, menurut urutannya; nomor nol berarti semua.
            assert_eq!(d.kinds.first(), Some(&AppKind::Work));
            d.choose(a, 1, "");
            assert_eq!(d.cells.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Word"]);
            d.choose(a, 0, "");
            assert_eq!(d.cells.len(), 11);
        });
    }
}
