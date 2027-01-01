//! Terjemahan berdampingan: teks di kiri, hasilnya mengalir di kanan. Bahasa asalnya dikenali sendiri.
use super::{
    Call, Part, kit,
    chat::{
        Chat,
        ask::Flow,
        page::primary,
        rich::{self, Laid},
    },
};
use crate::{
    Act, FieldId, Page, ScrollId,
    app::App,
    core::chat::{
        self, Fault, from_right,
        translation::{self, LONGEST, Translation},
    },
    geom::{Rect, rect},
    gfx::Txt,
    lang::{self, f, t},
    news::News,
    settings::Settings,
    theme::WHITE,
    ui::Ui,
    win::window,
};
use std::{any::Any, cell::RefCell, collections::HashMap};
use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN, VK_SHIFT},
    },
    core::{s, w},
};

const BOX: FieldId = FieldId::Part("terjemah.kotak");
const RESULT: ScrollId = ScrollId::Part("terjemah.hasil");
const CHOICES: ScrollId = ScrollId::Part("terjemah.bahasa");
/// Lebar tiap sisinya, dan letak sisi kanannya.
const HALF: f32 = 306.0;
const RIGHT: f32 = 24.0 + HALF + 40.0;
/// Jeda sejak ketikan terakhir sebelum diterjemahkan sendiri.
const PAUSE: f64 = 900.0;
/// Fitur tangkapan membaca tulisan di layar, lalu menyerahkan hasilnya ke `App::translate`.
const SCAN: Call = ("tangkap", "teks", 1);

/// Nama bahasa di luar daftar pilihan, dari ICU bawaan Windows.
struct Named(String, String);

#[derive(Default)]
pub struct Translate {
    flow: Option<Flow>,
    /// Jawaban mentahnya sejauh ini.
    answer: String,
    shown: Translation,
    /// Yang tampil di kanan: terjemahannya, atau penjelasan bila gagal. Selama menunggu, yang lama tetap terbaca.
    result: String,
    /// Tujuan dan teks yang terakhir diterjemahkan, supaya tidak diulang.
    done: String,
    pause: Option<f64>,
    choosing: bool,
    /// Kapan centang di tombol salin hilang.
    copied: f64,
    names: HashMap<String, String>,
    laid: RefCell<Option<(String, f32, Laid)>>,
}

fn act(what: &'static str) -> Act {
    Act::Part("terjemah", what, 0)
}
fn target(s: &Settings) -> &str {
    if s.translate_to.is_empty() { lang::code() } else { &s.translate_to }
}
/// Tujuan bila teksnya memang sudah dalam bahasa tujuan.
fn other(to: &str) -> &'static str {
    match (to, lang::code()) {
        ("en", "en") => "id",
        ("en", shown) => shown,
        _ => "en",
    }
}
fn ready(a: &App) -> bool {
    a.part::<Chat>().is_some_and(|c| c.ready(&a.set))
}

impl Translate {
    fn called(&self, code: &str) -> String {
        translation::name(code, lang::code()).map_or_else(|| self.names.get(code).cloned().unwrap_or_else(|| code.into()), str::to_owned)
    }
    /// Mencari nama bahasa yang tidak ada di daftar pilihan; ICU dimuat sebentar saja.
    fn learn(&mut self, a: &App) {
        let Some(code) = self.shown.from.clone().filter(|c| translation::name(c, "id").is_none() && !self.names.contains_key(c)) else { return };
        self.names.insert(code.clone(), code.clone());
        let link = a.link();
        std::thread::spawn(move || {
            if let Some(name) = icu_name(&code, lang::code()) {
                link.send(News::Part("terjemah", Box::new(Named(code, name))));
            }
        });
    }

