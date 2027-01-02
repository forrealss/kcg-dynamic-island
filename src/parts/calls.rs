//! Tanda di bar atas selama mic atau kamera dipakai aplikasi lain, ada panggilan, atau layarnya dibagikan, beserta cara
//! menghentikannya. Deretannya menggambar tandanya (`status.rs`); yang memantau `win::live`.
use super::{
    Part,
    flyout::Sheet,
    status::Status,
};
use crate::{
    app::{App, Hud},
    lang::{f, t},
    settings::Settings,
    shared::icons::Ready,
    win::live::{self, Ask, Heard, Live, Stop, Who},
};
use std::{any::Any, sync::mpsc::Sender};

/// Dari kiri ke kanan. Yang paling perlu segera dihentikan berada paling kiri, jadi tidak bergeser saat yang lain muncul.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sign {
    Share,
    Call,
    Camera,
    Mic,
}

/// Lama bar yang bersembunyi muncul sendiri begitu ada tanda baru.
const NOTICE: f64 = 3500.0;
/// Lama tandanya redup selagi aplikasinya diminta berhenti, bila tidak ada jawaban.
const PATIENCE: f64 = 8000.0;

#[derive(Default)]
pub struct Calls {
    pub now: Live,
    to: Option<Sender<Ask>>,
    busy: Option<(Sign, f64)>,
    /// Sampai kapan klik kedua menutup aplikasinya.
    sure: f64,
    /// Sampai kapan bar yang bersembunyi ikut terlihat.
    fresh: f64,
}

/// Bar atasnya disusun lagi.
fn refresh(a: &mut App) {
    if let Some(s) = a.part_mut::<Status>() {
        s.version += 1;
    }
    a.touch_flyout();
}
fn names(all: &[Who]) -> String {
    all.iter().map(|w| w.name.as_str()).collect::<Vec<_>>().join(", ")
}

impl Calls {
    pub fn signs(&self) -> Vec<Sign> {
        let n = &self.now;
        let all = [(Sign::Share, n.share.is_some()), (Sign::Call, n.call.is_some()), (Sign::Camera, !n.camera.is_empty()), (Sign::Mic, !n.mic.is_empty() || n.call.is_some())];
        all.into_iter().filter(|s| s.1).map(|s| s.0).collect()
    }
    pub fn tip(&self, s: Sign) -> String {
        let n = &self.now;
        let name = |w: &Option<Who>| w.as_ref().map_or(String::new(), |w| w.name.clone());
        match s {
            Sign::Share => f("Layar dibagikan lewat {0}. Klik untuk berhenti.", &[&name(&n.share)]),
            Sign::Call => f("Akhiri panggilan {0}", &[&name(&n.call)]),
            Sign::Camera => f("Kamera dipakai {0}", &[&names(&n.camera)]),
            Sign::Mic if n.mic.is_empty() => t("Mic sedang tidak dipakai."),
            Sign::Mic if n.muted => f("Mic dimatikan, {0} tidak mendengar apa pun. Klik untuk menghidupkan.", &[&names(&n.mic)]),
            Sign::Mic if n.hushed => f("Mic dimatikan di {0}. Klik untuk menghidupkan.", &[&name(&n.call)]),
            Sign::Mic => f("Mic dipakai {0}. Klik untuk mematikan mic.", &[&names(&n.mic)]),
        }
    }
    /// Baru saja ada yang mulai memakai mic, kamera, atau layarnya, jadi bar yang bersembunyi perlu terlihat sebentar.
    pub fn notice(&self, now: f64) -> bool {
        now < self.fresh
    }
    /// Tidak ada suara yang keluar: dimatikan di Windows, di dalam aplikasinya, atau mic-nya memang sedang dilepas.
    pub fn silent(&self) -> bool {
        self.now.muted || self.now.hushed || self.now.mic.is_empty()
    }
    /// Sedang diminta berhenti, jadi belum bisa ditekan lagi.
    pub fn waits(&self, s: Sign) -> bool {
        self.busy.is_some_and(|b| b.0 == s)
    }
    fn ask(&mut self, a: &mut App, what: Stop, sign: Sign, now: f64) {
        if self.waits(sign) {
            return;
        }
        if let Some(to) = &self.to {
            let _ = to.send(Ask::Stop(what));
        }
        self.busy = Some((sign, now + PATIENCE));
        refresh(a);
    }
    #[cfg(test)]
    pub fn listen_with(&mut self, to: Sender<Ask>) {
        self.to = Some(to);
    }
    #[cfg(test)]
    pub fn sample(&mut self, muted: bool) {
        let who = |name: &str| Who { name: name.into(), path: format!(r"C:\{name}\{name}.exe") };
        self.now = Live { mic: vec![who("Discord")], muted, hushed: false, camera: vec![who("Discord")], call: Some(who("Discord")), share: Some(who("Discord")) };
    }
}

