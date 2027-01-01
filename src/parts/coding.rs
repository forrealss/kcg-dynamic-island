//! AI coding: status sesi Claude Code, yang dikirim hook-nya ke komputer ini saja. settings.json milik Claude Code hanya
//! diubah setelah pengguna menekan tombolnya dan menyetujuinya, dan selalu dicadangkan dulu.
use super::Part;
use crate::{
    Act, Page, ScrollId,
    app::App,
    clock::{self, unix_ms},
    core::{
        coding::{self, Event, Session, Sessions, State},
        hooks,
    },
    geom::{Rect, rect},
    lang::{f, t},
    news::News,
    options::{Action, Editor, Rows},
    settings::Settings,
    theme::{BLUE, Color, ORANGE, RED, rgb},
    ui::Ui,
};
use std::{
    any::Any,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::HWND,
        Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
        Storage::FileSystem::{REPLACE_FILE_FLAGS, ReplaceFileW},
        System::SystemInformation::GetSystemDirectoryW,
        UI::WindowsAndMessaging::*,
    },
    core::{HSTRING, w},
};

const LIST: ScrollId = ScrollId::Part("aicoding.sesi");
const SECTION: &str = "AI coding";
/// Lama sesi yang selesai masih tampil di notch tertutup, dan lama notch mengintip.
const FINISHED: i64 = 10_000;
const PEEK: f64 = 5000.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Connection {
    Off,
    On,
    PortBusy,
}

pub struct Coding {
    /// Berkas berisi token yang dikirim hook.
    header: PathBuf,
    /// settings.json milik Claude Code.
    file: PathBuf,
    sessions: Sessions,
    installed: bool,
    port_busy: bool,
    listening: bool,
    /// Pertanyaan atau kabarnya sedang tampil.
    asking: bool,
}

/// Pengaturan Claude Code baru saja diubah, atau percakapannya dengan pengguna selesai.
enum Asked {
    Changed,
    Over,
}

fn claude_settings() -> PathBuf {
    let folder = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
    folder.unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude")).join("settings.json")
}

fn color(s: State) -> Color {
    match s {
        State::Working => BLUE,
        State::NeedsPermission | State::NeedsReply => ORANGE,
        State::Done => rgb(0x34C759),
        State::Failed => RED,
        State::Ready | State::Stopped => rgb(0x8E8E93),
    }
}

impl Coding {
    pub fn new(folder: &Path) -> Coding {
        // Saat menguji, berkas milik pengguna tidak pernah dibaca maupun ditulis.
        let file = if cfg!(test) { folder.join("claude").join("settings.json") } else { claude_settings() };
        let mut c = Coding { header: folder.join("hook-token.txt"), file, sessions: Sessions::default(), installed: false, port_busy: false, listening: false, asking: false };
        c.check();
        c
    }
    fn check(&mut self) {
        self.installed = std::fs::read_to_string(&self.file).is_ok_and(|text| hooks::installed(&text));
    }
    pub fn connection(&self) -> Connection {
        match (self.installed, self.port_busy) {
            (false, _) => Connection::Off,
            (true, true) => Connection::PortBusy,
            (true, false) => Connection::On,
        }
    }
    /// Mulai menerima kejadian; hanya dijalankan bila hook-nya memang terpasang.
    fn listen(&mut self, a: &App) {
        if !self.installed || self.listening {
            return;
        }
        let Ok(token) = token(&self.header) else { return };
        match TcpListener::bind(("127.0.0.1", hooks::PORT)) {
            Ok(l) => {
                (self.listening, self.port_busy) = (true, false);
                let link = a.link();
                serve(l, token, move |e| link.send(News::Part("aicoding", Box::new(e))));
            }
            Err(_) => self.port_busy = true,
        }
    }

