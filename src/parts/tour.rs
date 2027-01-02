//! Tur singkat: kartu petunjuk di bawah notch yang asli, satu per satu. Esc atau Lewati menutupnya kapan saja.
use super::{Part, hotkeys, intro::Intro};
use crate::{
    Act, Page, ScrollId,
    app::{App, Board, View},
    geom::{Rect, rect},
    gfx::Txt,
    lang::{f, t},
    notch::PANEL_WIDTH,
    settings::{HotkeyAction, NotchTrigger},
    ui::Ui,
    win::{
        layer::{Layer, Level},
        window::Pane,
    },
};
use std::cell::Cell;
use crate::win::keys::*;

/// Lebar kartunya, ruang di samping dan bawahnya, dan tempat panahnya di atas.
const WIDE: f32 = 348.0;
const EDGE: f32 = 14.0;
const ARROW: f32 = 8.0;
const NAME: &str = "tur";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    Closed,
    Pages,
    Pin,
    Settings,
    None,
}
struct Step {
    at: Spot,
    title: String,
    text: String,
}

#[derive(Default)]
pub struct Tour {
    /// Menunggu jendela sebelumnya menutup dan notch sampai di tempatnya.
    begin: Option<f64>,
    layer: Option<Layer>,
    board: Board,
    steps: Vec<Step>,
    at: usize,
    /// Kapan letak kartunya dihitung lagi, setelah notch selesai membuka atau berganti ukuran.
    settle: Option<f64>,
    /// Kapan bagian yang dijelaskan diberi bingkai, dan letak bagian itu di panel saat terakhir digambar.
    lit: f64,
    spot: Cell<Option<Rect>>,
    was_open: bool,
    /// Tombol yang dipilih dengan keyboard: 0 Lanjut, 1 Lewati.
    focus: Option<usize>,
    /// Letak ujung panahnya dari tepi kiri kartu, dan letak jendelanya.
    arrow: f32,
    place: (i32, i32),
    k: f32,
    stale: bool,
}

fn act(what: &'static str) -> Act {
    Act::Part(NAME, what, 0)
}

impl App {
    /// Penunjuk singkat di sekitar notch.
    pub fn show_tour(&mut self) {
        let now = self.now();
        self.with::<Tour>(|t, _| t.begin = t.layer.is_none().then_some(now + 700.0));
    }
}

impl Tour {
    pub fn is_running(&self) -> bool {
        self.begin.is_some() || self.layer.is_some()
    }
    fn open(&mut self, a: &mut App, now: f64) {
        let Ok(layer) = Layer::new(&t("Tur singkat"), Level::Top, true) else { return };
        *self = Tour { layer: Some(layer), steps: steps(a), k: a.dpi(), ..Default::default() };
        self.go(a, 0, now);
        if let Some(l) = &self.layer {
            l.show(true);
            if !cfg!(test) {
                l.focus();
            }
        }
    }
    fn close(&mut self, a: &mut App, now: f64) {
        *self = Tour::default();
        a.release(now);
        a.redraw();
    }
    fn go(&mut self, a: &mut App, step: usize, now: f64) {
        if step >= self.steps.len() {
            return self.close(a, now);
        }
        let at = self.steps[step].at;
        (self.at, self.lit, self.settle, self.stale) = (step, now + 460.0, Some(now + 480.0), true);
        self.spot.set(spot(a, None, at));
        a.open_for_tour(at != Spot::Closed, now);
        self.was_open = a.notch_open();
        self.set_place(a);
    }
    fn set_place(&mut self, a: &App) {
        let (center, bottom) = a.below();
        let wide = WIDE + 2.0 * EDGE;
        let left = center as f32 - wide * self.k / 2.0;
        self.place = (left.round() as i32, bottom + (ARROW * self.k).round() as i32);
        let target = self.spot.get().map_or(center as f32, |s| a.across(s.x + s.w.min(560.0) / 2.0));
        let arrow = ((target - left) / self.k - EDGE - 9.0).clamp(18.0, WIDE - 36.0);
        (self.arrow, self.stale) = (arrow, true);
    }