    fn run(&mut self, a: &mut App) {
        self.pause = None;
        let (text, to) = (a.field(BOX).trim().to_owned(), target(&a.set).to_owned());
        let wanted = format!("{to}{text}");
        let Some(chat) = a.part::<Chat>().filter(|c| !text.is_empty() && self.done != wanted && c.ready(&a.set)) else { return };
        self.answer.clear();
        match chat.complete(a, "terjemah", translation::prompt(&to, other(&to)), &text) {
            Ok(flow) => (self.flow, self.done) = (Some(flow), wanted),
            Err(fault) => self.fail(a, fault),
        }
        self.choosing = false;
        a.redraw();
    }
    fn fail(&mut self, a: &App, fault: Fault) {
        (self.flow, self.done, self.shown) = (None, String::new(), Translation::default());
        self.result = chat::explain(fault, chat::provider(a.set.chat_provider).name, &chat::model(&a.set).name);
    }
    fn clear(&mut self) {
        (self.flow, self.done, self.shown, self.result) = (None, String::new(), Translation::default(), String::new());
    }
    fn drain(&mut self, a: &mut App, now: f64) {
        let Some((text, end)) = self.flow.as_mut().and_then(|f| f.take(now)) else { return };
        if !text.is_empty() {
            self.answer.push_str(&text);
            self.shown = translation::read(&self.answer);
            self.result.clone_from(&self.shown.text);
            self.learn(a);
        }
        match end {
            Some(Err(failure)) => self.fail(a, failure.fault),
            Some(Ok(())) if self.answer.is_empty() => self.fail(a, Fault::Unknown),
            Some(Ok(())) => self.flow = None,
            None => {}
        }
        a.redraw();
    }

    fn paint_no_key(&self, ui: &mut Ui, r: Rect) {
        let (x, w) = (26.0, 648.0);
        let why = t("Masukkan API key di Tanya AI sekali saja. Gemini menyediakan kunci gratis.");
        let style = ui.dim(13.0).wrap().top();
        let tall = ui.g.snap(ui.g.measure(&why, style, w).1);
        let y = r.y + (r.h - 16.0 - (20.0 + 5.0 + tall + 14.0 + 31.0)) / 2.0 + 0.5;
        ui.text(&t("Terjemahan memakai AI pilihan Anda"), rect(x, y, w, 20.0), ui.strong(15.0));
        ui.text(&why, rect(x, y + 25.0, w, tall), style);
        primary(ui, x, y + 39.0 + tall, &t("Masukkan API key"), act("pengaturan"));
    }
    fn paint_choices(&self, a: &App, ui: &mut Ui, sheet: Rect) {
        let now = target(&a.set);
        ui.scroll(sheet, CHOICES, |ui, r| {
            let (left, most) = (r.x + 8.0, r.right() - 4.0);
            let (mut x, mut y) = (left, r.y + 8.0);
            for (i, code) in translation::codes().enumerate() {
                let name = self.called(code);
                if x > left && x + ui.g.width(&name, ui.strong(13.0)) + 20.0 > most {
                    (x, y) = (left, y + 31.0);
                }
                x = ui.small_chip(x, y, &name, code == now, Act::Part("terjemah", "bahasa", i as i64), true) + 4.0;
            }
            y + 35.0 - r.y
        });
    }
    fn paint_result(&self, ui: &mut Ui, sheet: Rect) {
        let text = &self.result;
        if text.is_empty() {
            return;
        }
        let w = sheet.w - 21.0 - ui.g.bar(RESULT);
        if self.laid.borrow().as_ref().is_none_or(|l| (&l.0, l.1) != (text, w)) {
            *self.laid.borrow_mut() = rich::lay(ui.g, &rich::plain(text), Txt::new(14.0, WHITE), crate::gfx::Line::Least(21.0), w, None, from_right(text)).map(|l| (text.clone(), w, l));
        }
        ui.scroll(sheet, RESULT, |ui, r| {
            let laid = self.laid.borrow();
            let Some((.., l)) = laid.as_ref() else { return 0.0 };
            l.paint(ui, r.x + 13.0, r.y + 11.0, ui.th.fg, |_| act(""));
            l.h + 21.0
        });
    }
}

