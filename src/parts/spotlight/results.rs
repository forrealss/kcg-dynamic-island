//! Hasil pencarian Spotlight: yang terbaik di atas, lalu kelompok menurut jenisnya, dengan rincian yang terpilih di sebelah kanan.
use super::{LIST, NAME, act, glyph, ring};
use crate::{
    app::App,
    clock,
    core::{
        culture, preview,
        search::{
            groups::{self, Kind},
            kinds, score,
        },
    },
    geom::{Rect, rect},
    gfx::Txt,
    lang::{f, t},
    parts::find::{Found, Run, ask_row, web_row},
    ui::Ui,
    win::{apps::Installed, files, icons, region},
};
use std::{path::Path, sync::mpsc::Sender};

/// Ukuran ikon hasil terbaik dan gambar di rinciannya dalam piksel, yang hanya dipakai di sini. `k` skala layarnya.
pub fn large(k: f32) -> [u32; 2] {
    [96, (160.0 * k.max(1.0)).ceil() as u32]
}

/// Tinggi hasil terbaik, baris biasa, dan judul kelompok.
const TOP: f32 = 58.0;
const ROW: f32 = 36.0;
const HEAD: f32 = 32.0;
/// Lebar rinciannya, dan tinggi tiap tindakannya.
const RIGHT: f32 = 292.0;
const ACTION: f32 = 32.0;
/// Jarak isi daftarnya dari tepi atas dan bawah.
const EDGE: f32 = 10.0;
/// Berkas baru dicari setelah ketikannya berhenti selama ini, paling banyak sekian.
pub const PAUSE: f64 = 120.0;
const FILES: usize = 24;

enum Line {
    Head(Kind, usize),
    Best(usize),
    Row(usize),
}

/// Ukuran berkasnya, dan kapan terakhir diubah (jam setempat).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Facts {
    pub size: Option<u64>,
    pub changed: i64,
}

/// Yang bisa dilakukan dengan hasil yang terpilih.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Do {
    Run,
    Reveal,
    Pin,
    CopyPath,
}

/// Yang harus terlihat di daftarnya setelah isinya atau pilihannya berganti.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reveal {
    Start,
    Chosen,
}

#[derive(Default)]
pub struct Results {
    /// Yang sedang dicari, tanpa spasi di ujungnya.
    pub query: String,
    quick: Vec<Found>,
    files: Vec<Found>,
    elsewhere: Vec<Found>,
    /// Kelompok yang diminta ditampilkan lebih banyak.
    open: Vec<Kind>,
    best: Option<Found>,
    lines: Vec<(f32, f32, Line)>,
    pub rows: Vec<Found>,
    pub at: usize,
    /// Pilihannya sudah dipindah dengan papan ketik.
    moved: bool,
    pub due: Option<f64>,
    finder: Option<Sender<String>>,
    facts: (String, Option<Facts>),
    pub reveal: Option<Reveal>,
}

fn same(a: &Found, b: &Found) -> bool {
    (a.kind, &a.title, &a.icon, &a.detail) == (b.kind, &b.title, &b.icon, &b.detail)
}
fn name_of(kind: Kind) -> String {
    match kind {
        Kind::Answer => t("Jawaban"),
        Kind::Command => t("Perintah"),
        Kind::App => t("Aplikasi lain"),
        Kind::Setting => t("Pengaturan Windows"),
        Kind::Page => "KCG Notch".into(),
        Kind::Folder => t("Folder"),
        Kind::File => t("Berkas"),
        Kind::Web => t("Di web"),
    }
}
/// Nama folder terakhirnya, atau seluruhnya bila tidak punya.
fn last(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().filter(|n| !n.is_empty()).unwrap_or(path)
}
pub fn read(path: &str) -> Option<Facts> {
    let m = std::fs::metadata(path).ok()?;
    let at = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(Facts { size: m.is_file().then(|| m.len()), changed: at + clock::offset() })
}