    /// Menandai bagian notch yang sedang dijelaskan, setelah baris atasnya digambar.
    pub fn point_out(&self, a: &App, ui: &Ui, now: f64) {
        let Some(step) = self.steps.get(self.at).filter(|_| self.layer.is_some()) else { return };
        let Some(r) = spot(a, Some(ui), step.at) else { return };
        self.spot.set(Some(r));
        let waited = now - self.lit;
        if waited < 0.0 {
            return;
        }
        // Berdenyut tiga kali, lalu diam.
        let beat = (waited / 620.0) as f32;
        let share = if beat >= 6.0 || a.ms(1.0) <= 0.0 { 1.0 } else { 1.0 - 0.65 * if beat as i32 % 2 == 0 { beat.fract() } else { 1.0 - beat.fract() } };
        ui.g.frame(r.inset(-3.0, -3.0), 12.0, ui.th.accent.fade(share), 2.0);
    }

    fn height(&self, a: &App) -> f32 {
        let text = self.steps.get(self.at).map_or(0.0, |s| a.gfx().measure(&s.text, body(a), WIDE - 34.0).1);
        // Tepi atas, judul, teks beserta jaraknya, tombol, lalu tepi bawah.
        1.0 + 15.0 + 21.0 + 6.0 + text.ceil() + 14.0 + 31.0 + 14.0 + 1.0
    }
    fn view(&self) -> View {
        (self.k, 0.0, 0.0)
    }
    fn pixels(&self, a: &App) -> (i32, i32) {
        (((WIDE + 2.0 * EDGE) * self.k).round() as i32, ((ARROW + self.height(a) + EDGE) * self.k).round() as i32)
    }
    fn draw(&self, a: &App, ui: &mut Ui) {
        let Some(step) = self.steps.get(self.at) else { return };
        let (g, th, last) = (ui.g, ui.th, self.at + 1 == self.steps.len());
        let card = rect(EDGE, ARROW, WIDE, self.height(a));
        g.framed(card, 16.0, th.panel, th.track);
        g.shape("M0,9 L9,0 L18,9 Z", card.x + self.arrow, 0.0, 1.0, th.panel);
        let inner = rect(card.x + 19.0, card.y + 16.0, WIDE - 34.0, card.h);
        ui.text(&step.title, rect(inner.x, inner.y, inner.w, 21.0), ui.strong(16.0));
        let tall = g.measure(&step.text, body(a), inner.w).1.ceil();
        ui.text(&step.text, rect(inner.x, inner.y + 27.0, inner.w, tall + 2.0), body(a));
        let y = inner.y + 27.0 + tall + 14.0;
        let (next, skip) = (t(if last { "Selesai" } else { "Lanjut" }), t("Lewati"));
        let b = rect(inner.right() - g.width(&next, ui.strong(13.0)) - 32.0, y, g.width(&next, ui.strong(13.0)) + 32.0, 31.0);
        ui.primary_button(b, &next, act("lanjut"));
        let wide = g.width(&skip, ui.plain(13.0)) + 28.0;
        let s = rect(b.x - 6.0 - wide, y, wide, 31.0);
        if !last {
            ui.text_button(s, &skip, act("tutup"), true);
        }
        if let Some(r) = self.focus.map(|f| if f == 0 { b } else { s }) {
            g.frame(r.inset(-1.0, -1.0), 10.0, th.accent, 2.0);
        }
        ui.text(&f("{0} dari {1}", &[&(self.at + 1), &self.steps.len()]), rect(inner.x, y, 100.0, 31.0), ui.dim(12.5));
    }
    fn paint(&mut self, a: &mut App) {
        self.stale = false;
        let (w, h) = self.pixels(a);
        let Some(mut layer) = self.layer.take() else { return };
        if let Some(s) = layer.take(w, h) {
            let (mut board, th, view) = (std::mem::take(&mut self.board), a.th, self.view());
            a.draw_board(&mut board, view, &s, th, |a, ui| self.draw(a, ui));
            self.board = board;
            layer.present(s, self.place.0, self.place.1, 1.0);
        }
        self.layer = Some(layer);
    }
}

fn body(a: &App) -> Txt {
    Txt::new(13.5, a.th.fg).wrap().top()
}

