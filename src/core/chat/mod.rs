//! Tanya AI: penyedianya, percakapannya, dan penjelasan bila gagal. Percakapan hanya ada di memori.
pub mod markdown;
pub mod translation;
pub mod wire;

use crate::{
    lang::{f, t},
    settings::{ChatProvider, Settings},
};

/// Satu model percakapan: kodenya di penyedia dan nama yang ditampilkan.
#[derive(Clone, PartialEq, Debug)]
pub struct Model {
    pub id: String,
    pub name: String,
}

pub struct Provider {
    pub id: ChatProvider,
    pub name: &'static str,
    /// Kode dan nama model bawaannya.
    first: (&'static str, &'static str),
    pub key_page: &'static str,
    pub billing_page: &'static str,
}

pub const PROVIDERS: [Provider; 4] = [
    Provider { id: ChatProvider::Claude, name: "Claude", first: ("claude-opus-5-6", "Claude Opus 5.6"), key_page: "https://platform.claude.com/settings/keys", billing_page: "https://platform.claude.com/settings/billing" },
    Provider { id: ChatProvider::OpenAi, name: "OpenAI", first: ("gpt-6.2-sol", "gpt-6.2-sol"), key_page: "https://platform.openai.com/api-keys", billing_page: "https://platform.openai.com/settings/organization/billing" },
    Provider { id: ChatProvider::Gemini, name: "Gemini", first: ("gemini-helium", "Gemini Helium"), key_page: "https://aistudio.google.com/apikey", billing_page: "https://aistudio.google.com/billing" },
    Provider { id: ChatProvider::OpenRouter, name: "OpenRouter", first: ("openrouter/auto", "Auto Router"), key_page: "https://openrouter.ai/settings/keys", billing_page: "https://openrouter.ai/settings/credits" },
];

pub fn provider(id: ChatProvider) -> &'static Provider {
    &PROVIDERS[id as usize]
}
/// Model pilihan pengguna untuk penyedia yang sedang dipakai, atau bawaannya.
pub fn model(s: &Settings) -> Model {
    let first = provider(s.chat_provider).first;
    s.chat_models.iter().find(|m| m.provider == s.chat_provider).map_or_else(|| Model { id: first.0.into(), name: first.1.into() }, |m| Model { id: m.id.clone(), name: m.name.clone() })
}

/// `CutOff`: jawabannya terpotong. `TooLong`: pertanyaannya yang terlalu besar.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Fault {
    BadKey,
    NoCredit,
    RateLimited,
    Overloaded,
    NoModel,
    Forbidden,
    TooLong,
    CutOff,
    Refused,
    Offline,
    Timeout,
    #[default]
    Unknown,
}

/// `detail` penjelasan dari penyedia apa adanya; tidak pernah berisi kunci API.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Failure {
    pub fault: Fault,
    pub detail: String,
}

impl From<Fault> for Failure {
    fn from(fault: Fault) -> Failure {
        Failure { fault, detail: String::new() }
    }
}

pub fn explain(fault: Fault, provider: &str, model: &str) -> String {
    match fault {
        Fault::BadKey => f("API key {0} ditolak. Periksa atau ganti kuncinya.", &[&provider]),
        Fault::NoCredit => f("Saldo atau kuota {0} habis. Isi ulang di situsnya, lalu coba lagi.", &[&provider]),
        Fault::RateLimited => f("Terlalu banyak permintaan ke {0}. Tunggu sebentar, lalu coba lagi.", &[&provider]),
        Fault::Overloaded => f("{0} sedang bermasalah atau terlalu sibuk. Coba lagi sebentar lagi.", &[&provider]),
        Fault::NoModel => f("Model {0} tidak tersedia untuk kunci ini. Pilih model lain.", &[&model]),
        Fault::Forbidden => f("Kunci {0} ini tidak punya izin untuk permintaan tersebut.", &[&provider]),
        Fault::TooLong => t("Percakapannya terlalu panjang untuk model ini. Mulai obrolan baru."),
        Fault::CutOff => t("Jawaban terpotong karena mencapai batas panjang."),
        Fault::Refused => f("{0} menolak menjawab pertanyaan ini.", &[&provider]),
        Fault::Offline => f("Tidak bisa terhubung ke {0}. Periksa koneksi internet.", &[&provider]),
        Fault::Timeout => f("{0} terlalu lama tidak menjawab.", &[&provider]),
        Fault::Unknown => t("Jawaban gagal didapat."),
    }
}