impl Results {
    pub fn selected(&self) -> Option<&Found> {
        self.rows.get(self.at)
    }
    /// Tinggi yang dibutuhkan daftarnya.
    pub fn wanted(&self) -> f32 {
        24.0 + self.lines.last().map_or(0.0, |l| l.0 + l.1)
    }
    /// Tinggi yang cukup untuk rincian di sebelah kanan.
    pub fn least(&self) -> f32 {
        if self.rows.iter().any(|r| !r.file.is_empty()) { 388.0 } else { 320.0 }
    }

    pub fn search(&mut self, a: &mut App, text: &str, apps: &[Installed], now: f64) {
        let text = text.trim();
        if text != self.query {
            self.open.clear();
            self.moved = false;
        }
        self.query = text.to_owned();
        (self.quick, self.elsewhere) = (vec![], vec![]);
        if !text.is_empty() {
            self.quick = a.find_all(text, apps);
            // Enter mencari di web, bukan bertanya ke AI yang berbayar.
            self.elsewhere.push(web_row(text));
            self.elsewhere.extend(ask_row(text, a.asks().as_ref()));
        }
        // Berkas dari ketikan sebelumnya hanya dipertahankan bila masih cocok, supaya Enter tidak membuka yang salah.
        let wanted = text.chars().count() >= 2 && a.set.search_files;
        self.files.retain(|x| wanted && score(&x.title, text) > 0);
        self.due = wanted.then_some(now + PAUSE);
        self.best = None;
        self.build(a, None);
    }
    /// Ketikannya sudah berhenti: berkasnya mulai dicari.
    pub fn step(&mut self, a: &App, now: f64) {
        if self.due.is_some_and(|d| now >= d) {
            self.due = None;
            if !cfg!(test) {
                let finder = self.finder.get_or_insert_with(|| files::start(a.link(), NAME, FILES));
                let _ = finder.send(self.query.clone());
            }
        }
    }
    pub fn found(&mut self, a: &App, found: files::Found) {
        if found.query != self.query {
            return; // sudah mengetik yang lain
        }
        let all = found.all.into_iter().filter(|p| !p.0.to_lowercase().ends_with(".lnk"));
        self.files = all.map(|(p, folder)| Found::file(p, folder, &self.query)).collect();
        // Yang sedang disorot tetap disorot walau berkas menyusul. Kecuali sejauh ini hanya ada "cari di web": berkasnya pasti lebih dicari.
        let chosen = self.selected().filter(|x| x.kind != Kind::Web || self.moved).cloned();
        self.build(a, chosen);
    }
    /// Menampilkan lebih banyak dari kelompok ini.
    pub fn more(&mut self, a: &App, nth: usize) {
        if let Some((_, _, Line::Head(kind, _))) = self.lines.get(nth) {
            self.open.push(*kind);
            let chosen = self.selected().cloned();
            self.build(a, chosen);
        }
    }

    fn build(&mut self, a: &App, keep: Option<Found>) {
        let quick = &self.quick;
        let fresh = self.files.iter().filter(|x| quick.iter().all(|q| q.icon.is_none() || q.icon != x.icon));
        let all: Vec<Found> = quick.iter().chain(fresh).chain(&self.elsewhere).cloned().collect();
        let old = self.best.as_ref().and_then(|b| all.iter().position(|x| same(x, b)));
        let groups = groups::build(&all, |x| x.kind, |x| x.score, &self.open, old);
        self.best = groups.first().filter(|g| g.kind.is_none()).and_then(|g| g.items.first().cloned());
        (self.lines, self.rows) = (vec![], vec![]);
        let mut y = 0.0;
        for g in groups {
            if let Some(kind) = g.kind {
                self.lines.push((y, HEAD, Line::Head(kind, g.hidden)));
                y += HEAD;
            }
            for x in g.items {
                let (tall, line) = if g.kind.is_none() { (TOP, Line::Best(self.rows.len())) } else { (ROW, Line::Row(self.rows.len())) };
                self.lines.push((y, tall, line));
                self.rows.push(x);
                y += tall;
            }
        }
        self.reveal = Some(if keep.is_some() { Reveal::Chosen } else { Reveal::Start });
        let at = keep.and_then(|k| self.rows.iter().position(|x| same(x, &k))).unwrap_or(0);
        self.select(a, at);
    }
    pub fn select(&mut self, a: &App, at: usize) {
        self.at = at;
        let Some(x) = self.selected().filter(|x| matches!(x.kind, Kind::File | Kind::Folder)) else { return };
        // Folder jaringan bisa lama menjawab.
        if x.file != self.facts.0 && !x.file.starts_with(r"\\") {
            let path = x.file.clone();
            self.facts = (path.clone(), None);
            a.background(move || (read(&path), path), |a, (facts, path)| a.with::<super::Spotlight>(|s, _| s.learn(&path, facts)));
        }
    }
    /// Keterangan berkasnya sudah dibaca.
    pub fn learn(&mut self, path: &str, facts: Option<Facts>) {
        if self.facts.0 == path {
            self.facts.1 = facts;
        }
    }
    pub fn go(&mut self, a: &App, by: i32) {
        if !self.rows.is_empty() {
            self.moved = true;
            self.select(a, (self.at as i32 + by).rem_euclid(self.rows.len() as i32) as usize);
            self.reveal = Some(if self.at == 0 { Reveal::Start } else { Reveal::Chosen });
        }
    }
    /// Letak baris yang terpilih dari atas isi daftarnya: tepi atas dan bawahnya.
    pub fn place(&self) -> Option<(f32, f32)> {
        self.lines.iter().find(|l| matches!(l.2, Line::Best(i) | Line::Row(i) if i == self.at)).map(|l| (EDGE + l.0, EDGE + l.0 + l.1))
    }