/// Daerah bagian ini di panel. Ikonnya bisa sedang disembunyikan sampai ditunjuk, tetapi tempatnya tetap.
fn spot(a: &App, ui: Option<&Ui>, at: Spot) -> Option<Rect> {
    let drawn = |act: Act| ui?.hits.iter().find(|h| h.act == act).map(|h| h.area);
    let bell = if a.missed() > 0 && a.page != Page::Notifications { 34.0 } else { 0.0 };
    match at {
        Spot::Pages => Some(ui.and_then(|u| u.scrolled.iter().find(|s| s.id == ScrollId::Nav)).map_or(rect(20.0, 15.0, PANEL_WIDTH - 108.0 - bell, 30.0), |s| s.area)),
        Spot::Pin => Some(drawn(Act::Pin).unwrap_or(rect(PANEL_WIDTH - 88.0, 15.0, 34.0, 30.0))),
        Spot::Settings => Some(drawn(Act::Settings).unwrap_or(rect(PANEL_WIDTH - 54.0, 15.0, 34.0, 30.0))),
        Spot::Closed | Spot::None => None,
    }
}

/// Pintasan yang sedang dipakai untuk tindakan ini; kosong bila belum diatur atau dimatikan.
fn keys(a: &App, action: HotkeyAction) -> String {
    a.set.hotkeys.iter().find(|k| k.action == action && k.enabled).and_then(hotkeys::combo).map(|c| c.shown()).unwrap_or_default()
}
fn steps(a: &App) -> Vec<Step> {
    let step = |at: Spot, title: &str, text: String| Step { at, title: t(title), text };
    let (search, ask) = (keys(a, HotkeyAction::Search), keys(a, HotkeyAction::AskAi));
    let mut all = vec![
        step(Spot::Closed, "Ini notch Anda", t(if a.set.trigger == NotchTrigger::Hover { "Arahkan mouse ke notch di atas untuk membukanya." } else { "Klik notch di atas untuk membukanya." })),
        step(Spot::Pages, "Pindah halaman", t("Setiap ikon membuka halamannya. Urutan dan isinya bisa diatur di Pengaturan, bagian Halaman.")),
        step(Spot::Pin, "Biarkan terbuka", t("Klik ikon pin supaya notch tidak menutup sendiri. Klik sekali lagi untuk melepasnya.")),
    ];
    if !search.is_empty() && !ask.is_empty() {
        all.push(step(Spot::None, "Dari keyboard", f("{0} untuk mencari, {1} untuk Tanya AI. Semua pintasan bisa diganti.", &[&search, &ask])));
    }
    all.push(step(Spot::Settings, "Semua pengaturan", t("Klik ikon roda gigi, atau klik kanan ikon KCG Notch di dekat jam Windows. Tur ini bisa diulang dari bagian Umum.")));
    all
}