    /// Menanyai pengguna, lalu memasang atau melepas hook-nya. Jendela tanyanya di thread sendiri supaya notch tetap hidup.
    fn toggle(&mut self, a: &App, owner: HWND) {
        if self.asking || cfg!(test) {
            return;
        }
        self.asking = true;
        let (connect, file, header, link, owner) = (self.connection() == Connection::Off, self.file.clone(), self.header.clone(), a.link(), owner.0 as isize);
        std::thread::spawn(move || {
            if say(owner, &question(connect, &file), MB_YESNO | MB_ICONQUESTION) == IDYES {
                let done = if connect { token(&header).map_err(|e| e.to_string()).and_then(|_| rewrite(&file, |json| hooks::install(json, &curl(), &header.to_string_lossy()))) } else { rewrite(&file, hooks::remove) };
                link.send(News::Part("aicoding", Box::new(Asked::Changed)));
                match done {
                    Ok(backup) => {
                        let text = t(if connect { "Claude Code terhubung. Bila sesi yang sudah terbuka belum muncul, mulai ulang sesi itu." } else { "Hook HanzDeck sudah dilepas." });
                        let more = backup.map_or(String::new(), |b| format!("\n\n{}\n{}", t("Cadangan:"), b.display()));
                        say(owner, &(text + &more), MB_OK | MB_ICONINFORMATION);
                    }
                    Err(why) => {
                        say(owner, &format!("{}\n{why}", t("Tidak ada yang diubah.")), MB_OK | MB_ICONWARNING);
                    }
                }
            }
            link.send(News::Part("aicoding", Box::new(Asked::Over)));
        });
    }

    fn apply(&mut self, a: &mut App, e: Event, now: f64) {
        let unix = unix_ms();
        self.sessions.forget(unix);
        let Some((state, urgent)) = self.sessions.apply(e, unix).map(|s| (s.state, s.needs_attention())) else { return };
        // Dalam mode tenang statusnya cukup terlihat di bilah tertutup.
        if !a.hushed() && (if urgent { a.set.peek_when_attention } else { matches!(state, State::Done | State::Failed) && a.set.peek_when_done }) {
            a.peek_page(Page::Ai, PEEK, now);
        }
    }

    fn paint_sessions(&self, ui: &mut Ui, r: Rect, all: &[&Session]) {
        let now = unix_ms();
        ui.scroll(r, LIST, |ui, r| {
            for (i, s) in all.iter().enumerate() {
                let row = rect(r.x + 10.0, r.y + i as f32 * 46.0, r.w - 20.0, 46.0);
                ui.g.dot(row.x + 4.5, row.cy(), 4.5, color(s.state));
                let time = if s.state == State::Working { coding::elapsed(now - s.turn_started) } else { f("{0} lalu", &[&coding::elapsed(now - s.since)]) };
                let tasks = if s.tasks_total() > 0 { f("{0}/{1} tugas", &[&s.tasks_done(), &s.tasks_total()]) } else { String::new() };
                let side = ui.g.width(&time, ui.plain(13.0)).max(ui.g.width(&tasks, ui.dim(13.0))) + 1.0;
                let (top, low) = (row.y + 4.0, row.y + 24.0);
                ui.text(&time, rect(row.right() - side, top + 1.0, side, 18.0), ui.plain(13.0).right());
                ui.text(&tasks, rect(row.right() - side, low - 2.0, side, 18.0), ui.dim(13.0).right());
                let (x, w) = (row.x + 22.0, row.w - 22.0 - side - 16.0);
                ui.text(if s.project.is_empty() { "Claude Code" } else { &s.project }, rect(x, top, w, 20.0), ui.strong(15.0));
                ui.text(&coding::detail(s, now), rect(x, low, w, 18.0), ui.dim(13.0));
            }
            all.len() as f32 * 46.0
        });
    }
}

