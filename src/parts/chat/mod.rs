//! Tanya AI: satu percakapan yang hanya ada di memori, memakai kunci API milik pengguna.
pub mod ask;
mod keys;
pub mod page;
pub mod rich;

use super::Part;
use crate::{
    FieldId, Page, ScrollId,
    app::{Alert, App},
    clock,
    core::chat::{self, Conversation, Entry, Fault, Model, PROVIDERS, Provider, State, markdown},
    geom::Rect,
    lang::f,
    options::Rows,
    settings::{ChatPick, ChatProvider, Settings},
    ui::Ui,
    win::{http::Server, secrets::Secrets, shell, window},
};
use ask::{Flow, Request};
use keys::Check;
use rich::{Laid, Rich};
use std::{
    any::Any,
    cell::{Cell, RefCell},
    path::Path,
};
use crate::win::keys::{VK_ESCAPE, VK_RETURN, VK_SHIFT};

const BOX: FieldId = FieldId::Part("tanya.kotak");
const FIND: FieldId = FieldId::Part("tanya.cari");
/// Menampung ketikan selagi kolom pertanyaannya tersembunyi, supaya Esc tetap sampai ke sini.
const AWAY: FieldId = FieldId::Part("tanya.diam");
const LIST: ScrollId = ScrollId::Part("tanya.isi");
const MODELS: ScrollId = ScrollId::Part("tanya.model");
/// Bagian Pengaturannya.
const SECTION: &str = "Tanya AI";

/// Daftar model satu penyedia.
#[derive(Default)]
enum Listing {
    #[default]
    Unknown,
    Loading,
    Ready(Vec<Model>),
    Failed(Fault),
}

/// Hasil mengambil daftar model di latar belakang.
struct Listed(ChatProvider, Result<Vec<Model>, Fault>);

/// Satu tanya jawab yang sudah ditata, disimpan supaya tidak ditata ulang di setiap gambar.
struct Seen {
    id: u64,
    long: usize,
    question: Option<Laid>,
    answer: Rich,
}

pub struct Chat {
    secrets: Secrets,
    /// Penyedia yang kuncinya tersimpan; None berarti belum diperiksa.
    has: Cell<[Option<bool>; 4]>,
    /// Alamat server tiruan untuk menguji; None berarti alamat resmi tiap penyedia.
    server: Option<Server>,
    checks: [Check; 4],
    lists: [Listing; 4],
    talk: Conversation,
    flow: Option<Flow>,
    /// Penyedia yang sedang menjawab.
    asked: ChatProvider,
    /// Pilihan penyedia dan modelnya sedang terbuka.
    choosing: bool,
    /// Ikuti jawaban yang bertambah, kecuali pengguna sedang menggulir ke atas.
    follow: bool,
    at: f32,
    seen: RefCell<Vec<Seen>>,
    /// Tinggi kolom pertanyaannya.
    box_h: f32,
    /// Mulai menunggu, kapan denyut berikutnya digambar, dan apakah Windows mengizinkan gerakan.
    waiting: f64,
    pulse: f64,
    lively: bool,
    /// Yang baru saja disalin, dan kapan centangnya hilang.
    copied: Option<(i64, f64)>,
}

fn secret(p: ChatProvider) -> String {
    format!("ai/{p:?}")
}

impl Chat {
    pub fn new(folder: &Path) -> Chat {
        Chat {
            secrets: Secrets::of(folder),
            has: Cell::default(),
            server: None,
            checks: Default::default(),
            lists: Default::default(),
            talk: Conversation::default(),
            flow: None,
            asked: ChatProvider::Claude,
            choosing: false,
            follow: true,
            at: 0.0,
            seen: RefCell::default(),
            box_h: page::LEAST,
            waiting: 0.0,
            pulse: 0.0,
            lively: true,
            copied: None,
        }
    }

    pub fn has_key(&self, p: ChatProvider) -> bool {
        let mut all = self.has.get();
        let has = *all[p as usize].get_or_insert_with(|| self.secrets.read(&secret(p)).is_some());
        self.has.set(all);
        has
    }
    /// Penyedia yang dipilih sudah punya kunci, jadi bisa ditanya.
    pub fn ready(&self, s: &Settings) -> bool {
        self.has_key(s.chat_provider)
    }

