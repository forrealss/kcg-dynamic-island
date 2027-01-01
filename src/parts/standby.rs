//! Layar siaga: jam besar, cuaca, waktu ibadah, dan lagu di atas layar hitam, saat komputer lama tidak disentuh.
//! Menutup begitu mouse atau keyboard disentuh lagi.
use super::{Part, marks};
use crate::{
    app::App,
    clock,
    core::{culture, weather::degrees},
    geom::rect,
    gfx::{Gfx, Surface, Txt},
    lang::{f, t},
    options::Rows,
    theme::{BLACK, Color, rgb},
    win::{
        appwindows,
        layer::{Layer, Level},
        senses,
        window::{self, Monitor, Pane},
    },
};

const MINUTES: [i32; 6] = [0, 2, 5, 10, 15, 30];

struct Cover {
    layer: Layer,
    monitor: Monitor,
}

#[derive(Default)]
pub struct Standby {
    covers: Vec<Cover>,
    shown: f64,
    before: isize,
    /// Lama diamnya saat terakhir diperiksa; berkurang berarti disentuh.
    idle: u32,
    watched: f64,
    /// Isi yang terakhir digambar, supaya layarnya hanya dilukis saat ada yang berubah.
    look: String,
}

fn gray(v: u32) -> Color {
    rgb(v << 16 | v << 8 | v)
}
/// Menutup layar: bukan karena belum waktunya, tetapi juga bukan saat ada video, presentasi, atau permainan.
fn due(minutes: i32, idle: u32, fullscreen: bool, in_use: bool, busy: bool) -> bool {
    minutes > 0 && idle as i64 >= minutes as i64 * 60_000 && !fullscreen && !in_use && !busy
}

impl Standby {
    fn show(&mut self, a: &mut App, now: f64) {
        if !self.covers.is_empty() || cfg!(test) {
            return;
        }
        self.before = window::foreground().0 as isize;
        for monitor in window::monitors() {
            if let Ok(layer) = Layer::new(&t("Layar siaga"), Level::Top, true) {
                self.covers.push(Cover { layer, monitor });
            }
        }
        (self.shown, self.idle, self.look) = (now, senses::idle(), String::new());
        a.ensure_weather(false);
        self.paint(a, now);
        for c in &self.covers {
            c.layer.show(true);
        }
        window::show_cursor(false);
    }
    fn hide(&mut self) {
        if self.covers.is_empty() {
            return;
        }
        let front = window::foreground().0 as isize;
        let active = self.covers.iter().any(|c| c.layer.id() == front);
        self.covers.clear();
        window::show_cursor(true);
        if active {
            appwindows::hand_back(self.before);
        }
    }
    fn paint(&mut self, a: &mut App, now: f64) {
        let fade = ((now - self.shown) / 900.0).clamp(0.0, 1.0) as f32;
        let look = format!("{}|{fade}", words(a));
        if look == self.look {
            return;
        }
        let first = self.look.is_empty();
        self.look = look;
        let main = self.covers.iter().position(|c| c.monitor.primary).unwrap_or(0);
        for (i, c) in self.covers.iter_mut().enumerate() {
            if i != main && !first {
                continue;
            }
            let Some(s) = c.layer.take(c.monitor.w, c.monitor.h) else { continue };
            if i == main { draw(a, a.gfx(), &s, fade) } else { blank(a.gfx(), &s) }
            c.layer.present(s, c.monitor.left, c.monitor.top, 1.0);
        }
    }
}

/// Semua teks yang tampil; layarnya dilukis ulang hanya saat ini berubah.
fn words(a: &App) -> String {
    let local = clock::local();
    let weather = a.weather.as_ref().filter(|_| a.set.standby_weather).map(|w| format!("{}{:?}", degrees(w.temp, a.set.fahrenheit), w.sky));
    let prayer = a.worship().filter(|_| a.set.standby_prayer).map(|x| (x.next, clock::left(x.times[x.next].at - clock::unix_ms() / 1000)));
    let song = a.track.as_ref().filter(|s| a.set.standby_music && s.playing).map(|s| s.key());
    format!("{:?}|{}|{weather:?}|{prayer:?}|{song:?}", culture::big_clock(local), local / clock::DAY)
}
fn blank(g: &Gfx, s: &Surface) {
    if g.begin(s).is_ok() {
        g.place(1.0, 0.0, 0.0);
        g.fill(rect(0.0, 0.0, s.w as f32, s.h as f32), 0.0, BLACK);
        let _ = g.end();
    }
}

