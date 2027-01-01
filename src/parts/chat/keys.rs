//! Kunci API tiap penyedia, dan bagian Pengaturan "Tanya AI".
use super::{Chat, Listing, ask, secret};
use crate::{
    FieldId,
    app::App,
    core::chat::{self, Fault, Model, PROVIDERS, translation},
    lang::{self, f, t},
    news::News,
    options::{Action, Editor, Rows},
    win::shell,
};
use std::rc::Rc;

/// Kunci yang sedang diketik, sebelum diperiksa dan disimpan.
const DRAFTS: [FieldId; 4] = [FieldId::Part("tanya.kunci0"), FieldId::Part("tanya.kunci1"), FieldId::Part("tanya.kunci2"), FieldId::Part("tanya.kunci3")];

/// Keadaan kunci yang baru dimasukkan.
#[derive(Default)]
pub enum Check {
    #[default]
    Idle,
    Busy,
    Said(String),
}

/// Hasil pemeriksaan sebuah kunci di latar belakang.
pub struct Checked {
    at: usize,
    saved: bool,
    models: Option<Vec<Model>>,
    problem: Option<String>,
}

impl Chat {
    pub(super) fn key_act(&mut self, a: &mut App, what: &str, at: usize) {
        let Some(p) = PROVIDERS.get(at) else { return };
        match what {
            "simpan-kunci" => self.save_key(a, at),
            "situs-kunci" => shell::open(p.key_page),
            "hapus-kunci" => {
                if p.id == a.set.chat_provider {
                    self.stop();
                }
                self.secrets.delete(&secret(p.id));
                self.know(at, false);
                self.lists[at] = Listing::Unknown;
            }
            _ => {}
        }
    }
    fn know(&mut self, at: usize, has: bool) {
        let mut all = self.has.get();
        all[at] = Some(has);
        self.has.set(all);
    }

    /// Memeriksa kunci ke penyedianya lalu menyimpannya. Kunci yang ditolak tidak disimpan; masalah lain, misalnya
    /// tanpa internet, tetap disimpan.
    fn save_key(&mut self, a: &mut App, at: usize) {
        let key = a.field(DRAFTS[at]).trim().to_owned();
        if matches!(self.checks[at], Check::Busy) {
            return;
        }
        if key.len() < 8 || !key.bytes().all(|b| b.is_ascii_graphic()) {
            self.checks[at] = Check::Said(t("Kunci ini tampaknya tidak lengkap."));
            return;
        }
        self.checks[at] = Check::Busy;
        let (secrets, link, server) = (self.secrets.clone(), a.link(), self.server.clone());
        std::thread::spawn(move || {
            let p = &PROVIDERS[at];
            let (models, fault) = match ask::models(p.id, &key, &server) {
                Ok(m) => (Some(m), None),
                Err(e) => (None, Some(e.fault)),
            };
            let mut problem = fault.map(|x| chat::explain(x, p.name, ""));
            let mut saved = false;
            if fault != Some(Fault::BadKey) {
                saved = secrets.write(&secret(p.id), &key);
                problem = if saved { problem.map(|why| format!("{} {why}", t("Tersimpan, tetapi belum bisa dipastikan berfungsi."))) } else { Some(t("Windows menolak menyimpan kunci ini.")) };
            }
            link.send(News::Part("tanya", Box::new(Checked { at, saved, models, problem })));
        });
    }
    pub(super) fn checked(&mut self, a: &mut App, c: Checked) {
        if !c.saved {
            self.checks[c.at] = c.problem.map_or(Check::Idle, Check::Said);
            return;
        }
        self.checks[c.at] = Check::Idle;
        a.set_field(DRAFTS[c.at], "");
        // Kunci pertama yang dimasukkan sekaligus menentukan penyedianya.
        if !self.ready(&a.set) {
            self.use_provider(a, PROVIDERS[c.at].id);
        }
        self.know(c.at, true);
        self.lists[c.at] = c.models.map_or(Listing::Unknown, Listing::Ready);
        if let Some(problem) = c.problem {
            a.say(problem, None);
        }
    }
    /// Setelah jendela Pengaturan ditutup, kunci yang batal disimpan tidak ditinggal di memori.
    pub(super) fn forget_drafts(&mut self, a: &mut App) {
        for (i, id) in DRAFTS.into_iter().enumerate() {
            if a.fields.remove(&id).is_some() || matches!(self.checks[i], Check::Said(_)) {
                if !matches!(self.checks[i], Check::Busy) {
                    self.checks[i] = Check::Idle;
                }
            }
        }
    }

    pub(super) fn key_rows(&self, a: &App, r: &mut Rows) {
        let s = &a.set;
        r.head("Tanya AI");
        r.choice("Penyedia", &PROVIDERS.each_ref().map(|p| (p.name, p.id)), s.chat_provider, |s, v| s.chat_provider = v);
        r.note("Modelnya dipilih di halaman Tanya AI: klik nama model di kiri atas.");

        r.head("API key");
        r.note("Disimpan terenkripsi di Windows Credential Manager, bukan di berkas pengaturan. Pemakaian ditagih penyedia ke akun Anda.");
        for (i, p) in PROVIDERS.iter().enumerate() {
            let button = |label: &'static str, what: &'static str| (label, Action::Part(("tanya", what, i as i64)));
            if self.has_key(p.id) {
                r.item(p.name, Editor::Said(t("Tersimpan"), vec![button("Hapus", "hapus-kunci")]));
                continue;
            }
            let (id, busy) = (DRAFTS[i], matches!(self.checks[i], Check::Busy));
            r.item(p.name, Editor::Secret { id, long: a.field(id).encode_utf16().count(), enabled: !busy, buttons: vec![button("Simpan", "simpan-kunci"), button("Buat", "situs-kunci")] });
            match &self.checks[i] {
                Check::Busy => r.tell(f("Memeriksa kunci ke {0}.", &[&p.name])),
                Check::Said(text) => r.tell(text.clone()),
                Check::Idle => {}
            }
        }

        r.head("Jawaban");
        r.item("Petunjuk tambahan untuk AI", Editor::Text { now: s.chat_instructions.clone(), set: Rc::new(|s, v| s.chat_instructions = v) });
        r.note("Contoh: jawab dengan santai, atau selalu beri contoh kode C#.");

        r.head("Terjemahan");
        let mut languages = vec![("Bahasa tampilan", "")];
        languages.extend(translation::codes().map(|c| (translation::name(c, lang::code()).unwrap_or(c), c)));
        let now = translation::codes().find(|c| *c == s.translate_to).unwrap_or("");
        r.choice("Terjemahkan ke", &languages, now, |s, v| s.translate_to = v.into());
        r.toggle("Terjemahkan sendiri saat berhenti mengetik", s.translate_live, |s, on| s.translate_live = on);
        r.note("Memakai penyedia dan model yang sama dengan Tanya AI. Bila dimatikan, tekan Enter untuk menerjemahkan.");

        r.head("Privasi");
        r.note("Pertanyaan dikirim langsung ke penyedia yang dipilih, tanpa server perantara. HanzDeck tidak menyimpan obrolan ke disk.");
        r.note("OpenAI dan Gemini diminta tidak menyimpan percakapan. Claude Opus 5.6 mewajibkan penyimpanan 30 hari di Anthropic; pilih model lain bila itu tidak sesuai untuk Anda.");
        r.note("Bila pengaman Claude menolak pertanyaan yang sebenarnya wajar, Anthropic mencoba menjawabnya dengan model pengganti.");
    }
}