    fn use_provider(&mut self, a: &mut App, p: ChatProvider) {
        if a.set.chat_provider != p {
            a.change(|s| s.chat_provider = p);
        }
    }
    fn use_model(&mut self, a: &mut App, m: Model) {
        a.change(|s| {
            let provider = s.chat_provider;
            s.chat_models.retain(|x| x.provider != provider);
            s.chat_models.push(ChatPick { provider, id: m.id, name: m.name });
        });
    }

    /// Mengirim satu permintaan untuk fitur `to`; galat berarti kuncinya tidak ada.
    fn send(&self, a: &App, to: &'static str, system: String, turns: Vec<chat::Turn>) -> Result<Flow, Fault> {
        let provider = a.set.chat_provider;
        let key = self.secrets.read(&secret(provider)).ok_or(Fault::BadKey)?;
        Ok(Flow::start(to, a.link(), self.server.clone(), Request { provider, key, model: chat::model(&a.set).id, system, turns }))
    }
    /// Satu permintaan di luar percakapan, misalnya terjemahan. Jawabannya datang sebagai kabar untuk fitur `to`.
    pub fn complete(&self, a: &App, to: &'static str, system: String, text: &str) -> Result<Flow, Fault> {
        self.send(a, to, system, vec![chat::Turn { by_user: true, text: text.into() }])
    }

    fn answer(&mut self, a: &mut App, now: f64) {
        (self.waiting, self.follow, self.lively, self.asked) = (now, true, window::lively(), a.set.chat_provider);
        let today = clock::date(clock::day_of(clock::local()));
        match self.send(a, "tanya", chat::system(today, &a.set.chat_instructions), self.talk.turns()) {
            Ok(flow) => self.flow = Some(flow),
            Err(fault) => self.talk.fail(fault.into()),
        }
        a.redraw();
    }
    fn submit_box(&mut self, a: &mut App, now: f64) {
        let text = a.field(BOX).to_owned();
        if text.trim().is_empty() || self.talk.busy() || !self.ready(&a.set) {
            return;
        }
        a.set_field(BOX, "");
        self.fit(a);
        self.ask(a, &text, now);
    }
    fn ask(&mut self, a: &mut App, question: &str, now: f64) {
        if !question.trim().is_empty() && !self.talk.busy() && self.ready(&a.set) {
            self.talk.ask(question, &chat::model(&a.set).name);
            self.answer(a, now);
        }
    }
    fn stop(&mut self) {
        self.talk.stop();
        self.flow = None;
    }
    fn clear(&mut self) {
        self.stop();
        self.talk.clear();
    }

    /// Mengambil potongan jawaban yang baru datang.
    fn drain(&mut self, a: &mut App, now: f64) {
        let Some((text, end)) = self.flow.as_mut().and_then(|f| f.take(now)) else { return };
        self.talk.append(&text);
        a.redraw();
        let Some(end) = end else { return };
        self.flow = None;
        match end {
            Ok(()) => self.talk.finish(),
            Err(failure) => self.talk.fail(failure),
        }
        // Halamannya sedang dilihat, jadi jawabannya tidak perlu diumumkan.
        if !a.is_open(Page::Chat)
            && let Some(e) = self.talk.last()
        {
            let alert = announcement(e, chat::provider(self.asked));
            a.announce(alert, now);
        }
    }

    /// Membuka atau menutup pilihan penyedia dan model.
    fn choose(&mut self, a: &mut App, open: bool) {
        self.choosing = open;
        a.set_field(FIND, "");
        a.scroll_to(MODELS, 0.0);
        if open {
            self.list_models(a);
            if a.focus == Some(BOX) {
                a.focus = Some(AWAY);
            }
        } else if self.ready(&a.set) {
            a.focus_on(BOX);
        }
    }
    fn list_models(&mut self, a: &App) {
        let p = a.set.chat_provider;
        if matches!(self.lists[p as usize], Listing::Ready(_) | Listing::Loading) {
            return;
        }
        let Some(key) = self.secrets.read(&secret(p)) else { return };
        self.lists[p as usize] = Listing::Loading;
        let (link, server) = (a.link(), self.server.clone());
        std::thread::spawn(move || link.send(crate::news::News::Part("tanya", Box::new(Listed(p, ask::models(p, &key, &server).map_err(|f| f.fault))))));
    }
    /// Model yang cocok dengan pencariannya; yang sedang dipakai paling atas.
    fn found(&self, a: &App) -> Vec<Model> {
        let Listing::Ready(all) = &self.lists[a.set.chat_provider as usize] else { return vec![] };
        let (now, find) = (chat::model(&a.set), a.field(FIND).trim().to_lowercase());
        std::iter::once(&now).chain(all.iter().filter(|m| m.id != now.id)).filter(|m| m.name.to_lowercase().contains(&find) || m.id.to_lowercase().contains(&find)).cloned().collect()
    }
    /// Daftarnya cukup panjang untuk dicari.
    fn long_list(&self, a: &App) -> bool {
        let now = chat::model(&a.set).id;
        self.ready(&a.set) && matches!(&self.lists[a.set.chat_provider as usize], Listing::Ready(all) if all.iter().filter(|m| m.id != now).count() >= 12)
    }

