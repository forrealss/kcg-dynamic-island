//! Rak berkas dan riwayat salinan. Riwayatnya hanya ada di memori, dan isi rahasia dari pengelola kata sandi tidak dicatat.
use super::Part;
use crate::{
    Act, FieldId, Page, ScrollId,
    app::App,
    clock,
    core::shelf::{self, Clip, History, name_of, preview},
    geom::{Rect, rect},
    gfx::Txt,
    lang::{f, t},
    options::Rows,
    settings::{Settings, ShelfStyle},
    ui::Ui,
    win::{
        apps,
        clip::{self, Copied, Listener},
        drop::{Dragged, Target, drag_out},
        icons, shell,
    },
};
use std::any::Any;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_ESCAPE, VK_V};

const FIND: FieldId = FieldId::Part("rak.cari");
const ADDRESS: FieldId = FieldId::Part("rak.alamat");
/// Cukup untuk dipindai; sisanya lewat pencarian.
const VISIBLE: usize = 40;
/// Papan klip dibaca setelah perubahannya reda.
const SETTLE: f64 = 80.0;
/// Lama tanda "Disalin" tampil.
const SAID: f64 = 1600.0;
const LINE: f32 = 17.3;

struct Written(String, bool);

#[derive(Default)]
pub struct Shelf {
    pub history: History,
    files: shelf::Shelf,
    started: bool,
    listener: Option<Listener>,
    target: Option<Target>,
    read_at: Option<f64>,
    /// Kapan menekan Ctrl+V di aplikasi yang dipakai sebelumnya.
    paste_at: Option<f64>,
    /// Yang baru saja disalin dari HanzDeck, dan sampai kapan tandanya tampil.
    just: Option<(String, f64)>,
    /// Kolom alamat sedang terbuka, dan alamatnya tidak ditemukan.
    adding: bool,
    missing: bool,
}

fn act(what: &'static str, n: i64) -> Act {
    Act::Part("rak", what, n)
}

impl App {
    /// Menyalin teks ke papan klip. Salah bila sedang dipakai aplikasi lain.
    pub fn copy(&mut self, text: &str) -> bool {
        let ok = !cfg!(test) && clip::write_text(self.hwnd(), text);
        let now = self.now();
        if let (true, Some(s)) = (ok, self.part_mut::<Shelf>()) {
            s.just = Some((text.to_owned(), now + SAID));
        }
        self.refresh();
        ok
    }
    /// Menaruh berkas di rak; aslinya tidak disentuh.
    pub fn shelve(&mut self, paths: &[String]) {
        self.with::<Shelf>(|s, a| s.add(a, paths));
    }
}

impl Shelf {
    fn save(&self, a: &mut App) {
        a.store().save("rak.json", &self.files);
        a.refresh();
    }
    fn add(&mut self, a: &mut App, paths: &[String]) {
        if self.files.add(paths) > 0 {
            self.save(a);
        }
    }
    fn take(&mut self, a: &mut App, paths: &[String]) {
        self.add(a, paths);
        self.show_adding(a, false);
    }
    fn show_adding(&mut self, a: &mut App, on: bool) {
        (self.adding, self.missing) = (on, false);
        a.set_field(ADDRESS, "");
        if on {
            a.focus_on(ADDRESS);
        } else if a.focus == Some(ADDRESS) {
            a.blur(true);
        }
    }
    fn was_copied(&mut self, a: &mut App, key: String, now: f64) {
        self.just = Some((key, now + SAID));
        if a.set.clipboard_paste_on_click {
            // Aplikasi yang dipakai sebelumnya harus aktif lagi dulu.
            a.blur(true);
            self.paste_at = Some(now + 120.0);
        }
    }
    fn copy(&mut self, a: &mut App, id: i64, now: f64) {
        let Some(c) = self.history.find(id) else { return };
        let key = c.key().to_owned();
        if cfg!(test) {
            self.was_copied(a, key, now);
        } else if let Some(image) = &c.image {
            let link = a.link();
            clip::write_png(a.hwnd(), image.png.clone(), move |ok| link.send(crate::news::News::Part("rak", Box::new(Written(key, ok)))));
        } else if clip::write_text(a.hwnd(), &c.text) {
            self.was_copied(a, key, now);
        }
    }
    fn listen(&mut self, a: &App) {
        if a.set.clipboard_enabled && self.listener.is_none() && !cfg!(test) {
            self.listener = Listener::new(a.link(), "rak");
        } else if !a.set.clipboard_enabled {
            self.listener = None;
        }
    }