    /// Ikonnya, teksnya, pintasannya, dan yang dilakukan.
    pub fn actions(&self, a: &App) -> Vec<(&'static str, String, &'static str, Do)> {
        let Some(x) = self.selected().filter(|x| !x.waits()) else { return vec![] };
        let main = match (&x.run, x.kind) {
            (Run::Copy(_), _) => "Salin",
            (Run::Ask(_), _) => "Tanya AI",
            (_, Kind::Command) => "Jalankan",
            (_, Kind::Web) => "Cari",
            _ => "Buka",
        };
        let mut all = vec![(if x.copies() { "\u{E8C8}" } else { "\u{E8A7}" }, t(main), "Enter", Do::Run)];
        if !x.file.is_empty() {
            all.push(("\u{E838}", t("Buka lokasi berkas"), if cfg!(target_os = "macos") { "\u{2318}Enter" } else { "Ctrl+Enter" }, Do::Reveal));
        }
        if x.app.as_ref().is_some_and(|app| super::free_in_dock(a, app)) {
            all.push(("\u{E90E}", t("Sematkan di Dock"), "", Do::Pin));
        }
        if matches!(x.kind, Kind::File | Kind::Folder) {
            all.push(("\u{E8C8}", t("Salin alamat"), "", Do::CopyPath));
        }
        all
    }