impl Part for Tour {
    fn name(&self) -> &'static str {
        NAME
    }
    fn act(&mut self, a: &mut App, what: &str, _n: i64, now: f64) {
        match what {
            "mulai" => self.begin = self.layer.is_none().then_some(now + 700.0),
            "lanjut" if self.layer.is_some() => self.go(a, self.at + 1, now),
            "tutup" if self.layer.is_some() => self.close(a, now),
            _ => {}
        }
    }
    fn layer(&mut self, a: &mut App, id: isize, pane: Pane, now: f64) -> bool {
        let Some(layer) = self.layer.take_if(|l| l.id() == id) else { return false };
        let mut call = None;
        match pane {
            Pane::Close => call = Some("tutup"),
            Pane::Key(k) => match VIRTUAL_KEY(k) {
                VK_ESCAPE => call = Some("tutup"),
                VK_RETURN | VK_SPACE => call = if self.focus == Some(1) { Some("tutup") } else { (VIRTUAL_KEY(k) == VK_RETURN || self.focus.is_some()).then_some("lanjut") },
                VK_TAB if self.at + 1 < self.steps.len() => self.focus = Some(self.focus.map_or(0, |f| 1 - f)),
                VK_TAB => self.focus = Some(0),
                _ => {}
            },
            Pane::Wheel(_) => {}
            pane => {
                if let Pane::Down(..) = pane {
                    self.focus = None;
                }
                let (mut board, view) = (std::mem::take(&mut self.board), self.view());
                a.board_input(&mut board, view, &layer, pane);
                self.board = board;
            }
        }
        (self.layer, self.stale) = (Some(layer), true);
        if let Some(what) = call {
            self.act(a, what, 0, now);
        }
        true
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.begin.take_if(|t| now >= *t).is_some() && !a.hidden() && !a.part::<Intro>().is_some_and(Intro::is_open) {
            self.open(a, now);
        }
        if self.layer.is_none() {
            return;
        }
        // Notch dibuka sendiri oleh pengguna: itu yang diminta langkah pertama.
        let open = a.notch_open();
        if open && !std::mem::replace(&mut self.was_open, open) && self.at == 0 {
            self.go(a, 1, now);
        }
        if self.settle.take_if(|t| now >= *t).is_some() {
            self.set_place(a);
        }
        if self.steps.get(self.at).is_some_and(|s| !matches!(s.at, Spot::Closed | Spot::None)) && (0.0..3800.0).contains(&(now - self.lit)) {
            a.redraw();
        }
        if self.stale {
            self.paint(a);
        }
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        let beat = self.layer.as_ref().filter(|_| now < self.lit + 3800.0).map(|_| if now < self.lit { self.lit } else { now + 16.0 });
        [self.begin, self.settle, beat, self.layer.as_ref().filter(|_| self.stale).map(|_| now)].into_iter().flatten().reduce(f64::min)
    }
    fn settings_changed(&mut self, _a: &mut App, _before: &crate::settings::Settings, _now: f64) {
        self.stale = true;
    }
    fn display(&mut self, a: &mut App, _now: f64) {
        if self.layer.is_some() {
            self.k = a.dpi();
            self.set_place(a);
        }
    }
    fn quit(&mut self, _a: &mut App) {
        *self = Tour::default();
    }
}

/// Kartu langkah ini pada skala 1 dengan panah di tengahnya, untuk foto pembanding. Notch-nya dipotret `shot`.
#[cfg(test)]
pub fn photo_on(a: &mut App, step: usize) -> crate::gfx::Surface {
    if a.part::<Tour>().is_some_and(|t| t.layer.is_none()) {
        a.with::<Tour>(|t, a| t.open(a, 0.0));
    }
    let mut out = None;
    a.with::<Tour>(|t, a| {
        t.go(a, step, 0.0);
        (t.lit, t.k, t.arrow) = (-1e9, 1.0, WIDE / 2.0 - 9.0);
        let (w, h) = t.pixels(a);
        let s = crate::gfx::Surface::new(w, h).unwrap();
        let (mut board, th) = (std::mem::take(&mut t.board), a.th);
        a.draw_board(&mut board, t.view(), &s, th, |a, ui| t.draw(a, ui));
        out = Some(s);
    });
    out.unwrap()
}
/// Kartu tiap langkah, dan notch dengan bagian yang sedang dijelaskan.
#[cfg(test)]
pub fn photos(a: &mut App, shot: &dyn Fn(&mut App, &str), save: &dyn Fn(&crate::gfx::Surface, &str)) {
    (a.page, a.alert) = (Page::Home, None);
    let was = a.pinned();
    if was {
        a.act(Act::Pin);
    }
    a.with::<Tour>(|t, a| t.open(a, 0.0));
    for i in 0..a.part::<Tour>().map_or(0, |t| t.steps.len()) {
        a.with::<Tour>(|t, a| {
            t.go(a, i, 0.0);
            t.lit = -1e9;
        });
        if i > 0 {
            shot(a, &format!("tur-{}-notch", i + 1));
        }
        a.with::<Tour>(|t, a| {
            t.k = 1.5;
            let (w, h) = t.pixels(a);
            let Ok(s) = crate::gfx::Surface::new(w, h) else { return };
            // Panahnya seperti di layar 100%: kartunya tepat di bawah tengah notch.
            t.arrow = t.spot.get().map_or(WIDE / 2.0 - 9.0, |r| (WIDE / 2.0 + (r.x + r.w.min(560.0) / 2.0 - PANEL_WIDTH / 2.0) * 0.88 - 9.0).clamp(18.0, WIDE - 36.0));
            let (mut board, th) = (std::mem::take(&mut t.board), a.th);
            a.draw_board(&mut board, t.view(), &s, th, |a, ui| t.draw(a, ui));
            save(&s, &format!("tur-{}", i + 1));
        });
    }
    a.with::<Tour>(|t, a| t.close(a, 0.0));
    if was {
        a.act(Act::Pin);
    }
}