    /// Satu teks atau gambar yang pernah disalin. Klik menyalinnya lagi. `compact` untuk satu baris di Beranda.
    pub fn paint_clip(&self, ui: &mut Ui, c: &Clip, row: Rect, compact: bool) {
        ui.row(row, false, act("salin", c.id));
        let over = ui.over(row);
        let said = self.just.as_ref().is_some_and(|j| j.0 == c.key());
        let mut r = row.inset(10.0, 0.0);
        if !compact && (over || c.pinned) {
            r.w += 6.0;
            let fg = ui.th.fg;
            let mut tool = |ui: &mut Ui, icon: &str, name: &str, what: &'static str| {
                let b = r.cut_right(26.0).center(26.0, 26.0);
                ui.icon_button(b, icon, 11.0, fg, &t(name), act(what, c.id), true);
            };
            if over {
                tool(ui, "\u{E711}", "Hapus dari riwayat", "hapus");
            }
            let (icon, name) = if c.pinned { ("\u{E77A}", "Lepas sematan") } else { ("\u{E718}", "Sematkan") };
            tool(ui, icon, name, "sematkan");
            r.cut_right(6.0);
        }
        if !over || compact || said {
            let (text, style) = if said { (t("Disalin"), Txt::new(12.0, ui.th.accent_text)) } else { (clock::hm(c.at), ui.dim(12.0)) };
            ui.text(&text, r.cut_right(ui.g.width(&text, style) + 1.0), style);
            r.cut_right(10.0);
        }
        if let Some(image) = &c.image {
            let tall: f32 = if compact { 26.0 } else { 40.0 };
            let wide = (tall * image.w as f32 / image.h.max(1) as f32).clamp(tall * 0.6, tall * 1.9);
            let b = r.cut_left(wide);
            ui.g.picture(&image.small, b.center(wide, tall), 6.0);
            r.cut_left(10.0);
            return ui.text(&f("Gambar {0} × {1}", &[&image.w, &image.h]), r, ui.plain(13.0));
        }
        if compact {
            return ui.text(&preview(&c.text), r, ui.plain(13.0));
        }
        ui.g.paragraph(&preview(&c.text), rect(r.x, row.y + 1.0, r.w, row.h - 2.0), ui.plain(13.0));
    }
    /// Tinggi barisnya: satu atau dua baris teks, atau gambarnya.
    fn clip_height(&self, ui: &Ui, c: &Clip, w: f32) -> f32 {
        if c.image.is_some() {
            return 46.0;
        }
        // Lebarnya sama dengan saat tidak ditunjuk, supaya barisnya tidak berubah tinggi di bawah mouse.
        let side = ui.g.width(&clock::hm(c.at), ui.dim(12.0)) + 11.0 + if c.pinned { 26.0 } else { 0.0 };
        let lines = (ui.g.measure(&preview(&c.text), ui.plain(13.0).wrap(), w - 20.0 - side).1 / LINE).round().clamp(1.0, 2.0);
        (lines * LINE + 10.0).max(38.0)
    }

    fn paint_texts(&self, a: &App, ui: &mut Ui, mut r: Rect) {
        let mut top = r.cut_top(39.0);
        top.h = 31.0;
        let clear = top.cut_right(34.0);
        top.cut_right(4.0);
        let fg = ui.th.fg;
        ui.icon_button(clear, "\u{E74D}", 15.0, fg, &t("Kosongkan riwayat teks"), act("kosongkan-teks", 0), self.history.items.iter().any(|c| !c.pinned));
        a.paint_field_sized(ui, top, FIND, &t("Cari teks yang disalin"), 13.0, 13.0);
        let query = a.field(FIND);
        let all = self.history.matching(query);
        if all.is_empty() {
            let text = if !a.set.clipboard_enabled {
                "Riwayat teks dimatikan di Pengaturan."
            } else if !query.is_empty() {
                "Tidak ada teks yang cocok."
            } else {
                "Teks yang Anda salin akan muncul di sini."
            };
            return ui.text(&t(text), r.inset(16.0, 0.0), ui.dim(13.0).wrap().center());
        }
        ui.scroll(r, ScrollId::Part("rak.teks"), |ui, r| {
            let mut y = r.y;
            for c in all.into_iter().take(VISIBLE) {
                let row = rect(r.x, y, r.w - 6.0, self.clip_height(ui, c, r.w - 6.0));
                self.paint_clip(ui, c, row, false);
                y += row.h;
            }
            y - r.y
        });
    }

    fn paint_files(&self, a: &App, ui: &mut Ui, mut r: Rect) {
        let mut top = r.cut_top(39.0);
        top.h = 31.0;
        let (fg, some) = (ui.th.fg, !self.files.paths.is_empty());
        ui.icon_button(top.cut_right(34.0), "\u{E74D}", 15.0, fg, &t("Kosongkan rak. Berkas aslinya tetap ada."), act("kosongkan-rak", 0), some);
        ui.icon_button(top.cut_right(34.0), "\u{E77F}", 15.0, fg, &t("Tambah dari clipboard"), act("tempel", 0), true);
        ui.icon_button(top.cut_right(34.0), "\u{E710}", 15.0, fg, &t("Tambah berkas atau folder"), act("tambah", 0), true);
        top.cut_left(4.0);
        ui.text(&t("Berkas"), top, ui.strong(15.0));
        if self.adding {
            let mut line = r.cut_top(39.0);
            line.h = 31.0;
            ui.icon_button(line.cut_right(34.0), "\u{E8B7}", 15.0, fg, &t("Pilih folder"), act("pilih-folder", 0), true);
            ui.icon_button(line.cut_right(34.0), "\u{E8A5}", 15.0, fg, &t("Pilih berkas"), act("pilih-berkas", 0), true);
            line.cut_right(4.0);
            a.paint_field_sized(ui, line, ADDRESS, &t("Alamat berkas"), 13.0, 13.0);
            if self.missing {
                ui.text(&t("Alamat ini tidak ditemukan."), rect(r.x + 11.0, r.y - 4.0, r.w - 11.0, 17.0), ui.dim(12.0));
                r.cut_top(20.0);
            }
        } else if !some {
            return ui.text(&t("Seret berkas atau folder ke notch untuk menyimpannya di sini."), r.inset(16.0, 0.0), ui.dim(13.0).wrap().center());
        }
        let bento = a.set.shelf_style == ShelfStyle::Bento;
        ui.scroll(r, ScrollId::Part("rak.berkas"), |ui, r| {
            let (w, h) = if bento { (88.0, 100.0) } else { (176.0, 38.0) };
            let columns = ((r.w / w) as usize).max(1);
            for (i, path) in self.files.paths.iter().enumerate() {
                let b = rect(r.x + (i % columns) as f32 * w, r.y + (i / columns) as f32 * h, if bento { 84.0 } else { w.min(r.w) }, if bento { 96.0 } else { h });
                if bento { self.paint_tile(a, ui, i, path, b) } else { self.paint_row(a, ui, i, path, b) }
            }
            self.files.paths.len().div_ceil(columns) as f32 * h
        });
    }
    fn paint_icon(&self, a: &App, ui: &Ui, path: &str, r: Rect, size: u32) {
        if let Some(p) = icons::get(&a.link(), "rak", path, size) {
            ui.g.picture(&p, icons::inside(&p, r), 0.0);
        }
    }
    fn paint_tile(&self, a: &App, ui: &mut Ui, i: usize, path: &str, b: Rect) {
        ui.row(b, false, act("buka", i as i64));
        ui.tip(b, path, false);
        self.paint_icon(a, ui, path, rect(b.cx() - 20.0, b.y + 9.0, 40.0, 40.0), 80);
        // Dua baris rata tengah, dimulai tepat di bawah ikonnya.
        let name = Txt { top: true, ..ui.plain(11.5) }.center();
        ui.g.paragraph(name_of(path), rect(b.x + 4.0, b.y + 55.0, b.w - 8.0, 31.5), name);
        if ui.over(b) {
            let fg = ui.th.fg;
            ui.icon_button(rect(b.x, b.y, 26.0, 26.0), "\u{E890}", 11.0, fg, &t("Lihat"), act("lihat", i as i64), true);
            ui.icon_button(rect(b.right() - 26.0, b.y, 26.0, 26.0), "\u{E711}", 11.0, fg, &t("Lepas dari rak"), act("lepas", i as i64), true);
        }
    }
    fn paint_row(&self, a: &App, ui: &mut Ui, i: usize, path: &str, b: Rect) {
        ui.row(b, false, act("buka", i as i64));
        ui.tip(b, path, false);
        let mut r = b.inset(10.0, 0.0);
        let (remove, look) = (r.cut_right(26.0).center(26.0, 26.0), r.cut_right(26.0).center(26.0, 26.0));
        if ui.over(b) {
            let fg = ui.th.fg;
            ui.icon_button(look, "\u{E890}", 11.0, fg, &t("Lihat"), act("lihat", i as i64), true);
            ui.icon_button(remove, "\u{E711}", 11.0, fg, &t("Lepas dari rak"), act("lepas", i as i64), true);
        }
        self.paint_icon(a, ui, path, r.cut_left(20.0).center(20.0, 20.0), 40);
        r.cut_left(8.0);
        ui.text(name_of(path), r, ui.plain(13.0));
    }
}