impl Part for Coding {
    fn name(&self) -> &'static str {
        "aicoding"
    }
    fn page(&self) -> Option<Page> {
        Some(Page::Ai)
    }
    fn paint(&self, _a: &App, ui: &mut Ui, r: Rect) {
        let body = rect(24.0, r.y + 2.0, 652.0, r.h - 16.0);
        let all = self.sessions.ordered();
        if !all.is_empty() {
            return self.paint_sessions(ui, body, &all);
        }
        let (title, text) = match self.connection() {
            Connection::Off => (t("Pantau Claude Code dari sini"), t("Lihat sesi yang bekerja, butuh izin, atau sudah selesai.")),
            Connection::PortBusy => (t("Tidak bisa menerima status"), f("Port {0} dipakai aplikasi lain. Tutup aplikasi itu, lalu buka ulang HanzDeck.", &[&hooks::PORT])),
            Connection::On => (t("Belum ada sesi"), t("Sesi Claude Code muncul di sini begitu ada aktivitas.")),
        };
        let off = self.connection() == Connection::Off;
        let (style, below) = (ui.dim(13.0).wrap().top().center(), if off { 43.0 } else { 0.0 });
        let tall = ui.g.measure(&text, style, 560.0).1;
        let y = body.cy() - (23.0 + 4.0 + tall + below) / 2.0;
        ui.text(&title, rect(body.x, y, body.w, 23.0), ui.strong(17.0).center());
        ui.text(&text, rect(body.cx() - 280.0, y + 27.0, 560.0, tall), style);
        if off {
            let label = t("Hubungkan Claude Code");
            let w = ui.g.width(&label, ui.strong(13.0)) + 32.0;
            ui.primary_button(rect(body.cx() - w / 2.0, y + 39.0 + tall, w, 31.0), &label, Act::Part("aicoding", "hubungkan", 0));
        }
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, _now: f64) {
        if what == "hubungkan" {
            // Dari Pengaturan, jendela tanyanya milik jendela itu.
            let owner = if n == 1 { a.options_hwnd() } else { HWND::default() };
            self.toggle(a, owner);
        }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, now: f64) {
        match news.downcast::<Event>() {
            Ok(e) => self.apply(a, *e, now),
            Err(other) => match other.downcast::<Asked>().map(|x| *x) {
                Ok(Asked::Changed) => {
                    self.check();
                    self.listen(a);
                }
                Ok(Asked::Over) => self.asking = false,
                Err(_) => {}
            },
        }
    }
    /// Juga dipanggil sekali saat aplikasi dimulai.
    fn settings_changed(&mut self, a: &mut App, _before: &Settings, _now: f64) {
        self.listen(a);
    }
    fn light(&self, a: &App) -> Option<(Color, String, bool)> {
        if !a.set.show_ai_in_bar {
            return None;
        }
        let now = unix_ms();
        let shown = |s: &&Session| s.needs_attention() || s.state == State::Working || matches!(s.state, State::Done | State::Failed) && now - s.since < FINISHED;
        self.sessions.ordered().into_iter().find(shown).map(|s| (color(s.state), coding::short(s, now), s.needs_attention()))
    }
    fn sections(&self) -> &'static [&'static str] {
        &[SECTION]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        r.head("AI coding");
        let (label, button) = match self.connection() {
            Connection::Off => (t("Claude Code: belum terhubung"), "Hubungkan"),
            Connection::PortBusy => (f("Claude Code: port {0} dipakai aplikasi lain", &[&hooks::PORT]), "Lepas"),
            Connection::On => (t("Claude Code: terhubung"), "Lepas"),
        };
        r.item(label, Editor::Buttons(vec![(button, Action::Part(("aicoding", "hubungkan", 1)))]));
        r.toggle("Buka sebentar saat butuh izin atau jawaban", a.set.peek_when_attention, |s, on| s.peek_when_attention = on);
        r.toggle("Buka sebentar saat selesai atau gagal", a.set.peek_when_done, |s, on| s.peek_when_done = on);
    }
}

// ---------------------------------------------------------------- memasang dan melepas

/// Melepas hook-nya saat aplikasi dihapus; salah bila masih ada yang tertinggal.
#[cfg_attr(not(test), allow(dead_code))]
pub fn clean(folder: &Path) -> bool {
    let c = Coding::new(folder);
    !c.installed || rewrite(&c.file, hooks::remove).is_ok()
}

fn say(owner: isize, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW((owner != 0).then_some(HWND(owner as *mut _)), &HSTRING::from(text), w!("HanzDeck"), style | MB_SETFOREGROUND) }
}
fn question(connect: bool, file: &Path) -> String {
    let file = file.display();
    if connect {
        format!(
            "{}\n{file}\n\n{}\n\n{}",
            f("HanzDeck akan menambahkan {0} hook ke:", &[&hooks::EVENTS.len()]),
            t("Pengaturan lain tidak diubah dan cadangannya dibuat dulu. HanzDeck hanya menampilkan status; isi prompt dan kode tidak disimpan."),
            t("Hubungkan sekarang?")
        )
    } else {
        format!("{}\n{file}\n\n{}", t("Lepas hook HanzDeck dari:"), t("Pengaturan lain tidak diubah."))
    }
}
/// Program curl bawaan Windows.
fn curl() -> String {
    let mut path = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    format!(r"{}\curl.exe", String::from_utf16_lossy(&path[..n.min(path.len())]))
}