    /// Esc menutup pilihan modelnya, atau menghentikan jawabannya; salah bila tidak ada yang perlu dihentikan.
    fn escape(&mut self, a: &mut App) -> bool {
        if self.choosing {
            self.choose(a, false);
            return true;
        }
        let busy = self.talk.busy();
        self.stop();
        busy
    }

    fn copy(&mut self, a: &mut App, text: &str, which: i64, now: f64) {
        if a.copy(text) {
            self.copied = Some((which, now + 1600.0));
        }
    }
}

impl App {
    /// Membuka halamannya lalu langsung bertanya, misalnya dari hasil pencarian.
    pub fn ask(&mut self, question: &str) {
        let now = self.now();
        self.open_page(Page::Chat, now);
        self.with_part("tanya", |p, a| {
            if let Some(c) = (p as &mut dyn Any).downcast_mut::<Chat>() {
                c.ask(a, question, now);
            }
        });
    }
}

/// Peringatan saat jawabannya selesai selagi halamannya tidak dilihat.
fn announcement(e: &Entry, p: &Provider) -> Alert {
    let failed = e.state == State::Failed && e.answer.is_empty();
    let (title, text) = if failed {
        (f("{0} gagal menjawab", &[&p.name]), chat::explain(e.failure.fault, p.name, &e.model))
    } else {
        let first = markdown::parse(&e.answer).into_iter().next().map_or(String::new(), |b| markdown::inline(&b.text).into_iter().map(|s| s.text).collect());
        (f("{0} sudah menjawab", &[&p.name]), first.replace('\n', " "))
    };
    Alert { warn: failed, logged: false, click: Some(("app", "halaman", Page::Chat as i64)), ..Alert::new("\u{E8F2}", title, text) }
}