    /// `r` daerah di bawah kolom ketiknya, `k` skala layarnya, dan `focus` tindakan yang dipilih dengan tombol Tab.
    pub fn paint(&self, a: &App, ui: &mut Ui, r: Rect, k: f32, focus: Option<usize>) {
        let list = rect(r.x, r.y + 1.0, r.w - RIGHT - 4.0, r.h - 1.0);
        ui.scroll(list, LIST, |ui, inner| self.list(a, ui, inner, list));
        let side = rect(r.right() - RIGHT, r.y, RIGHT, r.h);
        self.details(a, ui, side, k, focus);
        ui.g.fill(rect(side.x, side.y + 14.0, 1.0, side.h - 28.0), 0.0, ui.th.track);
    }
    fn list(&self, a: &App, ui: &mut Ui, r: Rect, seen: Rect) -> f32 {
        for (n, (y, tall, line)) in self.lines.iter().enumerate() {
            let b = rect(r.x + 12.0, r.y + EDGE + y, r.w - 18.0, *tall);
            if b.bottom() <= seen.y || b.y >= seen.bottom() {
                continue;
            }
            match line {
                Line::Head(kind, hidden) => {
                    ui.text(&name_of(*kind), rect(b.x + 10.0, b.bottom() - 6.0 - 16.6, b.w - 20.0, 16.6), ui.dim(12.5).bold().top());
                    if *hidden > 0 {
                        let (text, style) = (t("Tampilkan lainnya"), ui.dim(12.0));
                        let w = ui.g.snap(ui.g.width(&text, style)) + 16.0;
                        let more = rect(b.right() - w, b.bottom() - 26.0, w, 24.0);
                        let share = ui.press(more, act("lebih", n));
                        ui.text(&text, more, Txt { color: style.color.fade(share), ..style }.center());
                    }
                }
                Line::Best(i) => self.best(a, ui, b, *i),
                Line::Row(i) => self.row(a, ui, b, *i),
            }
        }
        self.wanted() - 24.0 + 2.0 * EDGE
    }
    /// Ikon selebar `side` di `x`, di tengah isi baris yang tepi atasnya `y` dan setinggi `tall`.
    fn icon(a: &App, ui: &Ui, x: &Found, (left, y, tall): (f32, f32, f32), side: f32, share: f32) {
        let g = ui.g;
        let Some(path) = &x.icon else {
            let size = side * 0.78;
            return glyph(ui, x.glyph, left, y + g.snap((tall - g.snap(size)) / 2.0), size, share);
        };
        if let Some(p) = icons::get(&a.link(), NAME, path, if side > 30.0 { large(1.0)[0] } else { 48 }) {
            g.alpha.set(share);
            g.picture(&p, icons::inside(&p, rect(left, y + g.snap((tall - side) / 2.0), side, side)), 0.0);
            g.alpha.set(1.0);
        }
    }
    fn best(&self, a: &App, ui: &mut Ui, b: Rect, i: usize) {
        let x = &self.rows[i];
        let share = ui.row(b, i == self.at, act("pilih", i));
        let (left, wide) = (b.x + 57.0, b.w - 67.0);
        let (title, detail) = (ui.g.snap(15.5 * 1.33), ui.g.snap(12.5 * 1.33));
        let tall = title + 2.0 + detail;
        let y = b.y + ui.g.snap((b.h - tall) / 2.0);
        Results::icon(a, ui, x, (b.x + 10.0, y, tall), 34.0, share);
        ui.text(&x.title, rect(left, y, wide, title), Txt::new(15.5, ui.th.fg.fade(share)).bold().top().own(&x.title));
        ui.text(&x.detail, rect(left, y + title + 2.0, wide, detail), Txt::new(12.5, ui.th.dim.fade(share)).top());
    }
    fn row(&self, a: &App, ui: &mut Ui, b: Rect, i: usize) {
        let x = &self.rows[i];
        let share = ui.row(b, i == self.at, act("pilih", i));
        // Isi barisnya setinggi yang paling tinggi: ikon aslinya, atau tulisannya.
        let line = ui.g.snap(14.0 * 1.33);
        let tall = if x.icon.is_some() { line.max(22.0) } else { line };
        let y = b.y + ui.g.snap((b.h - tall) / 2.0);
        Results::icon(a, ui, x, (b.x + 10.0, y, tall), 22.0, share);
        let mut text = rect(b.x + 43.0, y, b.w - 53.0, tall);
        // Berkas bernama sama dibedakan dari foldernya; halaman dan pengaturan KCG Notch dari keterangannya.
        if matches!(x.kind, Kind::File | Kind::Folder | Kind::Page) {
            let place = if x.kind == Kind::Page { &x.detail } else { last(&x.detail) };
            let style = Txt::new(12.0, ui.th.dim.fade(share));
            let w = ui.g.snap(ui.g.width(place, style)).min(150.0);
            ui.text(place, text.cut_right(w), style);
            text.cut_right(10.0);
        }
        ui.text(&x.title, text, Txt::new(14.0, ui.th.fg.fade(share)).own(&x.title));
    }