/// Isi menu tandanya: siapa yang memakai apa, dan semua yang bisa dihentikan.
pub fn sheet(a: &App, s: &mut Sheet) {
    let Some(c) = a.part::<Calls>() else { return };
    let (n, order) = (&c.now, |what: &'static str| move |a: &mut App| a.order((live::PART, what, 0)));
    s.title(t("Mic, kamera, dan panggilan"));
    let used: Vec<String> = [("Mic dipakai {0}", &n.mic), ("Kamera dipakai {0}", &n.camera)].into_iter().filter(|u| !u.1.is_empty()).map(|u| f(u.0, &[&names(u.1)])).collect();
    s.note(if used.is_empty() { t("Tidak ada aplikasi yang memakai mic atau kamera.") } else { used.join("\n") });
    s.line();
    if n.share.is_some() {
        s.item("\u{E71A}", t("Berhenti membagikan layar"), order("berhenti"));
    }
    if let Some(w) = &n.call {
        s.item("\u{E778}", f("Akhiri panggilan {0}", &[&w.name]), order("akhiri"));
    }
    if !n.mic.is_empty() {
        s.item(if c.silent() { "\u{E720}" } else { "\u{F781}" }, t(if c.silent() { "Hidupkan mic" } else { "Matikan mic" }), order("mic"));
    }
    // Menutup browser ikut membuang semua tabnya, jadi tidak ditawarkan.
    if let Some(w) = n.call.as_ref().or(n.share.as_ref()).filter(|w| !live::browser(&w.path)) {
        let close = f("Tutup {0}", &[&w.name]);
        s.keep("\u{E8BB}", if a.now() < c.sure { f("Klik lagi untuk {0}", &[&crate::lang::inline(&close)]) } else { close }, order("tutup"));
    }
    s.line();
    s.item("\u{E713}", t("Pengaturan bar atas"), |a| a.open_options(Some("Bar atas")));
}

impl Part for Calls {
    fn name(&self) -> &'static str {
        live::PART
    }
    fn second(&mut self, a: &mut App, now: f64) {
        let wanted = live::ABLE && a.set.bar_on && a.set.bar_calls && !cfg!(test);
        if wanted != self.to.is_some() {
            match self.to.take() {
                Some(to) => {
                    let _ = to.send(Ask::Quit);
                    (self.now, self.busy) = (Live::default(), None);
                    refresh(a);
                }
                None => self.to = Some(live::watch(a.link())),
            }
        }
        if self.busy.is_some_and(|b| now > b.1) {
            self.busy = None;
            refresh(a);
        }
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, now: f64) {
        if (before.bar_on, before.bar_calls) != (a.set.bar_on, a.set.bar_calls) {
            self.second(a, now);
        }
    }
    fn act(&mut self, a: &mut App, what: &str, _n: i64, now: f64) {
        match what {
            "mic" => {
                // Mematikan berarti di Windows, supaya tidak ada aplikasi yang mendengar. Yang dimatikan di aplikasinya dihidupkan di sana juga.
                let off = !self.silent();
                let what = match self.now.call.clone().filter(|_| !off && !self.now.muted) {
                    Some(w) => Stop::Own(w),
                    None => Stop::Mic(off),
                };
                if let Some(to) = &self.to {
                    let _ = to.send(Ask::Stop(what));
                }
                a.show_hud(Hud::text(if off { "\u{F781}" } else { "\u{E720}" }, t(if off { "Mic dimatikan" } else { "Mic dihidupkan" })), now);
            }
            "akhiri" => {
                if let Some(w) = self.now.call.clone() {
                    self.ask(a, Stop::Call(w), Sign::Call, now);
                }
            }
            "berhenti" => {
                if let Some(w) = self.now.share.clone() {
                    self.ask(a, Stop::Share(w), Sign::Share, now);
                }
            }
            // Menutup paksa bisa membuang pekerjaan di aplikasinya, jadi butuh klik kedua.
            "tutup" if now < self.sure => {
                self.sure = 0.0;
                if let Some(w) = self.now.call.clone().or_else(|| self.now.share.clone()) {
                    a.close_flyout(true);
                    self.ask(a, Stop::Close(w), Sign::Call, now);
                }
            }
            "tutup" => {
                self.sure = now + 3000.0;
                a.touch_flyout();
            }
            _ => {}
        }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let news = match news.downcast::<Heard>() {
            Ok(h) => *h,
            Err(other) => {
                // Ikon aplikasinya sudah siap.
                if other.is::<Ready>() {
                    refresh(a);
                }
                return;
            }
        };
        match news {
            Heard::Now(n) => {
                let before = self.signs();
                self.now = n;
                if self.signs().iter().any(|s| !before.contains(s)) {
                    self.fresh = now + NOTICE;
                }
            }
            Heard::Tried(what, done) => {
                self.busy = None;
                let hud = match (&what, done) {
                    (Stop::Mic(_) | Stop::Own(_), true) => None,
                    (Stop::Mic(_) | Stop::Own(_), false) => Some(Hud { warn: true, ..Hud::text("\u{E783}", t("Mic tidak bisa diubah dari sini")) }),
                    (Stop::Share(_), true) => Some(Hud::text("\u{E71A}", t("Layar tidak lagi dibagikan"))),
                    (Stop::Call(w) | Stop::Close(w), true) => Some(Hud::text("\u{E778}", f("Panggilan {0} diakhiri", &[&w.name]))),
                    (Stop::Call(w) | Stop::Share(w) | Stop::Close(w), false) => Some(Hud { warn: true, ..Hud::text("\u{E783}", f("{0} tidak bisa dihentikan dari sini", &[&w.name])) }),
                };
                hud.into_iter().for_each(|h| a.show_hud(h, now));
            }
        }
        refresh(a);
    }
    fn quit(&mut self, _a: &mut App) {
        if let Some(to) = self.to.take() {
            let _ = to.send(Ask::Quit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::trial;

    fn who(name: &str) -> Who {
        Who { name: name.into(), path: format!(r"C:\{name}.exe") }
    }

    #[test]
    fn tandanya_mengikuti_yang_sedang_dipakai() {
        let mut c = Calls::default();
        assert!(c.signs().is_empty());
        c.now.mic = vec![who("Discord"), who("OBS Studio")];
        assert_eq!(c.signs(), [Sign::Mic]);
        assert!(c.tip(Sign::Mic).contains("Discord, OBS Studio") && !c.tip(Sign::Mic).contains("menghidupkan"));
        c.now.muted = true;
        assert!(c.tip(Sign::Mic).contains("menghidupkan"));
        assert!(c.silent());
        (c.now.call, c.now.share, c.now.camera) = (Some(who("Discord")), Some(who("Discord")), vec![who("Discord")]);
        (c.now.muted, c.now.hushed) = (false, true);
        assert!(c.silent() && c.tip(Sign::Mic).contains("di Discord"), "dimatikan dari dalam aplikasinya");
        (c.now.hushed, c.now.mic) = (false, vec![]);
        assert!(c.silent() && c.signs().contains(&Sign::Mic), "selama panggilan, mic yang dilepas tetap terlihat mati");
        assert_eq!(c.signs(), [Sign::Share, Sign::Call, Sign::Camera, Sign::Mic]);
    }

    #[test]
    fn menghentikan_lalu_menunggu_jawabannya() {
        trial("panggilan", |a| {
            let (to, from) = std::sync::mpsc::channel();
            let heard = |a: &mut App, h: Heard, now: f64| a.with::<Calls>(|c, a| c.heard(a, Box::new(h), now));
            a.with::<Calls>(|c, _| (c.to, c.now.call, c.now.share, c.now.mic) = (Some(to), Some(who("Discord")), Some(who("Chrome")), vec![who("Discord")]));
            let sent = |from: &std::sync::mpsc::Receiver<Ask>| match from.try_recv() {
                Ok(Ask::Stop(s)) => Some(s),
                _ => None,
            };
            let press = |a: &mut App, what: &str, now: f64| a.with::<Calls>(|c, a| c.act(a, what, 0, now));
            press(a, "berhenti", 0.0);
            assert_eq!(sent(&from), Some(Stop::Share(who("Chrome"))));
            press(a, "berhenti", 10.0);
            assert!(sent(&from).is_none(), "selama menunggu, klik berikutnya diabaikan");
            heard(a, Heard::Tried(Stop::Share(who("Chrome")), true), 20.0);
            assert!(a.part::<Calls>().is_some_and(|c| !c.waits(Sign::Share)) && a.told().is_some_and(|h| !h.warn));
            press(a, "akhiri", 30.0);
            assert_eq!(sent(&from), Some(Stop::Call(who("Discord"))));
            heard(a, Heard::Tried(Stop::Call(who("Discord")), false), 40.0);
            assert!(a.told().is_some_and(|h| h.warn && h.text.contains("Discord")));
            press(a, "mic", 50.0);
            assert_eq!(sent(&from), Some(Stop::Mic(true)));
            a.with::<Calls>(|c, _| c.now.hushed = true);
            press(a, "mic", 60.0);
            assert_eq!(sent(&from), Some(Stop::Own(who("Discord"))), "yang dimatikan di aplikasinya dihidupkan di sana");
            a.with::<Calls>(|c, _| (c.now.hushed, c.now.muted) = (false, true));
            press(a, "mic", 70.0);
            assert_eq!(sent(&from), Some(Stop::Mic(false)));
            a.with::<Calls>(|c, _| (c.now.muted, c.now.mic) = (false, vec![]));
            press(a, "mic", 80.0);
            assert_eq!(sent(&from), Some(Stop::Own(who("Discord"))), "mic yang dilepas aplikasinya tidak malah dimatikan lagi");
            // Menutup paksa butuh dua klik yang berdekatan.
            press(a, "tutup", 100.0);
            press(a, "tutup", 9000.0);
            assert!(sent(&from).is_none());
            press(a, "tutup", 9500.0);
            assert_eq!(sent(&from), Some(Stop::Close(who("Discord"))));
            let version = a.part::<Status>().unwrap().version;
            let notice = |a: &App, now: f64| a.part::<Calls>().unwrap().notice(now);
            heard(a, Heard::Now(Live { mic: vec![who("Discord")], camera: vec![who("Discord")], ..Default::default() }), 9550.0);
            assert!(notice(a, 9600.0) && !notice(a, 9550.0 + NOTICE), "kamera yang baru menyala memunculkan bar yang bersembunyi");
            heard(a, Heard::Now(Live { mic: vec![who("Discord")], ..Default::default() }), 20_000.0);
            assert!(!notice(a, 20_001.0), "yang berhenti tidak");
            heard(a, Heard::Now(Live::default()), 20_100.0);
            assert!(a.part::<Calls>().unwrap().signs().is_empty() && a.part::<Status>().unwrap().version > version, "barnya ikut disusun lagi");
            press(a, "akhiri", 9700.0);
            assert!(sent(&from).is_none(), "tanpa panggilan tidak ada yang diakhiri");
        });
    }
}