impl Part for Chat {
    fn name(&self) -> &'static str {
        "tanya"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Chat)
    }
    fn height(&self, a: &App) -> f32 {
        self.page_height(a)
    }
    fn spare(&self, a: &App) -> f32 {
        if self.choosing || self.ready(&a.set) { 10.0 } else { 0.0 }
    }
    fn paint(&self, a: &App, ui: &mut Ui, r: Rect) {
        self.paint_page(a, ui, r);
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let entry = |c: &Chat, i: i64| c.talk.entries.get(i as usize).map(|e| e.answer.clone());
        match what {
            "kirim" if self.talk.busy() => self.stop(),
            "kirim" => self.submit_box(a, now),
            "baru" => {
                self.clear();
                if self.ready(&a.set) {
                    a.focus_on(BOX);
                }
            }
            "hapus-obrolan" => self.clear(),
            "pilih" => self.choose(a, !self.choosing),
            "ganti-model" => self.choose(a, true),
            "penyedia" => {
                let p = PROVIDERS[n as usize % 4].id;
                if p != a.set.chat_provider {
                    a.set_field(FIND, "");
                    a.scroll_to(MODELS, 0.0);
                    self.use_provider(a, p);
                }
            }
            "model" => {
                if let Some(m) = self.found(a).into_iter().nth(n as usize) {
                    self.use_model(a, m);
                    self.choose(a, false);
                }
            }
            "ulang" => {
                if self.ready(&a.set) && self.talk.retry(&chat::model(&a.set).name) {
                    self.answer(a, now);
                }
            }
            "salin" => {
                if let Some(text) = entry(self, n) {
                    self.copy(a, &text, n, now);
                }
            }
            "salin-kode" => {
                let text = self.seen.borrow().get((n / 1000) as usize).and_then(|s| s.answer.code((n % 1000) as usize).map(str::to_owned));
                if let Some(text) = text {
                    self.copy(a, &text, -1 - n, now);
                }
            }
            "tautan" => {
                let to = self.seen.borrow().get((n / 1_000_000) as usize).and_then(|s| s.answer.link((n / 1000 % 1000) as usize, (n % 1000) as usize).map(str::to_owned));
                if let Some(to) = to {
                    shell::open(&to);
                }
            }
            "gagasan" => {
                if let Some(text) = page::last_copied(a) {
                    // Diperlihatkan dulu; baru terkirim saat pengguna menekan Enter.
                    let idea = crate::lang::t(page::IDEAS[n as usize % 4]);
                    a.set_field(BOX, &format!("{idea}:\n\n{text}"));
                    self.fit(a);
                    a.focus_on(BOX);
                }
            }
            "pengaturan" => a.open_options(Some(SECTION)),
            "buat-kunci" => shell::open(chat::provider(a.set.chat_provider).key_page),
            "tagihan" => shell::open(chat::provider(a.set.chat_provider).billing_page),
            _ => self.key_act(a, what, n as usize),
        }
    }
    fn opened(&mut self, a: &mut App, _now: f64) {
        self.fit(a);
        a.scroll_to(LIST, self.at);
    }
    fn closed(&mut self, _a: &mut App, _now: f64) {
        self.choosing = false;
    }
    fn selected(&mut self, a: &mut App, _now: f64) {
        if self.ready(&a.set) {
            a.focus_on(BOX);
        }
    }
    fn edited(&mut self, a: &mut App, field: FieldId, _now: f64) {
        match field {
            BOX => self.fit(a),
            FIND => a.scroll_to(MODELS, 0.0),
            _ => a.set_field(AWAY, ""),
        }
    }
    fn key(&mut self, a: &mut App, field: FieldId, key: u16, now: f64) -> bool {
        match field {
            _ if key == VK_ESCAPE.0 => self.escape(a),
            BOX if key == VK_RETURN.0 && !window::held(VK_SHIFT) => {
                self.submit_box(a, now);
                true
            }
            BOX | FIND => false,
            _ => true,
        }
    }
    fn most(&self, field: FieldId) -> Option<usize> {
        (field == BOX).then_some(100_000)
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        let news = match news.downcast::<Listed>() {
            Ok(l) => {
                let Listed(p, got) = *l;
                self.lists[p as usize] = got.map_or_else(Listing::Failed, Listing::Ready);
                return;
            }
            Err(n) => n,
        };
        match news.downcast::<keys::Checked>() {
            Ok(c) => self.checked(a, *c),
            Err(_) => {
                if let Some(f) = &mut self.flow {
                    f.heard(now);
                }
            }
        }
    }
    fn step(&mut self, a: &mut App, now: f64) {
        self.drain(a, now);
        if self.copied.is_some_and(|c| now >= c.1) {
            self.copied = None;
            a.redraw();
        }
        if a.is_open(Page::Chat) && !self.choosing {
            if self.thinking() && now >= self.pulse {
                self.pulse = now + 50.0;
                a.redraw();
            }
            self.scroll(a);
        }
    }
    fn wake(&self, a: &App, now: f64) -> Option<f64> {
        let pulse = (self.thinking() && a.is_open(Page::Chat)).then_some(self.pulse.max(now));
        [self.flow.as_ref().and_then(Flow::wake), self.copied.map(|c| c.1), pulse].into_iter().flatten().reduce(f64::min)
    }
    fn second(&mut self, a: &mut App, _now: f64) {
        // Tatanan teksnya dilepas selagi tidak terlihat, dan kunci yang batal disimpan tidak ditinggal di memori.
        if !a.is_open(Page::Chat) {
            self.seen.take();
        }
        if a.options.is_none() {
            self.forget_drafts(a);
        }
        // Gantungan kunci di Linux bisa baru dibuka belakangan, jadi jawaban "tidak ada" ditanyakan lagi.
        if cfg!(target_os = "linux") {
            self.has.set(self.has.get().map(|h| h.filter(|has| *has)));
        }
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, _now: f64) {
        if before.chat_provider != a.set.chat_provider && self.choosing {
            self.list_models(a);
        }
    }
    fn quit(&mut self, _a: &mut App) {
        self.flow = None;
    }
    fn sections(&self) -> &'static [&'static str] {
        &[SECTION]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        self.key_rows(a, r);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::win::http::fake::{Seen as Log, answer as reply, chunk, flow, serve};
    use std::{net::TcpStream, thread::sleep, time::Duration};

    pub const KEY: &str = "kunci-uji-123";

    /// Aplikasi uji yang penyedianya server tiruan di komputer ini, dengan kunci Claude karangan.
    pub fn app(name: &str, server: Server) -> App {
        let mut a = App::trial(name);
        let c = a.part_mut::<Chat>().unwrap();
        assert!(c.secrets.write("ai/Claude", KEY));
        c.server = Some(server);
        a
    }
    pub fn claude(text: &str) -> String {
        format!("data: {}\n\n", serde_json::json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": text } }))
    }
    fn on<T>(a: &mut App, f: impl FnOnce(&mut Chat, &mut App) -> T) -> T {
        let mut out = None;
        a.with_part("tanya", |p, a| out = (p as &mut dyn Any).downcast_mut::<Chat>().map(|p| f(p, a)));
        out.unwrap()
    }
    fn chat(a: &App) -> &Chat {
        a.part::<Chat>().unwrap()
    }
    fn bodies(log: &Log) -> Vec<serde_json::Value> {
        log.lock().unwrap().iter().map(|l| serde_json::from_str(&l.1).unwrap_or_default()).collect()
    }

    #[test]
    fn pertanyaan_dijawab_lalu_diumumkan() {
        let (server, log) = serve(|_, _, s: &mut TcpStream| {
            flow(s);
            for part in ["Kabar **baik**\n", "\n- satu"] {
                chunk(s, &claude(part));
                sleep(Duration::from_millis(30));
            }
            chunk(s, "");
        });
        let mut a = app("tanya", server);
        a.set.chat_instructions = "Panggil saya Kapten".into();
        a.set_field(BOX, "  Apa\nkabar? ");
        a.order(("tanya", "kirim", 0));
        assert!(a.field(BOX).is_empty() && chat(&a).talk.busy());
        a.until("jawaban pertama", |a| !chat(a).talk.busy());
        let e = chat(&a).talk.last().unwrap();
        assert_eq!((e.question.as_str(), e.answer.as_str(), e.state, e.model.as_str()), ("Apa\nkabar?", "Kabar **baik**\n\n- satu", State::Done, "Claude Opus 5.6"));
        let alert = a.alert.take().unwrap();
        assert_eq!((alert.title.as_str(), alert.text.as_str(), alert.warn), ("Claude sudah menjawab", "Kabar baik", false));
        assert_eq!(alert.click, Some(("app", "halaman", Page::Chat as i64)));

        // Pertanyaan berikutnya membawa percakapan sebelumnya, dan jawaban ulang menggantikan yang terakhir.
        a.set_field(BOX, "Lagi");
        a.order(("tanya", "kirim", 0));
        a.until("jawaban kedua", |a| !chat(a).talk.busy());
        a.order(("tanya", "ulang", 0));
        a.until("jawaban ulang", |a| !chat(a).talk.busy());
        assert_eq!(chat(&a).talk.entries.len(), 2);
        let sent = bodies(&log);
        assert_eq!(sent.iter().map(|b| b["messages"].as_array().unwrap().len()).collect::<Vec<_>>(), [1, 3, 3]);
        assert!(sent[0]["system"].as_str().unwrap().ends_with("Panggil saya Kapten") && sent[0]["model"] == "claude-opus-5-6");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn berhenti_dan_gagal() {
        let (server, _) = serve(|n, _, s: &mut TcpStream| match n {
            0 => {
                flow(s);
                chunk(s, &claude("Mulai"));
                sleep(Duration::from_millis(600));
            }
            _ => reply(s, 403, "", r#"{"type":"error","error":{"type":"permission_error","message":"tidak boleh"}}"#),
        });
        let mut a = app("tanya-henti", server);
        on(&mut a, |c, a| {
            c.talk.ask("Satu", "A");
            c.answer(a, 0.0);
        });
        a.until("potongan pertama", |a| !chat(a).talk.last().unwrap().answer.is_empty());
        assert!(on(&mut a, |c, a| c.key(a, BOX, VK_ESCAPE.0, 0.0)), "Esc menghentikan jawabannya");
        assert!(!on(&mut a, |c, a| c.key(a, BOX, VK_ESCAPE.0, 0.0)), "lalu dipakai untuk hal lain");
        let e = chat(&a).talk.last().unwrap();
        assert_eq!((e.answer.as_str(), e.state), ("Mulai", State::Stopped));
        assert!(a.alert.is_none(), "yang dihentikan sendiri tidak diumumkan");

        a.order(("tanya", "ulang", 0));
        a.until("galatnya", |a| !chat(a).talk.busy());
        let e = chat(&a).talk.last().unwrap();
        assert_eq!((e.state, e.failure.fault, e.failure.detail.as_str()), (State::Failed, Fault::Forbidden, "tidak boleh"));
        assert_eq!(a.alert.as_ref().map(|x| (x.title.as_str(), x.warn)), Some(("Claude gagal menjawab", true)));

        // Tanpa kunci, tidak ada yang dikirim.
        a.order(("tanya", "hapus-kunci", 0));
        a.set_field(BOX, "Dua");
        a.order(("tanya", "kirim", 0));
        assert!(!chat(&a).ready(&a.set) && chat(&a).talk.entries.len() == 1 && a.field(BOX) == "Dua");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn bertanya_dari_halaman_lain() {
        let (server, log) = serve(|_, _, s: &mut TcpStream| reply(s, 200, "", &claude("Jakarta")));
        let mut a = app("tanya-cari", server);
        a.set_field(BOX, "belum selesai diketik");
        a.ask("ibu kota indonesia");
        assert!(a.is_open(Page::Chat) && chat(&a).talk.busy());
        a.ask("yang kedua");
        a.until("jawabannya", |a| !chat(a).talk.busy());
        assert_eq!((chat(&a).talk.entries.len(), chat(&a).talk.last().unwrap().answer.as_str()), (1, "Jakarta"));
        assert_eq!((log.lock().unwrap().len(), a.field(BOX)), (1, "belum selesai diketik"));
        assert!(a.alert.is_none(), "halamannya sedang dilihat");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn memilih_penyedia_dan_model() {
        let (server, _) = serve(|_, _, s: &mut TcpStream| {
            let all: Vec<_> = (0..20).map(|i| serde_json::json!({ "id": format!("model-{i}"), "display_name": format!("Model {i}") })).collect();
            reply(s, 200, "", &serde_json::json!({ "data": all, "has_more": false }).to_string());
        });
        let mut a = app("tanya-model", server);
        a.focus = Some(BOX);
        a.order(("tanya", "pilih", 0));
        assert!(chat(&a).choosing && a.focus == Some(AWAY), "ketikan tidak masuk ke kolom yang tersembunyi");
        a.until("daftar model", |a| matches!(chat(a).lists[0], Listing::Ready(_)));
        let c = chat(&a);
        assert!(c.long_list(&a) && c.height(&a) == 424.0);
        assert_eq!((c.found(&a).len(), c.found(&a)[0].id.as_str()), (21, "claude-opus-5-6"), "yang dipakai paling atas");
        a.set_field(FIND, "MODEL 1");
        assert_eq!(chat(&a).found(&a).len(), 11);
        a.order(("tanya", "model", 2));
        assert!(!chat(&a).choosing && a.focus == Some(BOX) && a.field(FIND).is_empty());
        assert_eq!(chat::model(&a.set).name, "Model 11");
        a.order(("tanya", "pilih", 0));
        a.order(("tanya", "penyedia", 2));
        assert_eq!((a.set.chat_provider, chat::model(&a.set).id.as_str()), (ChatProvider::Gemini, "gemini-helium"));
        assert!(!chat(&a).ready(&a.set) && chat(&a).height(&a) < 260.0);
        a.order(("tanya", "penyedia", 0));
        assert_eq!(chat::model(&a.set).name, "Model 11", "pilihannya diingat per penyedia");
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn mengikuti_jawaban_kecuali_sedang_digulir() {
        let mut a = App::trial("tanya-gulir");
        on(&mut a, |c, a| {
            c.sample(a);
            c.ask_sample();
            c.talk.append(&"Satu paragraf.\n\n".repeat(30));
            c.scroll(a);
            let end = a.scrolled_to(LIST);
            assert!(end > 300.0);
            c.talk.append(&"Satu paragraf lagi.\n\n".repeat(5));
            c.scroll(a);
            assert!(a.scrolled_to(LIST) > end + 100.0, "ikut turun");
            a.scroll_to(LIST, 50.0);
            c.talk.append(&"Dan lagi.\n\n".repeat(5));
            c.scroll(a);
            assert_eq!(a.scrolled_to(LIST), 50.0, "pengguna sedang membaca yang di atas");
            a.scroll_to(LIST, 1e6);
            c.scroll(a);
            assert!(c.follow && a.scrolled_to(LIST) < 1e5);
        });
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn teks_yang_disalin_diperlihatkan_sebelum_dikirim() {
        let long = "kata ".repeat(100);
        assert_eq!(page::preview("  satu\n\tdua  "), "satu dua");
        assert!(page::preview(&long).chars().count() == 161 && page::preview(&long).ends_with('…'));
    }
}