    fn details(&self, a: &App, ui: &mut Ui, r: Rect, k: f32, focus: Option<usize>) {
        let Some(x) = self.selected() else { return };
        let (g, area) = (ui.g, rect(r.x + 18.0, r.y + 20.0, r.w - 32.0, r.h - 32.0));
        let mut y = area.y;
        match &x.icon {
            Some(path) => {
                // Yang sudah tampil kecil di daftar dipakai dulu, supaya gambarnya tidak berkedip kosong.
                let (link, [small, large]) = (a.link(), large(k));
                let found = [large, small, 48].into_iter().find_map(|size| icons::get(&link, NAME, path, size));
                if let Some(p) = found {
                    let place = icons::inside(&p, rect(area.cx() - 125.0, y, 250.0, 92.0));
                    g.picture(&g.shrunk(&p, place), place, 0.0);
                }
                y += 92.0;
            }
            None => {
                ui.glyph(x.glyph, rect(area.x, y + 24.0, area.w, 40.0), 40.0, ui.th.fg);
                y += 84.0;
            }
        }
        let large = if x.kind == Kind::Answer && x.title.chars().count() < 18 { 26.0 } else { 16.0 };
        for (text, style, above) in [(x.title.clone(), ui.strong(large).own(&x.title), 12.0), (subtitle(x), ui.dim(12.5), 4.0)] {
            let style = style.center().wrap().top();
            let tall = g.snap(g.rows_tall(&text, style, area.w, style.size * 2.8));
            y += above;
            g.paragraph(&text, rect(area.x, y, area.w, tall), style);
            y += tall;
        }
        y += 14.0;
        for (name, value) in self.facts(x) {
            let line = rect(area.x + 6.0, y + 3.0, area.w - 12.0, g.snap(12.5 * 1.33));
            let w = g.snap(g.width(&name, ui.dim(12.5)));
            ui.text(&name, rect(line.x, line.y, w, line.h), ui.dim(12.5).top());
            let b = rect(line.x + w + 14.0, line.y, line.w - w - 14.0, line.h);
            ui.text(&value, b, ui.plain(12.5).right().top().own(&value));
            if value.chars().count() > 26 {
                ui.tip(b, &value, false);
            }
            y += line.h + 6.0;
        }
        let actions = self.actions(a);
        let mut y = area.bottom() - actions.len() as f32 * ACTION;
        for (i, (icon, label, key, _)) in actions.iter().enumerate() {
            let b = rect(area.x, y, area.w, ACTION);
            let share = ui.row(b, false, act("tindak", i));
            glyph(ui, icon, b.x + 6.0, b.y + 9.0, 14.0, share);
            let w = if key.is_empty() { 0.0 } else { g.snap(g.width(key, ui.dim(12.0))) };
            ui.text(key, rect(b.right() - 8.0 - w, b.y, w + 1.0, b.h), Txt::new(12.0, ui.th.dim.fade(share)));
            ui.text(label, rect(b.x + 36.0, b.y, b.w - 48.0 - w, b.h), Txt::new(13.5, ui.th.fg.fade(share)));
            if focus == Some(i) {
                ring(ui, b);
            }
            y += ACTION;
        }
    }
    fn facts(&self, x: &Found) -> Vec<(String, String)> {
        let mut all = vec![];
        if let Some(app) = &x.app {
            all.push((t("Kategori"), t(kinds::of(&app.name, &app.path).name())));
        }
        if !x.file.is_empty() {
            let folder = Path::new(&x.file).parent().map(|p| p.to_string_lossy().into_owned()).filter(|p| !p.is_empty());
            all.push((t("Lokasi"), folder.unwrap_or_else(|| x.file.clone())));
        }
        // Keterangan berkasnya menyusul di bawahnya, jadi yang sudah terbaca tidak bergeser.
        if let Some(facts) = self.facts.1.filter(|_| x.app.is_none() && self.facts.0 == x.file) {
            all.extend(facts.size.map(|n| (t("Ukuran"), preview::size(n, &region::numbers().point))));
            all.push((t("Diubah"), format!("{}, {}", culture::day_text(facts.changed, "d MMM yyyy"), culture::clock(facts.changed))));
        }
        all
    }
}

fn subtitle(x: &Found) -> String {
    match x.kind {
        Kind::Folder => t("Folder"),
        Kind::File => Path::new(&x.file).extension().map_or_else(|| t("Berkas"), |e| f("Berkas {0}", &[&e.to_string_lossy().to_uppercase()])),
        _ => x.detail.clone(),
    }
}
