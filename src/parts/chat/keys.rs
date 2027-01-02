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
            // Selalu diikuti satu kabar walau kosong, supaya nomor baris di bawahnya tidak berubah selagi diketik.
            if self.has_key(p.id) {
                r.item(p.name, Editor::Said(t("Tersimpan"), vec![button("Hapus", "hapus-kunci")]));
                r.reply(String::new());
                continue;
            }
            let (id, busy) = (DRAFTS[i], matches!(self.checks[i], Check::Busy));
            let item = r.item(p.name, Editor::Secret { id, long: a.field(id).encode_utf16().count(), enabled: !busy, buttons: vec![button("Simpan", "simpan-kunci"), button("Buat", "situs-kunci")] });
            item.tips = vec![(1, p.key_page.into())];
            r.reply(match &self.checks[i] {
                Check::Busy => f("Memeriksa kunci ke {0}.", &[&p.name]),
                Check::Said(text) => text.clone(),
                Check::Idle => String::new(),
            });
        }

        r.head("Jawaban");
        r.item("Petunjuk tambahan untuk AI", Editor::Text { now: s.chat_instructions.clone(), set: Rc::new(|s, v| s.chat_instructions = v) });
        r.note("Contoh: jawab dengan santai, atau selalu beri contoh kode C#.");

        r.head("Terjemahan");
        let mut languages = vec![("Bahasa tampilan", String::new())];
        languages.extend(translation::codes().map(|c| (translation::name(c, lang::code()).unwrap_or(c), c.to_owned())));
        r.choice("Terjemahkan ke", &languages, s.translate_to.clone(), |s, v| s.translate_to = v);
        r.toggle("Terjemahkan sendiri saat berhenti mengetik", s.translate_live, |s, on| s.translate_live = on);
        r.note("Memakai penyedia dan model yang sama dengan Tanya AI. Bila dimatikan, tekan Enter untuk menerjemahkan.");

        r.head("Privasi");
        r.note("Pertanyaan dikirim langsung ke penyedia yang dipilih, tanpa server perantara. KCG Notch tidak menyimpan obrolan ke disk.");
        r.note("OpenAI dan Gemini diminta tidak menyimpan percakapan. Claude Opus 5.6 mewajibkan penyimpanan 30 hari di Anthropic; pilih model lain bila itu tidak sesuai untuk Anda.");
        r.note("Bila pengaman Claude menolak pertanyaan yang sebenarnya wajar, Anthropic mencoba menjawabnya dengan model pengganti.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        settings::ChatProvider,
        win::http::{Server, fake::{answer as reply, serve}},
    };

    const KEY: &str = "kunci-uji-baru";

    /// Mengetik kunci untuk penyedia ini, menekan Simpan, lalu menunggu hasilnya.
    fn save(server: Server, at: usize, key: &str) -> App {
        let mut a = App::trial(&format!("kunci-{at}-{}", server.port));
        a.part_mut::<Chat>().unwrap().server = Some(server);
        a.set_field(DRAFTS[at], key);
        a.order(("tanya", "simpan-kunci", at as i64));
        a.until("pemeriksaan kunci", |a| !matches!(a.part::<Chat>().unwrap().checks[at], Check::Busy));
        a
    }
    fn said(a: &App, at: usize) -> String {
        if let Check::Said(text) = &a.part::<Chat>().unwrap().checks[at] { text.clone() } else { String::new() }
    }

    #[test]
    fn kunci_yang_sah_disimpan_dan_menentukan_penyedianya() {
        let (server, seen) = serve(|_, _, s| reply(s, 200, "", r#"{"models":[{"name":"models/gemini-helium","displayName":"Gemini Helium"}]}"#));
        let mut a = save(server, 2, &format!(" {KEY} "));
        let c = a.part::<Chat>().unwrap();
        assert!(c.has_key(ChatProvider::Gemini) && c.ready(&a.set) && a.set.chat_provider == ChatProvider::Gemini);
        assert_eq!(c.secrets.read("ai/Gemini").as_deref(), Some(KEY));
        assert!(matches!(&c.lists[2], Listing::Ready(m) if m.len() == 1) && a.field(DRAFTS[2]).is_empty());
        assert!(seen.lock().unwrap()[0].0.contains(&format!("x-goog-api-key: {KEY}")));
        assert!(!serde_json::to_string(&a.set).unwrap().contains(KEY), "tidak pernah masuk setelan");
        a.order(("tanya", "hapus-kunci", 2));
        let c = a.part::<Chat>().unwrap();
        assert!(!c.has_key(ChatProvider::Gemini) && c.secrets.read("ai/Gemini").is_none());
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn kunci_yang_ditolak_tidak_disimpan() {
        let (server, _) = serve(|_, _, s| reply(s, 401, "", r#"{"error":{"message":"x","code":"invalid_api_key"}}"#));
        let a = save(server, 1, KEY);
        let c = a.part::<Chat>().unwrap();
        assert!(!c.has_key(ChatProvider::OpenAi) && c.secrets.read("ai/OpenAi").is_none());
        assert_eq!(said(&a, 1), "API key OpenAI ditolak. Periksa atau ganti kuncinya.");
        assert_eq!(a.field(DRAFTS[1]), KEY, "bisa diperbaiki tanpa mengetik ulang");
        let _ = std::fs::remove_dir_all(a.folder());

        for bad in ["pendek", "ada spasi di tengah", "kunci-é-aneh"] {
            let (server, seen) = serve(|_, _, s| reply(s, 200, "", "{}"));
            let a = save(server, 0, bad);
            assert_eq!(said(&a, 0), "Kunci ini tampaknya tidak lengkap.");
            assert!(seen.lock().unwrap().is_empty(), "tidak dikirim ke mana pun");
            let _ = std::fs::remove_dir_all(a.folder());
        }
    }

    #[test]
    fn kunci_tetap_disimpan_bila_penyedianya_tidak_terjangkau() {
        let (server, _) = serve(|_, _, s| reply(s, 503, "", "sibuk"));
        let a = save(server, 3, KEY);
        assert!(a.part::<Chat>().unwrap().has_key(ChatProvider::OpenRouter) && said(&a, 3).is_empty());
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn kunci_yang_batal_disimpan_dilupakan() {
        let mut a = App::trial("kunci-batal");
        a.set_field(DRAFTS[0], KEY);
        a.each_part(|p, a| p.second(a, 0.0));
        assert!(a.field(DRAFTS[0]).is_empty());
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
