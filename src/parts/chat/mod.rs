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
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_RETURN, VK_SHIFT};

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
        self.talk.ask(&text, &chat::model(&a.set).name);
        self.answer(a, now);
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

    fn copy(&mut self, a: &App, text: &str, which: i64, now: f64) {
        shell::copy(a.hwnd(), text);
        self.copied = Some((which, now + 1600.0));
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
    Alert { warn: failed, click: Some(("app", "halaman", Page::Chat as i64)), ..Alert::new("\u{E8F2}", title, text) }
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
                a.focus_on(BOX);
            }
            "hapus-obrolan" => self.clear(),
            "pilih" => self.choose(a, !self.choosing),
            "ganti-model" => self.choose(a, true),
            "penyedia" => {
                a.set_field(FIND, "");
                self.use_provider(a, PROVIDERS[n as usize % 4].id);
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
    fn chosen(&mut self, a: &mut App, _now: f64) {
        if self.ready(&a.set) {
            a.focus_on(BOX);
        }
    }
    fn escape(&mut self, a: &mut App, _now: f64) -> bool {
        if self.choosing {
            self.choose(a, false);
            return true;
        }
        let busy = self.talk.busy();
        self.stop();
        busy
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
