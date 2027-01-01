//! Naskah berjalan tepat di bawah kamera. Naskahnya disimpan sebagai teks biasa, jadi bisa disunting dengan editor apa pun.
use super::Part;
use crate::{
    Act, Page,
    app::App,
    core::script::{self, Problem},
    geom::{Rect, rect},
    gfx::{Gfx, Txt},
    lang::{f, t},
    options::{Rows, least},
    settings::Settings,
    ui::Ui,
    win::shell,
};
use std::{
    cell::{Ref, RefCell},
    path::PathBuf,
    time::SystemTime,
};
use windows::Win32::Graphics::DirectWrite::{DWRITE_LINE_SPACING_METHOD_UNIFORM, IDWriteTextLayout};

/// Bagian tinggi layar tempat baris yang dibaca berada. Bagian atas paling dekat dengan kamera.
const READING: f32 = 0.16;
const STAGE: Rect = rect(32.0, 52.0, 636.0, 220.7);

/// Naskah yang sudah ditata, per paragraf, supaya yang digambar hanya yang terlihat.
struct Laid {
    font: i32,
    speed: i32,
    parts: Vec<(f32, f32, IDWriteTextLayout)>,
    end: f32,
    per_second: f32,
}

#[derive(Default)]
pub struct Prompter {
    text: String,
    problem: String,
    /// Geseran naskah saat berhenti, atau saat mulai berjalan.
    at: f32,
    /// Waktu mulai berjalan; None berarti berhenti.
    since: Option<f64>,
    /// Hitung mundur berakhir pada waktu ini.
    until: Option<f64>,
    laid: RefCell<Option<Laid>>,
    removed: String,
    /// Berkasnya sedang dibuka di editor, jadi perubahannya dipantau.
    watched: Option<Option<SystemTime>>,
    file: PathBuf,
}

fn act(what: &'static str) -> Act {
    Act::Part("prompter", what, 0)
}