impl Part for Translate {
    fn name(&self) -> &'static str {
        "terjemah"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Translate)
    }
    fn height(&self, a: &App) -> f32 {
        if ready(a) { 316.0 } else { 208.0 }
    }
    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        if !ready(a) {
            return self.paint_no_key(ui, r);
        }
        let (fg, full) = (ui.th.fg, !self.shown.text.is_empty());
        let top = rect(24.0, r.y + 2.0, HALF, 34.0);
        let from = self.shown.from.as_ref().map_or_else(|| t("Deteksi bahasa otomatis"), |c| f("{0}, dikenali otomatis", &[&self.called(c)]));
        ui.text(&from, rect(top.x + 4.0, top.y, HALF - 4.0, top.h), ui.dim(13.0));
        ui.icon_button(rect(top.right() + 3.0, top.y + 2.0, 34.0, 30.0), "\u{E8AB}", 15.0, fg, &t("Tukar bahasa"), act("tukar"), full && self.shown.from.is_some());
        let to = format!("{}  ▾", self.called(self.shown.to.as_deref().unwrap_or(target(&a.set))));
        let b = rect(RIGHT, top.y, ui.g.width(&to, ui.strong(13.0)) + 18.0, 34.0);
        ui.row(b, false, act("pilih"));
        ui.text(&to, b, ui.strong(13.0).center());

        let foot = rect(24.0, r.bottom() - 14.0 - 26.0, HALF, 26.0);
        ui.text(&format!("{} / {LONGEST}", a.field(BOX).chars().count()), rect(foot.x + 4.0, foot.y, 160.0, foot.h), ui.dim(12.0));
        if a.parts.iter().flatten().any(|p| p.name() == SCAN.0) {
            ui.icon_button(rect(foot.right() - 26.0, foot.y, 26.0, 26.0), "\u{E8D2}", 11.0, fg, &t("Ambil teks dari layar"), act("layar"), true);
        }
        let hint = if self.flow.is_some() { t("Menerjemahkan…") } else if full { chat::model(&a.set).name } else { t("Enter untuk menerjemahkan") };
        ui.text(&hint, rect(RIGHT + 4.0, foot.y, HALF - 34.0, foot.h), ui.dim(13.0));
        kit::copy(ui, rect(RIGHT + HALF - 26.0, foot.y, 26.0, 26.0), 11.0, fg, a.now() < self.copied, act("salin"), full);

        let middle = rect(24.0, top.bottom(), HALF, foot.y - 6.0 - top.bottom());
        a.paint_lines(ui, middle, BOX, &t("Ketik atau tempel teks"), 11.5, 0.0);
        let sheet = rect(RIGHT, middle.y, HALF, middle.h);
        ui.g.fill(sheet, 14.0, ui.th.wash);
        if self.choosing { self.paint_choices(a, ui, sheet) } else { self.paint_result(ui, sheet) }
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        match what {
            "terjemahkan" => self.run(a),
            "pilih" => self.choosing = !self.choosing,
            "bahasa" => {
                if let Some(code) = translation::codes().nth(n as usize) {
                    a.change(|s| s.translate_to = code.into());
                    (self.shown.to, self.choosing) = (None, false);
                    self.run(a);
                }
            }
            // Terjemahannya menjadi teks baru, dan bahasa asalnya menjadi tujuan.
            "tukar" => {
                let old = std::mem::take(&mut self.shown);
                if let Some(from) = old.from.filter(|_| !old.text.is_empty()) {
                    a.change(|s| s.translate_to = from);
                    a.set_field(BOX, &old.text);
                    self.run(a);
                }
            }
            "salin" if !self.shown.text.is_empty() => {
                if a.copy(&self.shown.text) {
                    self.copied = now + 1600.0;
                }
            }
            "layar" => a.order(SCAN),
            "pengaturan" => a.open_options(Some("Tanya AI")),
            _ => {}
        }
    }
    fn closed(&mut self, _a: &mut App, _now: f64) {
        (self.pause, self.choosing) = (None, false);
    }
    fn selected(&mut self, a: &mut App, _now: f64) {
        if ready(a) {
            a.focus_on(BOX);
        }
    }
    fn edited(&mut self, a: &mut App, _field: FieldId, now: f64) {
        self.pause = (!a.field(BOX).trim().is_empty()).then_some(now + PAUSE);
        if self.pause.is_none() {
            self.clear();
        }
    }
    fn key(&mut self, a: &mut App, _field: FieldId, key: u16, _now: f64) -> bool {
        // Esc menutup pilihan bahasa, lalu menghentikan terjemahannya.
        if key == VK_ESCAPE.0 {
            return std::mem::take(&mut self.choosing) || self.flow.take().is_some();
        }
        let enter = key == VK_RETURN.0 && !window::held(VK_SHIFT);
        if enter {
            self.run(a);
        }
        enter
    }
    fn most(&self, _field: FieldId) -> Option<usize> {
        Some(LONGEST)
    }
    fn heard(&mut self, _a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        match news.downcast::<Named>() {
            Ok(n) => {
                self.names.insert(n.0, n.1);
            }
            Err(_) => {
                if let Some(f) = &mut self.flow {
                    f.heard(now);
                }
            }
        }
    }
    fn step(&mut self, a: &mut App, now: f64) {
        if self.pause.is_some_and(|t| now >= t) {
            self.pause = None;
            if a.set.translate_live {
                self.run(a);
            }
        }
        self.drain(a, now);
    }
    fn wake(&self, _a: &App, now: f64) -> Option<f64> {
        [self.pause, self.flow.as_ref().and_then(Flow::wake), Some(self.copied).filter(|t| *t > now)].into_iter().flatten().reduce(f64::min)
    }
    fn second(&mut self, a: &mut App, _now: f64) {
        if !a.is_open(Page::Translate) {
            self.laid.take();
        }
    }
    fn quit(&mut self, _a: &mut App) {
        self.flow = None;
    }
}