/// Petunjuk untuk AI; hanya berisi tanggal dan pengaturan yang ditulis pengguna sendiri.
pub fn system((year, month, day): (i64, i64, i64), extra: &str) -> String {
    let text = format!(
        "You answer questions in a small panel at the top of the user's screen, so be direct and brief: lead with the answer, and add detail only when it is needed or asked for.\n\
         Reply in the language the user writes in. Use simple Markdown only (short paragraphs, lists, bold, code blocks); avoid tables and headings for short answers.\n\
         Today is {year:04}-{month:02}-{day:02}."
    );
    if extra.trim().is_empty() { text } else { format!("{text}\n\nThe user's own instructions:\n{}", extra.trim()) }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Turn {
    pub by_user: bool,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum State {
    #[default]
    Waiting,
    Writing,
    Done,
    Stopped,
    Failed,
}

/// Satu pertanyaan beserta jawabannya.
#[derive(Debug, Default)]
pub struct Entry {
    /// Berbeda untuk setiap pertanyaan, juga setelah diulang.
    pub id: u64,
    pub question: String,
    /// Nama model yang menjawab.
    pub model: String,
    pub answer: String,
    pub state: State,
    pub failure: Failure,
}

impl Entry {
    pub fn busy(&self) -> bool {
        matches!(self.state, State::Waiting | State::Writing)
    }
}

/// Tanya jawab terbaru yang ikut dikirim sebagai konteks.
const REMEMBERED: usize = 30;

#[derive(Debug, Default)]
pub struct Conversation {
    pub entries: Vec<Entry>,
    asked: u64,
}

impl Conversation {
    pub fn last(&self) -> Option<&Entry> {
        self.entries.last()
    }
    pub fn busy(&self) -> bool {
        self.last().is_some_and(Entry::busy)
    }
    fn current(&mut self) -> Option<&mut Entry> {
        self.entries.last_mut().filter(|e| e.busy())
    }

    pub fn ask(&mut self, question: &str, model: &str) {
        self.asked += 1;
        self.entries.push(Entry { id: self.asked, question: question.trim().into(), model: model.into(), ..Default::default() });
    }
    /// Mengulang pertanyaan terakhir, misalnya setelah gagal atau dengan model lain.
    pub fn retry(&mut self, model: &str) -> bool {
        if self.busy() {
            return false;
        }
        let Some(last) = self.entries.pop() else { return false };
        self.ask(&last.question, model);
        true
    }
    pub fn append(&mut self, text: &str) {
        if let Some(e) = self.current().filter(|_| !text.is_empty()) {
            e.answer.push_str(text);
            e.state = State::Writing;
        }
    }
    pub fn finish(&mut self) {
        match self.current() {
            Some(e) if !e.answer.trim().is_empty() => e.state = State::Done,
            _ => self.fail(Fault::Unknown.into()),
        }
    }
    pub fn stop(&mut self) {
        if let Some(e) = self.current() {
            e.state = State::Stopped;
        }
    }
    pub fn fail(&mut self, failure: Failure) {
        if let Some(e) = self.current() {
            // Jawaban yang ditolak di tengah jalan tidak boleh dipakai.
            if failure.fault == Fault::Refused {
                e.answer.clear();
            }
            (e.state, e.failure) = (State::Failed, failure);
        }
    }
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Isi yang dikirim: hanya pertanyaan yang terjawab, lalu pertanyaan terakhir.
    pub fn turns(&self) -> Vec<Turn> {
        let Some((last, before)) = self.entries.split_last() else { return vec![] };
        let answered: Vec<&Entry> = before.iter().filter(|e| !e.answer.trim().is_empty()).collect();
        let mut turns = vec![];
        for e in &answered[answered.len().saturating_sub(REMEMBERED)..] {
            turns.push(Turn { by_user: true, text: e.question.clone() });
            turns.push(Turn { by_user: false, text: e.answer.trim_end().into() });
        }
        turns.push(Turn { by_user: true, text: last.question.clone() });
        turns
    }
}

/// Teks yang huruf pertamanya dari aksara kanan ke kiri, misalnya Arab.
pub fn from_right(text: &str) -> bool {
    text.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(by_user: bool, text: &str) -> Turn {
        Turn { by_user, text: text.into() }
    }

    #[test]
    fn hanya_pertanyaan_terjawab_yang_ikut_dikirim() {
        let mut c = Conversation::default();
        assert!(c.turns().is_empty());
        c.ask(" Satu ", "A");
        assert!(c.busy());
        c.append("Jawaban ");
        c.append("satu\n");
        c.finish();
        assert_eq!(c.last().unwrap().state, State::Done);
        c.append("terlambat");
        assert_eq!(c.last().unwrap().answer, "Jawaban satu\n");

        c.ask("Dua", "A");
        c.fail(Fault::Offline.into());
        c.ask("Tiga", "A");
        c.append("ditolak di tengah");
        c.fail(Fault::Refused.into());
        assert_eq!(c.last().unwrap().answer, "");
        assert_eq!(c.turns(), [turn(true, "Satu"), turn(false, "Jawaban satu"), turn(true, "Tiga")]);

        let before = c.last().unwrap().id;
        assert!(c.retry("B"));
        let last = c.last().unwrap();
        assert_eq!((last.question.as_str(), last.model.as_str(), c.entries.len()), ("Tiga", "B", 3));
        assert_ne!(last.id, before);
        assert!(!c.retry("C"), "masih menunggu jawaban");
        c.append("Sebagian");
        c.stop();
        assert_eq!((c.last().unwrap().state, c.last().unwrap().answer.as_str()), (State::Stopped, "Sebagian"));
        c.ask("Empat", "B");
        c.finish();
        assert_eq!(c.last().unwrap().state, State::Failed, "selesai tanpa isi berarti gagal");
        c.clear();
        assert!(c.entries.is_empty() && !c.retry("B"));
    }

    #[test]
    fn percakapan_panjang_hanya_mengirim_yang_terbaru() {
        let mut c = Conversation::default();
        for i in 0..50 {
            c.ask(&format!("t{i}"), "A");
            c.append(&format!("j{i}"));
            c.finish();
        }
        c.ask("akhir", "A");
        let turns = c.turns();
        assert_eq!(turns.len(), 61);
        assert_eq!(turns[0], turn(true, "t20"));
    }

    #[test]
    fn setiap_galat_dijelaskan_dan_petunjuknya_tanpa_data_pribadi() {
        for fault in [Fault::BadKey, Fault::NoCredit, Fault::RateLimited, Fault::Overloaded, Fault::NoModel, Fault::Forbidden, Fault::TooLong, Fault::CutOff, Fault::Refused, Fault::Offline, Fault::Timeout, Fault::Unknown] {
            let text = explain(fault, "Claude", "m");
            assert!(!text.is_empty() && !text.contains('{'), "{text}");
        }
        let text = system((2026, 12, 24), " Panggil saya Kapten ");
        assert!(text.contains("2026-12-24") && text.ends_with("Panggil saya Kapten"));
        assert!(system((2026, 1, 2), "  ").ends_with("Today is 2026-01-02."));
    }

    #[test]
    fn model_pilihan_disimpan_per_penyedia() {
        let mut s = Settings::default();
        assert_eq!(model(&s).id, "claude-opus-5-6");
        s.chat_models.push(crate::settings::ChatPick { provider: ChatProvider::Gemini, id: "gemini-x".into(), name: "X".into() });
        assert_eq!(model(&s).name, "Claude Opus 5.6");
        s.chat_provider = ChatProvider::Gemini;
        assert_eq!(model(&s).name, "X");
        for (i, p) in PROVIDERS.iter().enumerate() {
            assert_eq!(p.id as usize, i);
        }
    }

    #[test]
    fn arah_baca() {
        assert!(from_right("مرحبا") && from_right("1. שלום"));
        assert!(!from_right("Halo مرحبا") && !from_right("123"));
    }
}