impl Prompter {
    pub fn new(folder: PathBuf) -> Prompter {
        let file = folder.join("naskah.txt");
        let text = std::fs::read(&file).map(|b| script::clean(&script::decode(&b))).unwrap_or_default();
        Prompter { text, file, ..Default::default() }
    }
    /// Naskahnya sedang berjalan atau menghitung mundur, jadi peringatan hanya dicatat.
    pub fn running(&self) -> bool {
        self.since.is_some()
    }
    fn lay(&self, g: &Gfx, s: &Settings) -> Ref<'_, Option<Laid>> {
        let (font, speed) = (s.prompter_font, s.prompter_speed);
        if self.laid.borrow().as_ref().is_none_or(|l| l.font != font || l.speed != speed) {
            let line = (font as f32 * 1.4).round();
            let (mut y, mut parts) = (0.0, vec![]);
            for p in self.text.split('\n') {
                let style = Txt { weight: 600, ..Txt::new(font as f32, crate::theme::WHITE) }.wrap().top();
                let mut tall = line;
                if !p.is_empty()
                    && let Ok(l) = g.layout(p, &style, STAGE.w, 1e6)
                {
                    let mut lines = 1;
                    unsafe {
                        let _ = l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, font as f32 * 1.079);
                        let mut m = Default::default();
                        if l.GetMetrics(&mut m).is_ok() {
                            lines = m.lineCount.max(1);
                        }
                    }
                    tall = line * lines as f32;
                    parts.push((y, tall, l));
                }
                y += tall;
            }
            let end = (y - line).max(1.0);
            *self.laid.borrow_mut() = Some(Laid { font, speed, parts, end, per_second: end / script::seconds(&self.text, speed).max(1.0) as f32 });
        }
        self.laid.borrow()
    }
    fn end(&self, a: &App) -> (f32, f32) {
        self.lay(a.gfx(), &a.set).as_ref().map_or((1.0, 1.0), |l| (l.end, l.per_second))
    }
    fn offset(&self, a: &App, now: f64) -> f32 {
        let (end, speed) = self.end(a);
        (self.at + self.since.map_or(0.0, |s| (now - s) as f32 / 1000.0 * speed)).clamp(0.0, end)
    }
    /// Membekukan gerakan di tempatnya sekarang.
    fn stop(&mut self, a: &mut App, now: f64) {
        self.at = self.offset(a, now);
        if self.since.take().is_some() | self.until.take().is_some() {
            a.release(now);
        }
    }
    fn run(&mut self, a: &mut App, now: f64) {
        self.until = None;
        if self.at >= self.end(a).0 {
            return self.stop(a, now);
        }
        self.since = Some(now);
        a.hold(true, now);
    }
    fn toggle(&mut self, a: &mut App, now: f64) {
        if self.text.is_empty() {
            return;
        }
        if self.since.is_some() || self.until.is_some() {
            return self.stop(a, now);
        }
        if self.at >= self.end(a).0 - 1.0 {
            self.at = 0.0;
        }
        if a.set.prompter_countdown && self.at < 1.0 {
            self.until = Some(now + 3000.0);
            a.hold(true, now);
        } else {
            self.run(a, now);
        }
    }
    fn save(&mut self, a: &mut App, text: String, now: f64) {
        self.stop(a, now);
        if std::fs::write(&self.file, text.replace('\n', "\r\n")).is_err() {
            self.problem = t("Naskahnya tidak bisa disimpan.");
            return;
        }
        self.put(text);
    }
    fn put(&mut self, text: String) {
        (self.text, self.at, self.problem) = (text, 0.0, String::new());
        *self.laid.borrow_mut() = None;
    }
    fn load(&mut self, a: &mut App, path: &str, now: f64) {
        self.problem = match std::fs::read(path).map(|b| script::read(path, &b)) {
            Ok(Ok(text)) => return self.save(a, text, now),
            Ok(Err(Problem::OldWord)) => t("Format .doc lama belum didukung. Simpan dulu sebagai .docx atau .txt."),
            Ok(Err(Problem::Broken)) => t("Dokumennya rusak atau dikunci kata sandi."),
            Ok(Err(Problem::Empty)) => t("Tidak ada teks di berkas ini."),
            Ok(Err(Problem::Unknown)) => t("Jenis berkas ini belum didukung. Pakai .txt, .md, atau .docx."),
            Err(_) => t("Berkasnya tidak bisa dibaca. Mungkin sedang dibuka aplikasi lain."),
        };
    }
    fn stamp(&self) -> Option<SystemTime> {
        std::fs::metadata(&self.file).and_then(|m| m.modified()).ok()
    }

    fn paint_empty(&self, a: &App, ui: &mut Ui, r: Rect) {
        let s = &a.set;
        let title = if s.prompter_title.is_empty() { t("Prompter") } else { s.prompter_title.clone() };
        let hint = if s.prompter_hint.is_empty() { t("Naskah berjalan tepat di bawah kamera, jadi mata tetap menatap lawan bicara.") } else { s.prompter_hint.clone() };
        let style = ui.dim(13.0).wrap().top().center();
        let (head, tall, more) = (ui.g.snap(22.6), ui.g.snap(ui.g.measure(&hint, style, 560.0).1), if self.problem.is_empty() { 29.3 } else { ui.g.measure(&self.problem, style, 560.0).1 + 12.0 });
        // Tempat untuk kabar bermasalah selalu disediakan, jadi isinya tidak bergeser saat kabarnya muncul.
        let mut y = r.cy() - 5.0 - (head + 4.0 + tall + 16.0 + 31.3 + more) / 2.0;
        ui.text(&title, rect(r.x, y, r.w, head), ui.strong(17.0).center());
        ui.text(&hint, rect(r.cx() - 280.0, y + head + 4.0, 560.0, tall), style);
        y += head + 4.0 + tall + 16.0;
        let labels = [t("Buka naskah"), t("Tempel dari clipboard"), t("Tulis di editor teks")];
        let wide = [ui.g.width(&labels[0], ui.strong(13.0)) + 32.0, ui.g.width(&labels[1], ui.plain(13.0)) + 28.0, ui.g.width(&labels[2], ui.plain(13.0)) + 28.0];
        let mut x = r.cx() - (wide.iter().sum::<f32>() + 16.0) / 2.0;
        for (i, what) in ["buka", "tempel", "sunting"].into_iter().enumerate() {
            let b = rect(x, y, wide[i], 31.3);
            if i == 0 { ui.primary_button(b, &labels[i], act(what)) } else { ui.soft_button(b, &labels[i], act(what), true) }
            x = b.right() + 8.0;
        }
        if !self.problem.is_empty() {
            ui.text(&self.problem, rect(r.cx() - 280.0, y + 43.3, 560.0, more - 12.0), style);
        }
    }
}