impl App {
    /// Membuka halaman terjemahan dengan teks ini, misalnya hasil membaca layar.
    pub fn translate(&mut self, text: &str) {
        let now = self.now();
        self.open_page(Page::Translate, now);
        self.set_field(BOX, &text.chars().take(LONGEST).collect::<String>());
        self.order(("terjemah", "terjemahkan", 0));
    }
}

/// Nama bahasa menurut ICU bawaan Windows, sama dengan yang dipakai versi C#. Pustakanya besar, jadi dilepas lagi.
fn icu_name(code: &str, shown_in: &str) -> Option<String> {
    type Name = unsafe extern "C" fn(*const u8, *const u8, *mut u16, i32, *mut i32) -> i32;
    let (code, shown_in) = (format!("{code}\0"), format!("{shown_in}\0"));
    let mut name = [0u16; 128];
    let n = unsafe {
        let icu: HMODULE = LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let n = GetProcAddress(icu, s!("uloc_getDisplayName")).map(|p| {
            let p: Name = std::mem::transmute(p);
            let mut status = 0;
            let n = p(code.as_ptr(), shown_in.as_ptr(), name.as_mut_ptr(), name.len() as i32, &mut status);
            if status > 0 { 0 } else { n }
        });
        let _ = FreeLibrary(icu);
        n?
    };
    let name = String::from_utf16_lossy(name.get(..n as usize)?);
    let first = name.chars().next()?;
    Some(first.to_uppercase().chain(name.chars().skip(1)).collect())
}