/// Isinya disusun untuk 1600 × 900, lalu ukurannya mengikuti layar.
fn draw(a: &App, g: &Gfx, s: &Surface, fade: f32) {
    if g.begin(s).is_err() {
        return;
    }
    let (w, h) = (s.w as f32, s.h as f32);
    g.place(1.0, 0.0, 0.0);
    g.fill(rect(0.0, 0.0, w, h), 0.0, BLACK);
    let local = clock::local();
    let (hour, minute) = (local.rem_euclid(clock::DAY) / 3600, (local.rem_euclid(3600) / 60) as f32);
    let k = (w / 1600.0).min(h / 900.0);
    // Redup di malam hari, dan bergeser sedikit tiap menit supaya tidak membekas di layar OLED.
    g.alpha.set(fade * if (5..22).contains(&hour) { 1.0 } else { 0.55 });
    let drift = (14.0 * (minute * 0.9).sin(), 10.0 * (minute * 1.3).cos());
    g.place(k, (w - 1600.0 * k) / 2.0 + drift.0 * k, (h - 900.0 * k) / 2.0 + drift.1 * k);

    // Tanggal dan jam di tengah, sedikit ke atas.
    let date = culture::capital(&culture::day_text(local, "dddd, d MMMM yyyy"));
    let (time, half) = culture::big_clock(local);
    let top = (900.0 - 150.0 - 51.0 - 330.0) / 2.0;
    g.text(&date, rect(0.0, top, 1600.0, 51.0), Txt::new(38.0, gray(0xB0)).center());
    let style = Txt::new(340.0, gray(0xF2)).bold();
    let wide = g.width(&time, style);
    g.text(&time, rect(800.0 - wide / 2.0 - 20.0, top + 51.0, wide + 40.0, 330.0), style.center());
    if !half.is_empty() {
        g.text(&half, rect(800.0 + wide / 2.0 + 12.0, top + 51.0 + 210.0, 200.0, 70.0), Txt::new(54.0, gray(0xB0)).bold());
    }

    let weather = a.weather.as_ref().filter(|_| a.set.standby_weather);
    let now = clock::unix_ms() / 1000;
    let worship = a.worship().filter(|_| a.set.standby_prayer);
    let song = a.track.as_ref().filter(|s| a.set.standby_music && s.playing);

    // Baris jadwal hari ini: yang sudah lewat redup, yang berikutnya paling terang.
    let mut bottom = 900.0 - 56.0;
    if let Some(x) = &worship {
        let cell = |t: &crate::core::prayer::Time| g.width(&t.name, Txt::new(18.0, BLACK).bold()).max(92.0) + 24.0;
        let whole: f32 = x.times.iter().map(cell).sum();
        let (mut left, off) = (800.0 - whole / 2.0, a.place_offset());
        for (i, time) in x.times.iter().enumerate() {
            let next = i == x.next;
            let c = gray(if time.at <= now { 0x5E } else if next { 0xF2 } else { 0xA6 });
            let weight = |t: Txt| if next { t.bold() } else { t };
            let w = cell(time);
            g.text(&time.name, rect(left, bottom - 58.0, w, 24.0), weight(Txt::new(18.0, c)).center());
            g.text(&clock::hm(time.at + off), rect(left, bottom - 34.0, w, 34.0), weight(Txt::new(25.0, c)).center());
            left += w;
        }
        bottom -= 58.0 + 40.0;
    }

    // Cuaca, jadwal berikutnya, dan lagu berjajar di tengah.
    let (big, name, small) = (Txt::new(54.0, gray(0xF2)).bold(), Txt::new(22.0, gray(0xF2)), Txt::new(19.0, gray(0x98)));
    let fit = |s: &str, t: Txt| g.width(s, t).min(330.0);
    let mut parts: Vec<(f32, Box<dyn Fn(f32, f32)>)> = vec![];
    if let Some(w) = weather {
        let (temp, sky) = (degrees(w.temp, a.set.fahrenheit), t(w.sky.describe(w.day)));
        let place = a.weather_city().map(|p| p.name.clone()).unwrap_or_default();
        let (tw, nw) = (fit(&temp, big), fit(&sky, name).max(fit(&place, small)));
        let (kind, day) = (w.sky, w.day);
        parts.push((64.0 + 18.0 + tw + 18.0 + nw, Box::new(move |x, y| {
            marks::weather(g, rect(x, y - 32.0, 64.0, 64.0), kind, day, false);
            g.text(&temp, rect(x + 82.0, y - 36.0, tw + 2.0, 72.0), big);
            g.text(&sky, rect(x + 100.0 + tw, y - 29.0, nw + 2.0, 30.0), name);
            g.text(&place, rect(x + 100.0 + tw, y + 1.0, nw + 2.0, 26.0), small);
        })));
    }
    if let Some(x) = &worship {
        let next = &x.times[x.next];
        let (at, left) = (clock::hm(next.at + a.place_offset()), f("{0} lagi", &[&clock::left(next.at - now)]));
        let title = next.name.clone();
        let (tw, nw) = (fit(&at, big), fit(&title, name).max(fit(&left, small)));
        parts.push((tw + 18.0 + nw, Box::new(move |x, y| {
            g.text(&at, rect(x, y - 36.0, tw + 2.0, 72.0), big);
            g.text(&title, rect(x + tw + 18.0, y - 29.0, nw + 2.0, 30.0), name);
            g.text(&left, rect(x + tw + 18.0, y + 1.0, nw + 2.0, 26.0), small);
        })));
    }
    if let Some(s) = song {
        let nw = fit(&s.title, name).max(fit(&s.artist, small));
        parts.push((76.0 + 18.0 + nw, Box::new(move |x, y| {
            let cover = rect(x, y - 38.0, 76.0, 76.0);
            g.fill(cover, 14.0, gray(0x22));
            if let Some((p, _)) = &a.cover {
                g.picture(p, cover, 14.0);
            }
            g.text(&s.title, rect(x + 94.0, y - 29.0, nw + 2.0, 30.0), name);
            g.text(&s.artist, rect(x + 94.0, y + 1.0, nw + 2.0, 26.0), small);
        })));
    }
    let whole: f32 = parts.iter().map(|p| p.0 + 72.0).sum();
    let mut x = 800.0 - whole / 2.0;
    for (wide, paint) in parts {
        paint(x + 36.0, bottom - 38.0);
        x += wide + 72.0;
    }
    let _ = g.end();
}