impl Part for Shelf {
    fn name(&self) -> &'static str {
        "rak"
    }
    fn copied(&self, _a: &App) -> Option<String> {
        self.history.items.iter().find(|c| c.image.is_none()).map(|c| c.text.clone())
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Shelf)
    }
    fn height(&self, _a: &App) -> f32 {
        320.0
    }
    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        let mut r = rect(r.x + 22.0, r.y + 2.0, r.w - 44.0, r.h - 18.0);
        let share = if a.set.shelf_style == ShelfStyle::Bento { 0.85 } else { 0.6 };
        let files = r.cut_right((r.w - 18.0) * share / (1.0 + share));
        r.cut_right(18.0);
        self.paint_texts(a, ui, r);
        self.paint_files(a, ui, files);
    }

    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let path = self.files.paths.get(n as usize).cloned().unwrap_or_default();
        match what {
            "salin" => self.copy(a, n, now),
            "sematkan" => self.history.toggle_pin(n),
            "hapus" => self.history.remove(n),
            "kosongkan-teks" => self.history.clear(),
            "kosongkan-rak" => {
                self.files.paths.clear();
                self.save(a);
            }
            "tempel" => {
                let all = clip::files(a.hwnd());
                self.add(a, &all);
            }
            "tambah" => self.show_adding(a, !self.adding),
            "pilih-berkas" | "pilih-folder" => {
                let folders = what == "pilih-folder";
                a.hold(true, now);
                let all = shell::pick_many(a.hwnd(), &t(if folders { "Pilih folder untuk rak" } else { "Pilih berkas untuk rak" }), folders);
                let now = a.now();
                a.release(now);
                if !all.is_empty() {
                    self.take(a, &all);
                }
            }
            "buka" if !path.is_empty() => apps::open(&path, ""),
            "lihat" if !path.is_empty() => a.preview(&path),
            "lepas" if !path.is_empty() => {
                self.files.remove(&path);
                self.save(a);
            }
            _ => {}
        }
    }
    fn dragged(&mut self, a: &mut App, what: &str, n: i64, _now: f64) -> bool {
        let Some(path) = self.files.paths.get(n as usize).filter(|p| what == "buka" && std::path::Path::new(p).exists()) else { return false };
        if !cfg!(test) {
            let _ = drag_out(a.hwnd(), path);
        }
        true
    }

    fn closed(&mut self, a: &mut App, _now: f64) {
        self.show_adding(a, false);
    }
    fn edited(&mut self, _a: &mut App, _field: FieldId, _now: f64) {
        self.missing = false;
    }
    fn submit(&mut self, a: &mut App, field: FieldId, _now: f64) {
        let text = a.field(field).trim().to_owned();
        if field != ADDRESS || text.is_empty() {
            return;
        }
        match shelf::resolve(&text) {
            Some(path) => self.take(a, &[path]),
            None => self.missing = true,
        }
    }
    fn key(&mut self, a: &mut App, _field: FieldId, key: u16, _now: f64) -> bool {
        let close = key == VK_ESCAPE.0 && self.adding;
        if close {
            self.show_adding(a, false);
        }
        close
    }

    fn step(&mut self, a: &mut App, now: f64) {
        if self.read_at.is_some_and(|t| now >= t) {
            self.read_at = None;
            clip::read(a.link(), "rak", a.set.clipboard_images);
        }
        if self.paste_at.is_some_and(|t| now >= t) {
            self.paste_at = None;
            if !cfg!(test) {
                clip::press(&[VK_CONTROL, VK_V]);
            }
        }
        if self.just.as_ref().is_some_and(|j| now >= j.1) {
            self.just = None;
            a.refresh();
        }
    }
    fn wake(&self, _a: &App, _now: f64) -> Option<f64> {
        [self.read_at, self.paste_at, self.just.as_ref().map(|j| j.1)].into_iter().flatten().reduce(f64::min)
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let (limit, at) = (a.set.clipboard_limit as usize, clock::local());
        let news = match news.downcast::<Dragged>() {
            Ok(d) => {
                match *d {
                    Dragged::Over => {
                        a.peek_page(Page::Shelf, 20_000.0, now);
                        if a.notch_open() {
                            a.hover(true, now);
                        }
                    }
                    Dragged::Left => a.hover(false, now),
                    Dragged::Dropped(all) => {
                        self.add(a, &all);
                        a.hover_ended(now);
                    }
                }
                return;
            }
            Err(news) => news,
        };
        if news.is::<clip::Changed>() {
            self.read_at = Some(now + SETTLE);
        } else if let Some(Written(key, true)) = news.downcast_ref() {
            self.was_copied(a, key.clone(), now);
        } else if let Ok(copied) = news.downcast::<Copied>()
            && a.set.clipboard_enabled
        {
            match *copied {
                Copied::Text(text) => drop(self.history.add(text, at, limit)),
                Copied::Image(image) => self.history.add_image(image, at, limit),
            }
        }
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, _now: f64) {
        // Panggilan pertama datang setelah semuanya siap.
        if !std::mem::replace(&mut self.started, true) {
            if !a.set.shelf_start_empty {
                self.files = a.store().load("rak.json");
            }
            if !cfg!(test) {
                self.target = Target::new(a.hwnd(), a.link(), "rak");
            }
        }
        self.listen(a);
        if before.clipboard_limit != a.set.clipboard_limit {
            self.history.trim(a.set.clipboard_limit as usize);
        }
    }
    fn quit(&mut self, _a: &mut App) {
        (self.listener, self.target) = (None, None);
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Rak dan clipboard"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Rak dan clipboard");
        r.choice("Tampilan", &[("Bento", ShelfStyle::Bento), ("Klasik", ShelfStyle::Classic)], s.shelf_style, |s, v| s.shelf_style = v);
        r.toggle("Mulai dengan rak kosong", s.shelf_start_empty, |s, v| s.shelf_start_empty = v);
        r.head("Riwayat salinan");
        r.toggle("Catat teks yang disalin", s.clipboard_enabled, |s, v| s.clipboard_enabled = v);
        r.toggle("Catat juga gambar yang disalin", s.clipboard_images, |s, v| s.clipboard_images = v);
        r.note("Riwayat hanya ada di memori dan hilang saat HanzDeck ditutup. Isi yang ditandai rahasia oleh pengelola kata sandi tidak dicatat.");
        r.range("Jumlah yang diingat", (5, 200, 5), s.clipboard_limit, |v| v.to_string(), |s, v| s.clipboard_limit = v);
        r.toggle("Klik langsung menempel", s.clipboard_paste_on_click, |s, v| s.clipboard_paste_on_click = v);
    }
}

