//! Membaca warna benda lewat kamera. Kamera hanya menyala setelah diminta, dan mati begitu halamannya ditinggalkan.
use super::{Part, kit};
use crate::{
    Act, Page,
    app::App,
    core::colors,
    geom::{Rect, rect},
    gfx::Picture,
    lang::t,
    options::Rows,
    theme::{BLACK, WHITE, rgb},
    ui::Ui,
    win::{
        camera::{Camera, Seen, State},
        shell,
    },
};
use std::{any::Any, sync::atomic::Ordering};

pub struct ColorCamera {
    camera: Option<Camera>,
    state: State,
    picture: Option<Picture>,
    smooth: Option<[f64; 3]>,
    kept: bool,
    spoken: &'static str,
    candidate: &'static str,
    since: f64,
    copied: f64,
}

impl Default for ColorCamera {
    fn default() -> Self {
        ColorCamera { camera: None, state: State::Off, picture: None, smooth: None, kept: false, spoken: "", candidate: "", since: 0.0, copied: f64::MIN }
    }
}

fn act(what: &'static str) -> Act {
    Act::Part("warna", what, 0)
}

impl ColorCamera {
    fn color(&self) -> [u8; 3] {
        self.smooth.unwrap_or_default().map(|v| v.round() as u8)
    }
    pub fn name_now(&self) -> &'static str {
        let [r, g, b] = self.color();
        colors::name(r, g, b)
    }
    fn hex(&self) -> String {
        let [r, g, b] = self.color();
        format!("#{r:02X}{g:02X}{b:02X}")
    }
    fn stop(&mut self, a: &mut App, now: f64) {
        if self.state != State::Off {
            (self.camera, self.picture, self.state) = (None, None, State::Off);
            a.release(now);
        }
    }
    fn say(&mut self, name: &'static str) {
        self.spoken = name;
        crate::win::speech::say(&t(name), crate::lang::code());
    }
    fn seen(&mut self, a: &App, picture: Picture, average: [f64; 3], now: f64) {
        self.picture = Some(picture);
        // Diratakan antar gambar supaya nama dan kodenya tidak berkedip.
        let s = self.smooth.unwrap_or(average);
        self.smooth = Some([0, 1, 2].map(|i| s[i] + (average[i] - s[i]) * 0.25));
        let name = self.name_now();
        if name != self.candidate {
            (self.candidate, self.since) = (name, now);
        }
        if a.set.color_voice && name != self.spoken && now - self.since > 1200.0 {
            self.say(name);
        }
    }
    fn paint_intro(&self, ui: &mut Ui, r: Rect) {
        let about = t(match self.state {
            State::Starting => "Menyalakan kamera.",
            State::NoCamera => "Tidak ada kamera yang terhubung.",
            State::Denied => "Windows belum mengizinkan aplikasi desktop memakai kamera.",
            State::Busy => "Kameranya sedang dipakai aplikasi lain.",
            _ => "Arahkan benda ke tengah gambar untuk mengetahui nama dan kode warnanya. Gambarnya hanya dibaca di memori, tidak disimpan.",
        });
        let style = ui.dim(13.0).wrap().top().center();
        let tall = ui.g.measure(&about, style, 440.0).1;
        let y = r.cy() - 5.0 - (26.6 + tall + 16.0 + 31.3) / 2.0;
        ui.text(&t("Kamera warna"), rect(r.x, y, r.w, 22.6), ui.strong(17.0).center());
        ui.text(&about, rect(r.cx() - 220.0, y + 26.6, 440.0, tall), style);
        let (start, privacy) = (t("Nyalakan kamera"), t("Buka izin kamera"));
        let wide = [ui.g.width(&start, ui.strong(13.0)) + 32.0, ui.g.width(&privacy, ui.plain(13.0)) + 28.0];
        let denied = self.state == State::Denied;
        let whole = wide[0] + if denied { wide[1] + 8.0 } else { 0.0 };
        let b = rect(r.cx() - whole / 2.0, y + 26.6 + tall + 16.0, wide[0], 31.3);
        if self.state == State::Starting {
            ui.soft_button(b, &start, act("mulai"), false);
        } else {
            ui.primary_button(b, &start, act("mulai"));
        }
        if denied {
            ui.soft_button(rect(b.right() + 8.0, b.y, wide[1], 31.3), &privacy, act("izin"), true);
        }
    }
}