impl Part for Prompter {
    fn name(&self) -> &'static str {
        "prompter"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Prompter)
    }
    fn height(&self, _a: &App) -> f32 {
        if self.text.is_empty() { 236.0 } else { 322.0 }
    }
    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        if self.text.is_empty() {
            return self.paint_empty(a, ui, r);
        }
        let now = a.now();
        let (g, shift) = (ui.g, self.offset(a, now));
        let (end, speed) = self.end(a);
        let counting = self.until.map(|u| ((u - now) / 1000.0).ceil().clamp(1.0, 3.0));
        g.mask(STAGE, &[(0.0, 0.0), (0.09, 1.0), (0.6, 1.0), (1.0, 0.08)], |g| {
            let top = STAGE.y + (STAGE.h * READING).round() - shift;
            if let Some(l) = self.lay(g, &a.set).as_ref() {
                for (y, tall, text) in &l.parts {
                    if top + y + tall > STAGE.y && top + y < STAGE.bottom() {
                        g.draw(text, STAGE.x, top + y, if counting.is_some() { ui.th.fg.fade(0.25) } else { ui.th.fg });
                    }
                }
            }
        });
        ui.hit(STAGE, act("mulai"));
        if let Some(n) = counting {
            ui.text(&n.to_string(), rect(0.0, STAGE.y, 700.0, STAGE.h), ui.strong(96.0).center());
        }
        // Saat dibaca, tombolnya meredup supaya tidak mengalihkan mata.
        let row = rect(24.0, STAGE.bottom() + 6.0, 652.0, 31.3);
        let calm = self.since.is_some() && !ui.over(row);
        let wholly = ui.th;
        if calm {
            for c in [&mut ui.th.fg, &mut ui.th.dim, &mut ui.th.accent, &mut ui.th.on_accent, &mut ui.th.soft] {
                *c = c.fade(0.45);
            }
        }
        let play = if self.since.is_some() || self.until.is_some() { t("Jeda") } else if shift > 1.0 && shift < end - 1.0 { t("Lanjutkan") } else { t("Mulai") };
        let mut b = rect(row.x, row.y, (ui.g.width(&play, ui.strong(13.0)) + 32.0).max(86.0), row.h);
        ui.primary_button(b, &play, act("mulai"));
        let fg = ui.th.fg;
        let mut icon = |ui: &mut Ui, x: f32, icon: &str, what: &'static str| {
            b = rect(x, row.y, 34.0, row.h).center(34.0, 30.0);
            let name = match what {
                "ulang" => "Ulang dari awal",
                "pelan" => "Lebih pelan",
                "cepat" => "Lebih cepat",
                "kecil" => "Perkecil huruf",
                "besar" => "Perbesar huruf",
                "sunting" => "Sunting di editor teks",
                _ => "Lepas naskah",
            };
            ui.icon_button(b, icon, 15.0, fg, &t(name), act(what), true);
            b.right()
        };
        let x = icon(ui, row.x + (ui.g.width(&play, ui.strong(13.0)) + 32.0).max(86.0) + 6.0, "\u{E72C}", "ulang");
        let x = icon(ui, x + 14.0, "\u{E738}", "pelan");
        let label = f("{0} kata/mnt", &[&a.set.prompter_speed]);
        let wide = ui.g.width(&label, ui.dim(13.0)).max(84.0);
        ui.text(&label, rect(x, row.y, wide, row.h), ui.dim(13.0).center());
        let x = icon(ui, x + wide, "\u{E710}", "cepat");
        let x = icon(ui, x + 14.0, "\u{E8E7}", "kecil");
        icon(ui, x, "\u{E8E8}", "besar");
        icon(ui, row.right() - 34.0, "\u{E74D}", "lepas");
        icon(ui, row.right() - 68.0, "\u{E70F}", "sunting");
        let left = f("sisa {0}", &[&crate::core::timers::clock(((end - shift).max(0.0) / speed * 1000.0) as i64)]);
        ui.text(&left, rect(row.right() - 228.0, row.y, 150.0, row.h), ui.dim(13.0).right());
        ui.th = wholly;
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        match what {
            "mulai" => self.toggle(a, now),
            // Dari pintasan keyboard: hanya selama halamannya terbuka.
            "pintasan" => {
                if !a.is_open(Page::Prompter) {
                    a.open_page(Page::Prompter, now);
                }
                self.toggle(a, now);
            }
            "ulang" => {
                self.stop(a, now);
                self.at = 0.0;
            }
            "pelan" => a.change(|s| s.prompter_speed -= 10),
            "cepat" => a.change(|s| s.prompter_speed += 10),
            "kecil" => a.change(|s| s.prompter_font -= 2),
            "besar" => a.change(|s| s.prompter_font += 2),
            "buka" => {
                a.hold(true, now);
                let path = shell::pick_kinds(a.hwnd(), &t("Pilih naskah"), &[(&t("Naskah"), "*.txt;*.md;*.docx"), (&t("Semua berkas"), "*.*")]);
                let now = a.now();
                a.release(now);
                if let Some(p) = path {
                    self.load(a, &p, now);
                }
            }
            "tempel" => {
                let text = script::clean(&shell::paste(a.hwnd()));
                if text.is_empty() {
                    self.problem = t("Tidak ada teks di clipboard.");
                } else {
                    self.save(a, text, now);
                }
            }
            "sunting" => {
                self.stop(a, now);
                if self.file.exists() || std::fs::write(&self.file, "").is_ok() {
                    self.watched = Some(self.stamp());
                    shell::open(&self.file.to_string_lossy());
                }
            }
            "lepas" => {
                let text = self.text.clone();
                self.save(a, String::new(), now);
                self.removed = text;
                a.offer_undo(t("Naskah dilepas"), ("prompter", "urungkan", 0), now);
            }
            "urungkan" => {
                let text = std::mem::take(&mut self.removed);
                self.save(a, text, now);
            }
            "gulir" => {
                let again = self.since.is_some();
                self.stop(a, now);
                self.at = (self.at - n as f32).clamp(0.0, self.end(a).0);
                if again {
                    self.run(a, now);
                }
            }
            _ => {}
        }
    }
    fn wheel(&mut self, a: &mut App, at: (f32, f32), by: f32, now: f64) -> bool {
        let here = !self.text.is_empty() && STAGE.has(at);
        if here {
            self.act(a, "gulir", (by * 72.0) as i64, now);
        }
        here
    }
    fn closed(&mut self, a: &mut App, now: f64) {
        self.stop(a, now);
        *self.laid.borrow_mut() = None;
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.until.is_some_and(|u| now >= u) {
            self.run(a, now);
        }
        if self.since.is_some() || self.until.is_some() {
            if self.since.is_some() && self.offset(a, now) >= self.end(a).0 {
                self.stop(a, now);
            }
            a.refresh();
        }
    }
    fn moving(&self, _now: f64) -> bool {
        self.since.is_some()
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        self.until.map(|u| now + ((u - now) % 1000.0).max(1.0))
    }
    /// Perubahan dari editor teks langsung terbaca setelah disimpan.
    fn second(&mut self, a: &mut App, now: f64) {
        let Some(before) = self.watched else { return };
        let stamp = self.stamp();
        if stamp != before
            && let Ok(bytes) = std::fs::read(&self.file)
        {
            self.watched = Some(stamp);
            let text = script::clean(&script::decode(&bytes));
            if text != self.text {
                self.stop(a, now);
                self.put(text);
                a.refresh();
            }
        }
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, now: f64) {
        // Tetap di kalimat yang sama setelah huruf atau kecepatannya diubah.
        if (before.prompter_font, before.prompter_speed) != (a.set.prompter_font, a.set.prompter_speed) && !self.text.is_empty() {
            let (at, end) = {
                let old = self.lay(a.gfx(), before);
                let (end, speed) = old.as_ref().map_or((1.0, 1.0), |l| (l.end, l.per_second));
                ((self.at + self.since.map_or(0.0, |s| (now - s) as f32 / 1000.0 * speed)).clamp(0.0, end), end)
            };
            self.at = at / end * self.end(a).0;
            if self.since.is_some() {
                self.since = Some(now);
            }
        }
    }
    fn sections(&self) -> &'static [&'static str] {
        &["Alat"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Prompter");
        r.call("Pilih naskah dan mulai di halaman Prompter", "Buka prompter", ("app", "halaman", Page::Prompter as i64));
        least(r.range("Kecepatan", (40, 300, 10), s.prompter_speed, |v| f("{0} kata/mnt", &[&v]), |s, v| s.prompter_speed = v), 96.0);
        r.range("Ukuran huruf", (18, 48, 2), s.prompter_font, |v| format!("{v} px"), |s, v| s.prompter_font = v);
        r.toggle("Hitung mundur 3 detik sebelum mulai", s.prompter_countdown, |s, on| s.prompter_countdown = on);
        r.entry("Judul saat naskah kosong", &s.prompter_title, "Prompter", |s, v| s.prompter_title = v, |_| true);
        r.entry("Petunjuk saat naskah kosong", &s.prompter_hint, "Kosongkan untuk memakai bawaan", |s, v| s.prompter_hint = v, |_| true);
        r.note("Selama naskah berjalan, peringatan hanya dicatat dan tidak dimunculkan. Mulai dan jeda bisa diberi pintasan di bagian Pintasan keyboard.");
    }
}