#[cfg(test)]
impl Shelf {
    /// Salinan dan berkas karangan.
    pub fn sample(&mut self) {
        let now = clock::local();
        self.history = History::default();
        self.history.add("https://contoh.id/dokumen/rencana-proyek".into(), now - 42 * 60, 30);
        self.history.add("Halo tim, rapat besok dipindah ke pukul 10.00 di ruang Melati. Tolong bawa catatan minggu lalu ya, dan kabari bila ada yang berhalangan hadir.".into(), now - 9 * 60, 30);
        self.history.add("SELECT nama, total FROM pesanan WHERE status = 'lunas'".into(), now - 120, 30);
        self.history.toggle_pin(1);
        let px = (0..640 * 360).flat_map(|i| [(i % 640 / 3) as u8, (i / 640 / 2) as u8 + 60, 190, 0]).collect();
        if let Some(image) = clip::pack((640, 360), px) {
            self.history.add_image(image, now - 60, 30);
        }
        self.files.paths = [r"D:\Kerja\Laporan akhir tahun yang panjang.docx", r"D:\Kerja\Anggaran 2027.xlsx", r"D:\Foto\Liburan", r"D:\Musik\Lagu contoh.mp3", r"D:\Kerja\Logo.png"].map(String::from).into();
        for p in &self.files.paths {
            icons::sample(p, 80);
            icons::sample(p, 40);
        }
    }
    pub fn sample_adding(&mut self, missing: bool) {
        (self.adding, self.missing) = (true, missing);
    }
}