/// Keadaan karangan untuk memotret halamannya.
#[cfg(test)]
pub const SHOTS: [(&str, Page, fn(&mut App)); 5] = {
    fn on(a: &mut App, text: &str, shown: Translation, choosing: bool) {
        a.set.chat_provider = crate::settings::ChatProvider::Claude;
        a.with_part("tanya", |p, a| {
            if let Some(c) = (p as &mut dyn Any).downcast_mut::<Chat>() {
                c.sample(a);
            }
        });
        a.set_field(BOX, text);
        a.with_part("terjemah", |p, _| {
            if let Some(x) = (p as &mut dyn Any).downcast_mut::<Translate>() {
                x.result.clone_from(&shown.text);
                (x.shown, x.choosing) = (shown, choosing);
            }
        });
    }
    const TEXT: &str = "Selamat pagi! Besok kita ketemu jam 10 di ruang Melati ya.\n\nTolong bawa catatan rapat minggu lalu.";
    fn done(from: &str, to: &str, text: &str) -> Translation {
        Translation { from: Some(from.into()), to: Some(to.into()), text: text.into() }
    }
    const ENGLISH: &str = "Good morning! Let's meet tomorrow at 10 in the Melati room.\n\nPlease bring the notes from last week's meeting.";
    [
        ("terjemah-tanpa-kunci", Page::Translate, |a| {
            on(a, "", Translation::default(), false);
            a.set.chat_provider = crate::settings::ChatProvider::Gemini;
        }),
        ("terjemah-kosong", Page::Translate, |a| on(a, "", Translation::default(), false)),
        ("terjemah-hasil", Page::Translate, |a| on(a, TEXT, done("id", "en", ENGLISH), false)),
        ("terjemah-bahasa", Page::Translate, |a| on(a, TEXT, done("id", "en", ENGLISH), true)),
        ("terjemah-arab", Page::Translate, |a| on(a, &TEXT.repeat(4), done("pl", "ar", "صباح الخير! لنلتقِ غدًا في الساعة 10 في غرفة ميلاتي.\n\nمن فضلك أحضر ملاحظات اجتماع الأسبوع الماضي."), false)),
    ]
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        parts::chat::tests::{app, claude},
        win::http::fake::{answer as reply, serve},
    };

    fn part(a: &App) -> &Translate {
        a.part::<Translate>().unwrap()
    }
    fn done(a: &mut App) {
        a.until("terjemahan", |a| part(a).flow.is_none());
    }

    #[test]
    fn diterjemahkan_ditukar_dan_diganti_bahasanya() {
        let (server, log) = serve(|n, _, s| reply(s, 200, "", &claude(["id>en\nGood morning", "en>id\nSelamat pagi", "id>ja\nおはよう"][n.min(2)])));
        let mut a = app("terjemah", server);
        a.set.translate_to = "en".into();
        a.translate("Selamat pagi");
        assert_eq!(a.page, Page::Translate);
        done(&mut a);
        assert_eq!(part(&a).shown, translation::read("id>en\nGood morning"));
        a.order(("terjemah", "terjemahkan", 0));
        assert!(part(&a).flow.is_none(), "yang sama tidak diterjemahkan dua kali");

        a.order(("terjemah", "tukar", 0));
        assert_eq!((a.set.translate_to.as_str(), a.field(BOX)), ("id", "Good morning"));
        assert_eq!((part(&a).result.as_str(), part(&a).shown.from.as_ref()), ("Good morning", None), "yang lama tetap terbaca selama menunggu");
        done(&mut a);
        assert_eq!(part(&a).shown.text, "Selamat pagi");

        a.order(("terjemah", "bahasa", 6));
        assert_eq!(a.set.translate_to, "ja");
        done(&mut a);
        assert_eq!(part(&a).shown.text, "おはよう");
        let sent: Vec<serde_json::Value> = log.lock().unwrap().iter().map(|l| serde_json::from_str(&l.1).unwrap()).collect();
        assert!(sent[0]["system"].as_str().unwrap().contains("Translate it into English") && sent[2]["system"].as_str().unwrap().contains("Translate it into Japanese"));
        assert_eq!(sent[1]["messages"][0]["content"], "Good morning");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn sendiri_setelah_berhenti_mengetik_hanya_bila_diminta() {
        let (server, log) = serve(|_, _, s| reply(s, 200, "", &claude("id>en\nYes")));
        let mut a = app("terjemah-sendiri", server);
        let typed = |a: &mut App, text: &str, now: f64| {
            a.set_field(BOX, text);
            a.with_part("terjemah", |p, a| p.edited(a, BOX, now));
        };
        let step = |a: &mut App, now: f64| a.with_part("terjemah", |p, a| p.step(a, now));
        typed(&mut a, "Ya", 0.0);
        step(&mut a, 950.0);
        assert!(part(&a).flow.is_none(), "menunggu Enter");
        a.set.translate_live = true;
        typed(&mut a, "Ya", 1000.0);
        step(&mut a, 1800.0);
        assert!(part(&a).flow.is_none(), "masih mengetik");
        step(&mut a, 1901.0);
        assert!(part(&a).flow.is_some());
        done(&mut a);
        assert_eq!(part(&a).shown.text, "Yes");
        typed(&mut a, "  ", 3000.0);
        assert!(part(&a).shown == Translation::default() && log.lock().unwrap().len() == 1, "kolom kosong mengosongkan hasilnya");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn kegagalan_dijelaskan_dan_bisa_dicoba_lagi() {
        let (server, _) = serve(|n, _, s| if n == 0 { reply(s, 402, "", "{}") } else { reply(s, 200, "", &claude("id>en\nYes")) });
        let mut a = app("terjemah-gagal", server);
        a.set_field(BOX, "Ya");
        a.order(("terjemah", "terjemahkan", 0));
        done(&mut a);
        assert_eq!(part(&a).result, "Saldo atau kuota Claude habis. Isi ulang di situsnya, lalu coba lagi.");
        a.order(("terjemah", "terjemahkan", 0));
        done(&mut a);
        assert!(part(&a).result == "Yes" && part(&a).shown.text == "Yes");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn nama_bahasa_di_luar_daftar() {
        assert_eq!((icu_name("pl", "id").as_deref(), icu_name("uk", "ru").as_deref()), (Some("Polski"), Some("Украинский")));
        assert_eq!((other("en"), other("id"), other("ja")), ("id", "en", "en"));
    }
}