/// Mengganti isi berkasnya sekaligus, sesudah yang lama dicadangkan. Mengembalikan letak cadangannya bila berkasnya sudah ada.
fn rewrite(file: &Path, change: impl FnOnce(Option<&str>) -> Result<String, String>) -> Result<Option<PathBuf>, String> {
    let io = |e: io::Error| e.to_string();
    // Bila settings.json berupa tautan, yang diubah adalah berkas aslinya.
    let linked = std::fs::symlink_metadata(file).is_ok_and(|m| m.file_type().is_symlink());
    let file = if linked { std::fs::canonicalize(file).map_err(io)? } else { file.to_owned() };
    let old = match std::fs::read_to_string(&file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(io(e)),
    };
    let new = change(old.as_deref())?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(io)?;
    }
    let beside = |tail: &str| {
        let mut name = file.clone().into_os_string();
        name.push(tail);
        PathBuf::from(name)
    };
    let draft = beside(".hanzdeck.tmp");
    std::fs::write(&draft, new).map_err(io)?;
    if old.is_none() {
        return std::fs::rename(&draft, &file).map(|()| None).map_err(io);
    }
    let local = clock::local();
    let ((y, m, d), s) = (clock::date(clock::day_of(local)), local.rem_euclid(clock::DAY));
    let backup = beside(&format!(".hanzdeck-{y:04}{m:02}{d:02}-{:02}{:02}{:02}.bak", s / 3600, s / 60 % 60, s % 60));
    let text = |p: &Path| HSTRING::from(p.as_os_str());
    match unsafe { ReplaceFileW(&text(&file), &text(&draft), &text(&backup), REPLACE_FILE_FLAGS(0), None, None) } {
        Ok(()) => Ok(Some(backup)),
        Err(e) => {
            let _ = std::fs::remove_file(&draft);
            Err(e.message())
        }
    }
}

// ---------------------------------------------------------------- menerima kejadian

const PREFIX: &str = "Authorization: Bearer ";

/// Token di berkas ini, yang dibuat bila belum ada. Bentuknya langsung dipakai curl sebagai kepala permintaan.
fn token(header: &Path) -> io::Result<String> {
    if let Ok(text) = std::fs::read_to_string(header)
        && let Some(token) = text.trim().strip_prefix(PREFIX).filter(|t| t.len() >= 32)
    {
        return Ok(token.into());
    }
    let mut bytes = [0u8; 32];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|e| io::Error::other(e.message()))?;
    let token: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
    if let Some(folder) = header.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(header, format!("{PREFIX}{token}"))?;
    Ok(token)
}

const MOST: u64 = 32 << 20;