#[cfg(test)]
mod tests {
    use super::{super::trial, *};

    fn hear(a: &mut App, news: impl Any + Send, now: f64) {
        a.with::<Shelf>(|s, a| s.heard(a, Box::new(news), now));
    }
    #[test]
    fn salinan_terakhir_untuk_tanya_ai() {
        trial("salinan-terakhir", |a| {
            assert_eq!(crate::parts::chat::page::last_copied(a), None);
            a.part_mut::<Shelf>().unwrap().history.add("satu".into(), 1, 10);
            a.part_mut::<Shelf>().unwrap().history.add("dua".into(), 2, 10);
            assert_eq!(crate::parts::chat::page::last_copied(a).as_deref(), Some("dua"));
            a.set.clipboard_enabled = false;
            assert_eq!(crate::parts::chat::page::last_copied(a), None, "riwayatnya dimatikan");
        });
    }

    fn texts(a: &App) -> Vec<String> {
        a.part::<Shelf>().unwrap().history.items.iter().map(|c| c.text.clone()).collect()
    }

    #[test]
    fn salinan_dicatat_dan_ditempel() {
        trial("salinan", |a| {
            hear(a, clip::Changed, 10.0);
            assert_eq!(a.part::<Shelf>().unwrap().read_at, Some(10.0 + SETTLE));
            for text in ["satu", "dua", "satu"] {
                hear(a, Copied::Text(text.into()), 0.0);
            }
            assert_eq!(texts(a), ["satu", "dua"], "yang disalin lagi naik ke atas");
            a.set.clipboard_enabled = false;
            hear(a, Copied::Text("tiga".into()), 0.0);
            assert_eq!(texts(a).len(), 2);
            a.set.clipboard_paste_on_click = true;
            a.with::<Shelf>(|s, a| {
                let id = s.history.items[1].id;
                s.act(a, "salin", id, 1000.0);
                assert_eq!((s.just.clone(), s.paste_at), (Some(("dua".into(), 1000.0 + SAID)), Some(1120.0)));
                s.step(a, 1120.0);
                s.step(a, 1000.0 + SAID);
                assert!(s.paste_at.is_none() && s.just.is_none() && s.wake(a, 0.0).is_none());
                s.act(a, "sematkan", id, 0.0);
                s.act(a, "kosongkan-teks", 0, 0.0);
                assert_eq!(s.history.items.len(), 1, "yang disematkan tidak ikut dikosongkan");
            });
            a.change(|s| s.clipboard_limit = 5);
            a.set.clipboard_enabled = true;
            (0..20).for_each(|i| hear(a, Copied::Text(format!("teks {i}")), 0.0));
            assert_eq!(texts(a).len(), 5);
        });
    }

