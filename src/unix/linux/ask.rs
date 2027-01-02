//! Kotak pesan dan dialog bawaan desktopnya, lewat zenity atau kdialog. Menunggu sampai dijawab.
use super::{
    bus::{self, Session},
    desktop, tools, view,
};
use crate::{
    lang::{code, t},
    win::window::{Input, Pane, next, push},
};
use std::{
    collections::HashMap,
    io::Read,
    process::Stdio,
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    time::{Duration, Instant},
};
use zbus::zvariant::Value;

#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Info,
    Warning,
}
const TITLE: &str = "KCG Notch";

/// Memberi tahu sesuatu.
pub fn tell(_owner: isize, text: &str, mark: Mark) {
    let info = mark == Mark::Info;
    let zenity = [if info { "--info" } else { "--warning" }, "--no-markup", "--width=380", &format!("--title={TITLE}"), &format!("--text={text}")].map(str::to_owned);
    let kdialog = ["--title", TITLE, if info { "--msgbox" } else { "--sorry" }, text].map(str::to_owned);
    if show(&zenity, &kdialog).is_none() {
        notify(TITLE, text);
    }
}
/// Pertanyaan ya atau tidak; benar bila disetujui.
pub fn agree(_owner: isize, text: &str) -> bool {
    let zenity = ["--question", "--no-markup", "--width=380", &format!("--title={TITLE}"), &format!("--text={text}")].map(str::to_owned);
    let kdialog = ["--title", TITLE, "--yesno", text].map(str::to_owned);
    show(&zenity, &kdialog).is_some_and(|a| a.0 == 0)
}
/// Notifikasi desktop milik KCG Notch.
pub(super) fn notify(title: &str, text: &str) {
    let hints: HashMap<&str, Value> = [("desktop-entry", Value::from("kcgnotch-rust"))].into();
    let none: Vec<&str> = vec![];
    bus::send(Session, "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify", &(TITLE, 0u32, "kcgnotch-rust", title, text, none, hints, -1i32));
}

/// Kode keluar dan isi jawaban dialognya, atau None bila tidak ada program yang bisa menampilkannya.
pub(super) fn show(zenity: &[String], kdialog: &[String]) -> Option<(i32, String)> {
    let names = if desktop::now() == desktop::Kde { ["kdialog", "zenity", "qarma", "matedialog"] } else { ["zenity", "qarma", "matedialog", "kdialog"] };
    let name = tools::first(&names)?;
    let mut c = tools::plain(name)?;
    // Tombolnya memakai bahasa KCG Notch, bukan bahasa desktopnya.
    tools::tie(c.args(if name == "kdialog" { kdialog } else { zenity }).env("LANGUAGE", code()).stdout(Stdio::piped()));
    let mut child = c.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (to, from) = channel();
    std::thread::spawn(move || {
        let mut all = vec![];
        let _ = out.read_to_end(&mut all);
        let _ = to.send(String::from_utf8_lossy(&all).into_owned());
    });
    let text = wait(&from).unwrap_or_default();
    Some((child.wait().ok().and_then(|s| s.code()).unwrap_or(1), text))
}
/// Menunggu jawaban tanpa membuat jendela KCG Notch tampak macet. Yang diklik dan diketik selama dialognya terbuka dibuang, seperti
/// jendela yang terkunci oleh dialognya di Windows.
pub(super) fn wait<T>(from: &Receiver<T>) -> Option<T> {
    // Kejadian jendela hanya milik thread utama.
    if unsafe { libc::syscall(libc::SYS_gettid) } != std::process::id() as libc::c_long {
        return from.recv().ok();
    }
    let start = Instant::now();
    loop {
        match from.recv_timeout(Duration::from_millis(40)) {
            Err(RecvTimeoutError::Timeout) => view::pump(),
            // Yang dijawab seketika tidak menampilkan apa-apa, jadi klik yang bersamaan tetap berlaku.
            done if start.elapsed() < Duration::from_millis(400) => return done.ok(),
            done => {
                view::pump();
                let all: Vec<Input> = std::iter::from_fn(next).collect();
                all.into_iter().filter(|i| !by_hand(i)).for_each(push);
                return done.ok();
            }
        }
    }
}
/// Berasal dari mouse atau papan ketik.
fn by_hand(i: &Input) -> bool {
    use Input::*;
    match i {
        Move(..) | Down(..) | Up(..) | Right(..) | Wheel(_) | Key(_) | Char(_) | Caps | Raw(..) | Hotkey(_) => true,
        Pane(p) | Layer(_, p) => !matches!(p, self::Pane::Leave | self::Pane::Paint | self::Pane::Blur | self::Pane::Moved),
        _ => false,
    }
}
/// Judul yang sudah diterjemahkan, untuk pertanyaan yang kalimatnya belum ada.
pub(super) fn question(label: &str) -> String {
    format!("{}?", t(label))
}