#[cfg(test)]
impl Prompter {
    pub fn sample(&mut self) {
        self.put("Selamat pagi semuanya. Terima kasih sudah bergabung.\n\nHari ini saya akan menunjukkan tiga hal: apa yang sudah selesai pekan ini, apa yang masih kami kerjakan, dan bantuan apa yang kami butuhkan dari tim lain.\n\nKita mulai dari yang sudah selesai. Halaman pembayaran yang baru sudah dipakai semua pelanggan sejak hari Senin, dan waktu tunggunya turun dari empat detik menjadi satu detik.".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::color::ColorCamera;

    fn app(name: &str) -> App {
        let folder = std::env::temp_dir().join(format!("hanzdeck-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        App::quiet(folder).unwrap()
    }
    fn on<T>(a: &mut App, f: impl FnOnce(&mut Prompter, &mut App) -> T) -> T {
        let mut out = None;
        a.with_part("prompter", |p, a| out = (p as &mut dyn std::any::Any).downcast_mut::<Prompter>().map(|p| f(p, a)));
        out.unwrap()
    }

    #[test]
    fn berjalan_jeda_dan_tetap_di_tempat() {
        let mut a = app("prompter");
        on(&mut a, |p, a| {
            p.save(a, "satu dua tiga empat lima\n".repeat(60).trim().into(), 0.0);
            assert!(std::fs::read_to_string(&p.file).unwrap().contains("lima\r\nsatu"));
            p.act(a, "mulai", 0, 1000.0);
            assert!(p.until == Some(4000.0) && !p.running(), "menghitung mundur dulu");
            p.step(a, 3999.0);
            assert!(!p.running());
            p.step(a, 4000.0);
            assert!(p.running());
            let (end, speed) = p.end(a);
            // 300 kata pada 130 kata per menit.
            assert!((end / speed - 300.0 * 60.0 / 130.0).abs() < 0.01);
            assert!((p.offset(a, 14_000.0) - speed * 10.0).abs() < 0.5);
            p.act(a, "mulai", 0, 14_000.0);
            let at = p.at;
            assert!(!p.running() && (p.offset(a, 99_000.0) - at).abs() < 0.001, "berhenti di tempatnya");
            assert!(p.wheel(a, (300.0, 100.0), -1.0, 99_000.0) && (p.at - at - 72.0).abs() < 0.001);
            assert!(!p.wheel(a, (300.0, 300.0), -1.0, 99_000.0), "di luar naskah");
        });
        let share = on(&mut a, |p, a| p.at / p.end(a).0);
        a.order(("prompter", "besar", 0));
        assert_eq!(a.set.prompter_font, 30);
        assert!((on(&mut a, |p, a| p.at / p.end(a).0) - share).abs() < 0.001, "tetap di kalimat yang sama");
        on(&mut a, |p, a| {
            p.act(a, "mulai", 0, 100_000.0);
            p.step(a, 9e6);
            assert!(!p.running() && p.at == p.end(a).0, "berhenti di akhir naskah");
        });
        a.order(("prompter", "lepas", 0));
        assert!(on(&mut a, |p, _| p.text.is_empty()) && a.undo.is_some());
        a.order(("prompter", "urungkan", 0));
        assert!(on(&mut a, |p, _| p.text.starts_with("satu dua")));
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn peringatan_ditahan_selama_naskah_berjalan() {
        let mut a = app("prompter-tahan");
        a.change(|s| s.prompter_countdown = false);
        on(&mut a, |p, a| {
            p.save(a, "satu dua tiga".into(), 0.0);
            p.act(a, "mulai", 0, 10.0);
        });
        assert!(a.hushed());
        on(&mut a, |p, a| p.closed(a, 20.0));
        assert!(!a.hushed());
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn kamera_membaca_warna_tengah() {
        let mut a = app("kamera");
        a.with_part("warna", |p, a| {
            let c = (p as &mut dyn std::any::Any).downcast_mut::<ColorCamera>().unwrap();
            c.sample(a);
            assert_eq!(c.name_now(), "Jingga");
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
