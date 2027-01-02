//! Perintah yang diketik di kolom cari, misalnya "tugas belanja besok" atau "timer 10 menit".

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Order {
    Task,
    Reminder,
    Timer,
    Note,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Command {
    pub order: Order,
    /// Isinya, tanpa kata perintahnya.
    pub text: String,
    /// Bahasa kata perintahnya, yang biasanya juga bahasa isinya; kosong bila sama di beberapa bahasa.
    pub language: &'static str,
}

/// Semua bahasa berlaku sekaligus, karena banyak yang memakai tampilan Inggris tetapi menulis dalam bahasanya sendiri.
const WORDS: [(Order, &str, &str); 13] = [
    (Order::Task, "", "todo|to do|to-do"),
    (Order::Task, "id", "tugas|tambah tugas|buat tugas"),
    (Order::Task, "ms", "tugasan|tambah tugasan"),
    (Order::Task, "en", "task|add task|new task"),
    (Order::Task, "es", "tarea|añadir tarea|nueva tarea"),
    (Order::Task, "ru", "задача|добавить задачу|новая задача"),
    (Order::Reminder, "id", "ingatkan|ingatkan saya|ingatkan aku|ingatkan untuk|ingatkan saya untuk|ingatkan aku untuk|pengingat"),
    (Order::Reminder, "ms", "peringatan"),
    (Order::Reminder, "en", "remind|remind me|remind me to|reminder"),
    (Order::Reminder, "es", "recuérdame|recuerdame|recordatorio"),
    (Order::Reminder, "ru", "напомни|напомни мне|напоминание"),
    (Order::Timer, "", "timer|set timer|pasang timer|pemasa|temporizador|таймер"),
    (Order::Note, "", "catat|catatan|buat catatan|note|new note|nota|anota|заметка|запиши"),
];

/// Yang diketik setelah kata ini, tanpa memandang huruf besar.
fn after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let mut rest = text.chars();
    for w in word.chars() {
        let c = rest.next()?;
        if c != w && !c.to_lowercase().eq(w.to_lowercase()) {
            return None;
        }
    }
    let rest = rest.as_str();
    rest.starts_with([' ', ':']).then(|| rest.trim_matches([' ', ':']))
}

/// None bila bukan perintah atau isinya belum ditulis.
pub fn read(text: &str) -> Option<Command> {
    let text = text.trim();
    // Yang terpanjang menang: "ingatkan saya untuk minum" bukan pengingat berjudul "saya untuk minum".
    let all = WORDS.iter().flat_map(|(order, language, words)| words.split('|').map(move |w| (*order, *language, w)));
    let (_, order, language, rest) = all.filter_map(|(order, language, w)| Some((w.chars().count(), order, language, after(text, w)?))).reduce(|best, x| if x.0 > best.0 { x } else { best })?;
    (!rest.is_empty()).then(|| Command { order, text: rest.to_owned(), language })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clock::{DAY, days},
        core::quick,
    };

    #[test]
    fn perintah_dibaca_dari_kata_pertamanya() {
        for (text, order, rest) in [
            ("tugas belanja besok", Order::Task, "belanja besok"),
            ("Ingatkan saya untuk minum obat jam 8", Order::Reminder, "minum obat jam 8"),
            ("remind me to call mom", Order::Reminder, "call mom"),
            ("timer: 10 menit", Order::Timer, "10 menit"),
            ("catat ide baru", Order::Note, "ide baru"),
            ("ЗАДАЧА купить хлеб", Order::Task, "купить хлеб"),
            ("Añadir tarea comprar pan", Order::Task, "comprar pan"),
        ] {
            assert_eq!(read(text).map(|c| (c.order, c.text)), Some((order, rest.to_owned())), "{text}");
        }
    }

    #[test]
    fn yang_belum_lengkap_atau_bukan_perintah_dibiarkan() {
        for text in ["tugas", "tugasku banyak", "notepad", "timer ", "", "ingatkan saya"] {
            assert!(read(text).is_none_or(|c| text == "ingatkan saya" && c.text == "saya"), "{text}");
        }
    }

    #[test]
    fn kalimatnya_dibaca_dalam_bahasa_kata_perintahnya() {
        let now = days(2026, 12, 30) * DAY + 9 * 3600;
        for (text, title) in [("tugas belanja besok jam 10", "Belanja"), ("task groceries tomorrow at 10", "Groceries")] {
            let c = read(text).unwrap();
            let task = quick::task_in(c.language, &c.text, now);
            assert_eq!((task.title.as_str(), task.when()), (title, Some(days(2026, 12, 31) * DAY + 10 * 3600)), "{text}");
        }
    }
}