    #[test]
    fn berkas_diseret_ke_notch() {
        trial("berkas", |a| {
            let file = |name: &str| {
                let path = std::path::Path::new(&a.folder()).join(name).display().to_string();
                std::fs::write(&path, "isi").unwrap();
                path
            };
            let (one, two) = (file("satu.txt"), file("dua.txt"));
            a.set.pages.retain(|p| *p != Page::Shelf);
            hear(a, Dragged::Over, 0.0);
            assert!(!a.notch_open(), "halaman yang disembunyikan tidak dimunculkan");
            a.set.pages.push(Page::Shelf);
            hear(a, Dragged::Over, 0.0);
            assert!(a.is_open(Page::Shelf), "notch yang tertutup membuka halaman Rak");
            hear(a, Dragged::Dropped(vec![one.clone(), one.clone(), r"C:\tidak\ada.txt".into()]), 0.0);
            assert_eq!(a.part::<Shelf>().unwrap().files.paths, [one.clone()]);
            let submit = |a: &mut App, text: &str| {
                a.set_field(ADDRESS, text);
                a.with::<Shelf>(|s, a| {
                    s.adding = true;
                    s.edited(a, ADDRESS, 0.0);
                    s.submit(a, ADDRESS, 0.0);
                });
            };
            submit(a, r"C:\tidak\ada.txt");
            assert!(a.part::<Shelf>().unwrap().missing);
            submit(a, &format!("\"{two}\""));
            assert!(a.part::<Shelf>().is_some_and(|s| !s.missing && !s.adding && s.files.paths.len() == 2));
            a.with::<Shelf>(|s, a| s.act(a, "lepas", 0, 0.0));
            assert!(std::path::Path::new(&one).exists() && std::path::Path::new(&two).exists(), "berkas aslinya tidak disentuh");

            // Dibuka lagi: raknya sama, kecuali diminta mulai kosong.
            for (empty, left) in [(false, 1), (true, 0)] {
                a.set.shelf_start_empty = empty;
                a.with::<Shelf>(|s, a| {
                    *s = Shelf::default();
                    s.settings_changed(a, &Settings::default(), 0.0);
                    assert_eq!(s.files.paths.len(), left);
                });
            }
        });
    }
}