#[cfg(test)]
mod tests {
    use super::{super::trial, *};

    fn tour(a: &App) -> &Tour {
        a.part::<Tour>().unwrap()
    }

    #[test]
    fn urutan_dan_teksnya_mengikuti_setelan() {
        trial("tur-teks", |a| {
            let titles = |a: &App| steps(a).into_iter().map(|s| s.title).collect::<Vec<_>>();
            assert_eq!(titles(a), ["Ini notch Anda", "Pindah halaman", "Biarkan terbuka", "Dari keyboard", "Semua pengaturan"]);
            let all = steps(a);
            assert_eq!(all[0].text, "Arahkan mouse ke notch di atas untuk membukanya.");
            let find = if cfg!(target_os = "linux") { "Ctrl+Alt+F" } else { "Alt+Spasi" };
            assert_eq!(all[3].text, format!("{find} untuk mencari, Ctrl+Alt+Spasi untuk Tanya AI. Semua pintasan bisa diganti."));
            a.change(|s| {
                s.trigger = NotchTrigger::Click;
                s.hotkeys.iter_mut().filter(|k| k.action == HotkeyAction::AskAi).for_each(|k| k.enabled = false);
            });
            assert_eq!((titles(a).len(), steps(a)[0].text.as_str()), (4, "Klik notch di atas untuk membukanya."), "pintasan yang dimatikan tidak disebut");
        });
    }

    #[test]
    fn membuka_notch_melanjutkan_turnya() {
        trial("tur", |a| {
            a.show_tour();
            let start = a.now();
            a.with::<Tour>(|t, a| t.step(a, start + 300.0));
            assert!(tour(a).is_running() && tour(a).layer.is_none(), "menunggu jendela sebelumnya menutup");
            a.with::<Tour>(|t, a| t.step(a, start + 800.0));
            assert!(tour(a).layer.is_some() && !a.notch_open());
            a.act(Act::Pin);
            a.with::<Tour>(|t, a| t.step(a, start + 900.0));
            assert_eq!(tour(a).at, 1);
            a.order((NAME, "lanjut", 0));
            a.order((NAME, "lanjut", 0));
            assert!(a.notch_open() && tour(a).at == 3);
            a.order((NAME, "lanjut", 0));
            a.order((NAME, "lanjut", 0));
            assert!(!tour(a).is_running() && a.pinned(), "sematan pengguna tidak ikut dilepas");
            a.act(Act::Pin);

            a.with::<Tour>(|t, a| {
                t.open(a, 0.0);
                let id = t.layer.as_ref().unwrap().id();
                assert!(t.layer(a, id, Pane::Key(VK_RETURN.0), 0.0) && t.at == 1);
                assert!(a.notch_open(), "notch dibuka sendiri untuk langkah kedua");
                assert!(t.layer(a, id, Pane::Key(VK_ESCAPE.0), 0.0) && !t.is_running());
            });
        });
    }

    #[test]
    fn panahnya_menunjuk_bagian_yang_dijelaskan() {
        trial("tur-panah", |a| {
            a.with::<Tour>(|t, a| {
                t.open(a, 0.0);
                t.go(a, 2, 0.0);
                let pin = t.arrow;
                t.go(a, 4, 0.0);
                assert!(t.arrow >= pin && pin > WIDE / 2.0 && t.arrow <= WIDE - 36.0, "{pin} {}", t.arrow);
                let (_, bottom) = a.below();
                assert_eq!(t.place.1, bottom + (ARROW * t.k).round() as i32);
                t.close(a, 0.0);
            });
        });
    }
}