impl Part for Standby {
    fn name(&self) -> &'static str {
        "siaga"
    }
    fn act(&mut self, a: &mut App, what: &str, _n: i64, now: f64) {
        match what {
            "tampilkan" => self.show(a, now),
            "tutup" => self.hide(),
            _ => {}
        }
    }
    fn layer(&mut self, _a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        if !self.covers.iter().any(|c| c.layer.id() == id) {
            return false;
        }
        // Klik yang memulainya jangan langsung menutupnya.
        if now - self.shown > 400.0 && matches!(pane, Pane::Down(..) | Pane::Key(_) | Pane::Wheel(_) | Pane::Close) {
            self.hide();
        }
        true
    }
    fn second(&mut self, a: &mut App, now: f64) {
        if !self.covers.is_empty() {
            return;
        }
        let minutes = a.set.standby_minutes;
        // HanzDeck sendiri sedang dipakai, misalnya naskah prompter yang berjalan, jadi jangan ditutup layar siaga.
        let busy = a.part::<super::prompter::Prompter>().is_some_and(|p| p.running());
        if minutes > 0 && due(minutes, senses::idle(), a.fullscreen(), senses::screen_in_use(), busy) {
            self.show(a, now);
        }
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.covers.is_empty() {
            return;
        }
        if now - self.shown > 400.0 && now - self.watched >= 100.0 {
            self.watched = now;
            let idle = senses::idle();
            if idle < self.idle {
                return self.hide();
            }
            self.idle = idle;
        }
        self.paint(a, now);
    }
    fn moving(&self, now: f64) -> bool {
        !self.covers.is_empty() && now - self.shown < 900.0
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        (!self.covers.is_empty()).then_some(now + 100.0)
    }
    fn quit(&mut self, _a: &mut App) {
        self.hide();
    }
    fn sections(&self) -> &'static [&'static str] {
        &["Layar siaga"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        let s = &a.set;
        r.head("Layar siaga");
        let labels: Vec<String> = MINUTES.iter().map(|m| if *m == 0 { "Mati".into() } else { f("{0} menit", &[m]) }).collect();
        let options: Vec<(&str, i32)> = labels.iter().map(String::as_str).zip(MINUTES).collect();
        r.choice("Muncul setelah komputer didiamkan", &options, s.standby_minutes, |s, v| s.standby_minutes = v);
        r.note("Jam besar satu layar penuh. Tidak muncul saat ada video, presentasi, permainan layar penuh, atau prompter yang berjalan.");
        r.toggle("Cuaca", s.standby_weather, |s, v| s.standby_weather = v);
        r.toggle("Waktu ibadah", s.standby_prayer, |s, v| s.standby_prayer = v);
        r.toggle("Lagu yang diputar", s.standby_music, |s, v| s.standby_music = v);
        r.call("Gerakkan mouse untuk menutupnya", "Tampilkan sekarang", ("siaga", "tampilkan", 0));
        r.note("Layar tetap mati menurut pengaturan daya Windows. Dari pukul 22 sampai 5, tampilannya diredupkan.");
    }
}

#[cfg(test)]
pub fn photo(a: &App) -> Option<Surface> {
    let s = Surface::new(1600, 900).ok()?;
    draw(a, a.gfx(), &s, 1.0);
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muncul_hanya_saat_benar_benar_didiamkan() {
        assert!(due(5, 300_000, false, false, false));
        assert!(!due(0, 9_000_000, false, false, false), "dimatikan");
        assert!(!due(5, 299_999, false, false, false) && !due(5, 300_000, true, false, false) && !due(5, 300_000, false, true, false) && !due(5, 300_000, false, false, true));
    }
}