impl Part for ColorCamera {
    fn name(&self) -> &'static str {
        "warna"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Color)
    }
    fn height(&self, _a: &App) -> f32 {
        if self.state == State::Running { 282.0 } else { 238.0 }
    }
    fn spare(&self, _a: &App) -> f32 {
        if self.state == State::Running { 8.0 } else { 0.0 }
    }
    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        if self.state != State::Running {
            return self.paint_intro(ui, r);
        }
        let g = ui.g;
        let whole = rect(24.0, r.y + 6.0, 652.0, r.h - 22.0);
        let p = rect(whole.x, whole.cy() - 96.0, 288.0, 192.0);
        g.fill(p, 14.0, ui.th.soft);
        if let Some(pic) = &self.picture {
            g.picture(pic, p, 14.0);
        }
        g.circle(p.cx(), p.cy(), 16.5, BLACK.fade(0.6), 5.0);
        g.circle(p.cx(), p.cy(), 16.75, WHITE, 2.5);

        let side = rect(p.right() + 22.0, whole.y, whole.right() - p.right() - 22.0, whole.h);
        let [cr, cg, cb] = self.color();
        let swatch = rect(side.x, side.y + (side.h - 37.3 - 117.3) / 2.0, side.w, 54.0);
        g.fill(swatch.inset(1.0, 1.0), 11.5, rgb((cr as u32) << 16 | (cg as u32) << 8 | cb as u32));
        g.frame(swatch.inset(0.5, 0.5), 12.0, ui.th.track, 1.0);
        ui.text(&t(self.name_now()), rect(side.x, swatch.bottom() + 12.0, side.w, 25.3), ui.strong(19.0));
        let codes = format!("{}   RGB {cr}, {cg}, {cb}", self.hex());
        let line = rect(side.x, swatch.bottom() + 37.3, side.w, 26.0);
        ui.text(&codes, line, ui.dim(13.0));
        let done = a.now() - self.copied < 1400.0;
        let fg = ui.th.fg;
        kit::copy(ui, rect(line.x + g.width(&codes, ui.dim(13.0)) + 4.0, line.y, 26.0, 26.0), 11.0, fg, done, act("salin"), true);
        let mut x = side.x;
        for (label, what) in [(t(if self.kept { "Lanjutkan" } else { "Bekukan" }), "bekukan"), (t("Ucapkan"), "ucapkan"), (t("Matikan kamera"), "mati")] {
            let b = rect(x, side.bottom() - 31.3, g.width(&label, ui.plain(13.0)) + 28.0, 31.3);
            ui.soft_button(b, &label, act(what), true);
            x = b.right() + 6.0;
        }
    }
    fn act(&mut self, a: &mut App, what: &str, _n: i64, now: f64) {
        match what {
            "mulai" if matches!(self.state, State::Starting | State::Running) => {}
            "mulai" => {
                self.state = State::Starting;
                self.camera = Some(Camera::start(a.link()));
                a.hold(true, now);
            }
            "izin" => shell::open("ms-settings:privacy-webcam"),
            "bekukan" => self.kept = !self.kept,
            "ucapkan" => self.say(self.name_now()),
            "mati" => self.stop(a, now),
            "salin" => {
                if a.copy(&self.hex()) {
                    self.copied = now;
                }
            }
            _ => {}
        }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let Ok(seen) = news.downcast::<Seen>() else { return };
        match *seen {
            // Halamannya sudah ditinggalkan sebelum kameranya sempat menyala.
            _ if self.camera.is_none() => {}
            Seen::State(s) => {
                self.state = s;
                if s != State::Running {
                    self.camera = None;
                    a.release(now);
                }
                (self.kept, self.smooth, self.spoken) = (false, None, "");
            }
            Seen::Frame(picture, average) => {
                if let Some(c) = &self.camera {
                    c.pending.store(false, Ordering::Relaxed);
                }
                if self.state == State::Running && !self.kept {
                    self.seen(a, picture, average, now);
                }
            }
        }
    }
    fn closed(&mut self, a: &mut App, now: f64) {
        self.stop(a, now);
    }
    fn quit(&mut self, a: &mut App) {
        let now = a.now();
        self.stop(a, now);
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        (now - self.copied < 1400.0).then_some(self.copied + 1400.0)
    }
    fn sections(&self) -> &'static [&'static str] {
        &["Alat"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        r.head("Kamera warna");
        r.toggle("Ucapkan nama warna otomatis", a.set.color_voice, |s, on| s.color_voice = on);
        if !crate::win::speech::has(crate::lang::code()) {
            r.note("Suara untuk bahasa ini belum terpasang di Windows, jadi dipakai suara bahasa lain. Tambahkan di Pengaturan Windows, bagian Ucapan.");
        }
    }
}

#[cfg(test)]
impl ColorCamera {
    /// Gambar buatan: benda jingga di atas meja.
    pub fn sample(&mut self, a: &App) {
        let (w, h) = (480usize, 320usize);
        let bytes: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = ((i % w) as f32 - 240.0, (i / w) as f32 - 160.0);
                let k = 1.0 - ((x * x + y * y).sqrt() / 420.0);
                if x * x + y * y < 8100.0 { [(20.0 * k) as u8, (130.0 * k) as u8, (250.0 * k) as u8, 255] } else { [(150.0 * k) as u8, (160.0 * k) as u8, (170.0 * k) as u8, 255] }
            })
            .collect();
        if let Seen::Frame(p, average) = crate::win::camera::prepare(&bytes, w, h, 77) {
            self.state = State::Running;
            self.seen(a, p, average, 0.0);
        }
    }
}