/// Hanya komputer ini yang bisa menghubunginya, dan hanya yang tahu tokennya yang didengarkan.
fn serve(listener: TcpListener, token: String, got: impl Fn(Event) + Send + 'static) {
    std::thread::spawn(move || {
        for s in listener.incoming() {
            match s {
                Ok(s) => drop(answer(&s, &token, &got)),
                // Tidak berputar terus bila sambungannya bermasalah.
                Err(_) => std::thread::sleep(Duration::from_secs(1)),
            }
        }
    });
}
fn answer(s: &TcpStream, token: &str, got: &impl Fn(Event)) -> io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    s.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut from = BufReader::new(s);
    let (mut first, mut given, mut long) = (String::new(), String::new(), None);
    for i in 0..100 {
        let mut line = String::new();
        if (&mut from).take(16 << 10).read_line(&mut line)? == 0 {
            return Ok(());
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if i == 0 {
            first = line.into();
        } else if let Some((name, value)) = line.split_once(':') {
            match name.to_ascii_lowercase().as_str() {
                "authorization" => given = value.trim().into(),
                "content-length" => long = value.trim().parse::<u64>().ok(),
                _ => {}
            }
        }
    }
    let wanted = format!("Bearer {token}");
    // Dibandingkan seluruhnya, supaya lamanya tidak membocorkan isi tokennya.
    let same = given.len() == wanted.len() && given.bytes().zip(wanted.bytes()).fold(0, |all, (a, b)| all | (a ^ b)) == 0;
    let mut body = (&mut from).take(long.unwrap_or(0));
    let status = match long {
        _ if !same => 403,
        _ if first.split(' ').take(2).collect::<Vec<_>>() != ["POST", hooks::PATH] => 404,
        None => 413,
        Some(n) if n > MOST => 413,
        Some(_) => match Event::read(&mut body) {
            Some(e) => {
                got(e);
                200
            }
            None => 400,
        },
    };
    io::copy(&mut body.take(MOST), &mut io::sink())?;
    // Balasannya selalu tanpa isi, jadi HanzDeck tidak pernah memengaruhi keputusan Claude Code.
    let mut to = s;
    write!(to, "HTTP/1.1 {status} HanzDeck\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
}

/// Keadaan karangan untuk memotret halamannya.
#[cfg(test)]
pub const SHOTS: [(&str, Page, fn(&mut App)); 4] = [
    ("aicoding-lepas", Page::Ai, |a| sample_off(a, false)),
    ("aicoding-kosong", Page::Ai, |a| sample_off(a, true)),
    ("aicoding-sesi", Page::Ai, |a| sample(a, false)),
    ("aicoding-izin", Page::Ai, |a| sample(a, true)),
];
#[cfg(test)]
pub fn sample_off(a: &mut App, installed: bool) {
    if let Some(c) = a.part_mut::<Coding>() {
        (c.sessions, c.installed) = (Sessions::default(), installed);
    }
}
/// Sesi karangan, sama dengan contoh di versi C#.
#[cfg(test)]
pub fn sample(a: &mut App, urgent: bool) {
    sample_off(a, true);
    let Some(c) = a.part_mut::<Coding>() else { return };
    let now = unix_ms();
    let mut send = |id: &str, name: &str, ago: i64, tool: Option<&str>, task: Option<String>| {
        c.sessions.apply(Event { name: name.into(), session: id.into(), project: id.into(), tool: tool.map(Into::into), task, ..Default::default() }, now - ago * 1000);
    };
    send("Situs Contoh", "UserPromptSubmit", 400, None, None);
    send("Situs Contoh", "Stop", 95, None, None);
    send("API Contoh", "UserPromptSubmit", 740, None, None);
    for i in 1..=7 {
        send("API Contoh", "TaskCreated", 700, None, Some(i.to_string()));
    }
    for i in 1..=3 {
        send("API Contoh", "TaskCompleted", 300, None, Some(i.to_string()));
    }
    send("API Contoh", "PreToolUse", 4, Some("Edit"), None);
    if urgent {
        send("Aplikasi Contoh", "PermissionRequest", 20, Some("Bash"), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::http::{Halt, Server, open};
    use std::sync::mpsc::channel;

    fn folder(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("hanzdeck-aicoding-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn berkas_diganti_sekaligus_dengan_cadangan() {
        let dir = folder("ganti");
        let file = dir.join("claude").join("settings.json");
        let put = |json: Option<&str>| hooks::install(json, "curl.exe", "t.txt");
        assert_eq!(rewrite(&file, put).unwrap(), None, "sebelumnya belum ada berkasnya");
        assert!(hooks::installed(&std::fs::read_to_string(&file).unwrap()));

        let old = "{\r\n  \"model\": \"opus\"\r\n}";
        std::fs::write(&file, old).unwrap();
        let backup = rewrite(&file, put).unwrap().unwrap();
        assert!(backup.to_string_lossy().contains("settings.json.hanzdeck-20") && backup.extension().is_some_and(|e| e == "bak"));
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), old);
        assert!(hooks::installed(&std::fs::read_to_string(&file).unwrap()));

        // Isi yang tidak dikenal tidak ditimpa, dan tidak ada sisa berkas sementara.
        std::fs::write(&file, "{ rusak").unwrap();
        assert!(rewrite(&file, put).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ rusak");
        assert!(!std::fs::read_dir(file.parent().unwrap()).unwrap().any(|f| f.unwrap().path().extension().is_some_and(|e| e == "tmp")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hooknya_dilepas_saat_aplikasi_dihapus() {
        let dir = folder("hapus");
        let file = Coding::new(&dir).file;
        assert!(file.starts_with(&dir), "berkas milik pengguna tidak pernah dipakai di tes");
        assert!(clean(&dir) && !file.exists(), "tidak ada yang perlu dilepas");
        rewrite(&file, |_| hooks::install(Some(r#"{"model":"opus"}"#), "curl.exe", "t.txt")).unwrap();
        assert_eq!(Coding::new(&dir).connection(), Connection::On);
        assert!(clean(&dir));
        let left: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(left, serde_json::json!({ "model": "opus" }));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn token_dibuat_sekali_lalu_dipakai_terus() {
        let dir = folder("token");
        let file = dir.join("hook-token.txt");
        let first = token(&file).unwrap();
        assert!(first.len() == 64 && std::fs::read_to_string(&file).unwrap() == format!("Authorization: Bearer {first}"));
        assert_eq!(token(&file).unwrap(), first);
        std::fs::write(&file, "Authorization: Bearer pendek").unwrap();
        assert_ne!(token(&file).unwrap(), "pendek");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hanya_token_yang_benar_yang_didengarkan() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(TcpListener::bind(("127.0.0.1", port)).is_err(), "port yang sudah dipakai ketahuan");
        let (to, seen) = channel();
        serve(listener, "rahasia".into(), move |e| to.send(e).unwrap());
        let post = |method: &str, path: &str, token: &str, body: &str| {
            let server = Server { host: "127.0.0.1".into(), port, secure: false };
            let header = if token.is_empty() { String::new() } else { format!("Authorization: Bearer {token}\r\n") };
            let o = open(&server, method, path, &header, body.as_bytes(), 5, &Halt::default()).unwrap();
            assert_eq!(o.rest().unwrap(), b"");
            o.status
        };
        let body = r#"{"hook_event_name":"Stop","session_id":"s","cwd":"C:\\Kerja\\Toko"}"#;
        assert_eq!(post("POST", hooks::PATH, "", body), 403);
        assert_eq!(post("POST", hooks::PATH, "salah", body), 403);
        assert_eq!(post("POST", "/lekuk/claude", "rahasia", body), 404);
        assert_eq!(post("GET", hooks::PATH, "rahasia", ""), 404);
        assert_eq!(post("POST", hooks::PATH, "rahasia", "bukan json"), 400);
        assert!(seen.try_recv().is_err());
        assert_eq!(post("POST", hooks::PATH, "rahasia", body), 200);
        assert_eq!(seen.recv_timeout(Duration::from_secs(2)).unwrap().project, "Toko");
        let big = format!(r#"{{"hook_event_name":"PostToolUse","session_id":"s","tool_response":"{}"}}"#, "x".repeat(3_000_000));
        assert_eq!(post("POST", hooks::PATH, "rahasia", &big), 200);
    }

    /// Perintah yang dipasang di Claude Code dijalankan sungguhan, ke penerima di komputer ini.
    #[test]
    fn perintah_hooknya_sampai_ke_penerima() {
        let dir = folder("curl");
        let header = dir.join("hook token.txt");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (to, seen) = channel();
        serve(listener, token(&header).unwrap(), move |e| to.send(e).unwrap());

        let json: serde_json::Value = serde_json::from_str(&hooks::install(None, &curl(), &header.to_string_lossy()).unwrap()).unwrap();
        let hook = &json["hooks"]["PreToolUse"][0]["hooks"][0];
        let args = hook["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().replace(&hooks::PORT.to_string(), &port.to_string()));
        let mut run = std::process::Command::new(hook["command"].as_str().unwrap()).args(args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        let body = format!(r#"{{"hook_event_name":"PreToolUse","session_id":"s","cwd":"/kerja/toko","tool_name":"Bash","tool_input":{{"command":"{}"}}}}"#, "x".repeat(200_000));
        run.stdin.take().unwrap().write_all(body.as_bytes()).unwrap();
        let end = run.wait_with_output().unwrap();
        assert!(end.status.success() && end.stdout.is_empty() && end.stderr.is_empty(), "{end:?}");
        let e = seen.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!((e.project.as_str(), e.tool.as_deref()), ("toko", Some("Bash")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn notch_mengintip_dan_titik_statusnya() {
        let mut a = App::trial("aicoding");
        let tell = |a: &mut App, name: &str, tool: Option<&str>| {
            let e = Event { name: name.into(), session: "s".into(), project: "Toko".into(), tool: tool.map(Into::into), ..Default::default() };
            a.with_part("aicoding", |p, a| p.heard(a, Box::new(e), 0.0));
        };
        let light = |a: &App| a.part::<Coding>().unwrap().light(a).map(|l| (l.1, l.2));
        tell(&mut a, "UserPromptSubmit", None);
        assert_eq!((light(&a), a.notch_open()), (Some(("Bekerja".into(), false)), false));

        a.set.quiet_mode = true;
        tell(&mut a, "PermissionRequest", Some("Bash"));
        assert_eq!((light(&a), a.notch_open()), (Some(("Perlu izin".into(), true)), false), "mode tenang");
        a.set.quiet_mode = false;
        tell(&mut a, "PostToolUse", Some("Bash"));
        a.set.peek_when_attention = false;
        tell(&mut a, "PermissionRequest", Some("Bash"));
        assert!(!a.notch_open(), "dimatikan di Pengaturan");
        tell(&mut a, "Stop", None);
        assert!(a.is_open(Page::Ai), "selesai");
        a.set.show_ai_in_bar = false;
        assert_eq!(light(&a), None);
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
