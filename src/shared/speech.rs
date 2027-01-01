//! Antrean ucapan, supaya tidak menahan pemanggilnya dan tidak saling menimpa.
use crate::win::{self, speech::speak};
use std::{
    sync::mpsc::{Sender, channel},
    time::Duration,
};

/// Membacakan teks tanpa menahan pemanggilnya. Yang menumpuk dibacakan satu per satu.
pub fn say(text: &str, language: &str) {
    say_at(text, language, 1.0);
}

/// `volume` dari 0 sampai 1.
pub fn say_at(text: &str, language: &str, volume: f64) {
    say_then(text, language, volume, Duration::ZERO, || true, || {});
}

/// Membacakan setelah menunggu `wait`, misalnya sampai nada yang sedang berbunyi selesai, selama `still` masih benar.
/// `done` dijalankan sesudahnya, juga bila tidak ada suara yang bisa dipakai.
pub fn say_then(text: &str, language: &str, volume: f64, wait: Duration, still: impl Fn() -> bool + Send + 'static, done: impl FnOnce() + Send + 'static) {
    static TO: std::sync::OnceLock<Sender<Box<dyn FnOnce() + Send>>> = std::sync::OnceLock::new();
    if cfg!(test) || text.is_empty() || volume <= 0.0 {
        return done();
    }
    let to = TO.get_or_init(|| {
        let (to, from) = channel::<Box<dyn FnOnce() + Send>>();
        std::thread::spawn(move || {
            win::com_shared();
            while let Ok(job) = from.recv() {
                job();
            }
        });
        to
    });
    let (text, language) = (text.to_owned(), language.to_owned());
    let _ = to.send(Box::new(move || {
        std::thread::sleep(wait);
        if still() {
            speak(&text, &language, volume.min(1.0), &still);
        }
        done();
    }));
}
