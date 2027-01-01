//! Memutar video dan suara di pratinjau dengan mpv. Gambarnya masuk ke jendela anak, dan perintahnya lewat soket pribadinya.
use super::{
    tools,
    x11::{Server, side},
};
pub use crate::shared::film::*;
use crate::{
    gfx::{Error, Result},
    news::{Link, News},
    win::window::Handle,
};
use serde_json::{Value as Json, json};
use std::{
    cell::RefCell,
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::Child,
    sync::{Arc, Mutex},
    thread::{sleep, spawn},
    time::Duration,
};
use x11rb::{
    connection::Connection as _,
    protocol::{
        shape::{ConnectionExt as _, SK, SO},
        xproto::{ClipOrdering, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, WindowClass},
    },
};

pub struct Film {
    child: RefCell<Child>,
    line: Arc<Line>,
    socket: PathBuf,
    /// Jendela tempat gambarnya; None untuk suara saja.
    screen: Option<u32>,
}

/// Yang sudah diketahui tentang yang diputar.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Seen {
    at: f64,
    length: Option<f64>,
    w: u32,
    h: u32,
    /// Berkasnya sudah terbuka.
    loaded: bool,
    /// Berkasnya tidak memuat gambar.
    sound_only: bool,
    ended: bool,
}
/// Sambungan ke soketnya. Perintah yang datang sebelum tersambung ditahan dulu.
#[derive(Default)]
struct Line {
    seen: Mutex<Seen>,
    out: Mutex<(Option<UnixStream>, Vec<u8>)>,
}
impl Line {
    fn send(&self, command: &Json) {
        let Ok(mut out) = self.out.lock() else { return };
        let text = format!("{command}\n");
        match &mut out.0 {
            Some(s) => drop(s.write_all(text.as_bytes())),
            None => out.1.extend(text.into_bytes()),
        }
    }
    fn seen(&self) -> Seen {
        self.seen.lock().map(|s| *s).unwrap_or_default()
    }
}

impl Film {
    /// Langsung diputar. `parent` jendela yang memuat gambarnya; None untuk suara saja.
    pub fn open(path: &str, parent: Option<Handle>, link: Link, owner: &'static str, serial: u64) -> Result<Film> {
        let socket = tools::scratch("film.sock");
        let screen = parent.and_then(|p| frame(side()?, p));
        let Some(mut c) = tools::command("mpv") else {
            // Pratinjaunya lalu menampilkan keterangan berkasnya saja.
            link.send(News::Part(owner, Box::new(Told(serial, Event::Failed))));
            return Err(Error);
        };
        c.args(["--no-config", "--load-scripts=no", "--no-terminal", "--really-quiet", "--osc=no", "--osd-level=0", "--ytdl=no", "--no-input-default-bindings", "--input-vo-keyboard=no", "--input-cursor=no", "--keep-open=yes", "--hwdec=auto-safe", "--volume=60"]);
        c.arg(format!("--input-ipc-server={}", socket.display()));
        match screen {
            // Di Wayland jendela induknya tetap milik X11, jadi gambarnya juga harus lewat sana.
            Some(id) => c.arg(format!("--wid={id}")).env_remove("WAYLAND_DISPLAY"),
            None => c.arg("--no-video"),
        };
        tools::tie(c.arg("--").arg(path));
        let child = c.spawn().map_err(|_| Error)?;
        let line = Arc::new(Line::default());
        let (own, at, silent) = (line.clone(), socket.clone(), screen.is_none());
        spawn(move || {
            let tell = |e: Event| link.send(News::Part(owner, Box::new(Told(serial, e))));
            if listen(&own, &at, silent, &tell).is_none() && !own.seen().loaded {
                tell(Event::Failed);
            }
        });
        Ok(Film { child: RefCell::new(child), line, socket, screen })
    }
    pub fn play(&self, on: bool) {
        // Yang sudah sampai akhir dimulai lagi dari awal.
        if on && self.line.seen().ended {
            self.seek(0.0);
        }
        self.line.send(&json!({ "command": ["set_property", "pause", !on] }));
    }
    /// Detik.
    pub fn at(&self) -> f64 {
        self.line.seen().at.max(0.0)
    }
    pub fn seek(&self, to: f64) {
        self.line.send(&json!({ "command": ["seek", to, "absolute+exact"] }));
    }
    /// Lamanya dalam detik; None selama belum diketahui.
    pub fn length(&self) -> Option<f64> {
        self.line.seen().length.filter(|l| *l > 0.0)
    }
    pub fn video_size(&self) -> Option<(u32, u32)> {
        let s = self.line.seen();
        (s.w > 0 && s.h > 0).then_some((s.w, s.h))
    }
    /// Letak gambarnya di dalam jendela induknya, dalam piksel.
    pub fn place(&self, (x, y, w, h): (i32, i32, i32, i32)) {
        let (Some(id), Some(s)) = (self.screen, side()) else { return };
        let _ = s.conn.configure_window(id, &ConfigureWindowAux::new().x(x).y(y).width(w.max(1) as u32).height(h.max(1) as u32));
        let _ = s.conn.map_window(id);
        let _ = s.conn.flush();
    }
}
impl Drop for Film {
    fn drop(&mut self) {
        tools::stop(self.child.get_mut());
        let _ = fs::remove_file(&self.socket);
        if let (Some(id), Some(s)) = (self.screen, side()) {
            let _ = s.conn.destroy_window(id);
            let _ = s.conn.flush();
        }
    }
}
/// Jendela hitam di dalam jendela induknya. Kliknya diteruskan ke induknya.
fn frame(x: &Server, parent: Handle) -> Option<u32> {
    let (id, root) = (x.conn.generate_id().ok()?, x.conn.setup().roots.get(x.screen)?);
    let set = CreateWindowAux::new().background_pixel(root.black_pixel).border_pixel(0).colormap(root.default_colormap);
    x.conn.create_window(root.root_depth, id, parent.0 as u32, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, root.root_visual, &set).ok()?.check().ok()?;
    let _ = x.conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, id, 0, 0, &[]);
    let _ = x.conn.flush();
    Some(id)
}

/// Mendengarkan pemutarnya sampai selesai. None bila soketnya tidak pernah terbuka.
fn listen(line: &Line, socket: &Path, silent: bool, tell: &dyn Fn(Event)) -> Option<()> {
    let stream = (0..250).find_map(|i| {
        if i > 0 {
            sleep(Duration::from_millis(20));
        }
        UnixStream::connect(socket).ok()
    })?;
    if let Ok(mut out) = line.out.lock() {
        let mut first: Vec<u8> = ["time-pos", "duration", "dwidth", "dheight", "eof-reached"].iter().enumerate().flat_map(|(i, n)| format!("{}\n", json!({ "command": ["observe_property", i + 1, n] })).into_bytes()).collect();
        first.append(&mut out.1);
        let mut to = stream.try_clone().ok()?;
        to.write_all(&first).ok()?;
        out.0 = Some(to);
    }
    let mut ready = false;
    for text in BufReader::new(stream).lines().map_while(std::result::Result::ok) {
        let Ok(said) = serde_json::from_str::<Json>(&text) else { continue };
        if said["event"] == "file-loaded" {
            // Jawabannya galat bila berkasnya hanya berisi suara.
            line.send(&json!({ "command": ["get_property", "current-tracks/video/id"], "request_id": ASKED }));
        }
        let (before, now) = {
            let mut s = line.seen.lock().ok()?;
            let before = *s;
            learn(&mut s, &said);
            (before, *s)
        };
        if !ready && now.loaded && (silent || now.sound_only || now.w > 0 && now.h > 0) {
            ready = true;
            tell(Event::Ready);
        }
        if now.ended && !before.ended {
            tell(Event::Ended);
        }
        if said["event"] == "end-file" && said["reason"] == "error" {
            tell(Event::Failed);
        }
    }
    Some(())
}
const ASKED: u64 = 71;
/// Mencatat satu kabar dari pemutarnya.
fn learn(s: &mut Seen, said: &Json) {
    let number = said["data"].as_f64();
    match (said["event"].as_str(), said["name"].as_str()) {
        (Some("file-loaded"), _) => s.loaded = true,
        (Some("property-change"), Some("time-pos")) => s.at = number.unwrap_or(s.at),
        (Some("property-change"), Some("duration")) => s.length = number.or(s.length),
        (Some("property-change"), Some("dwidth")) => s.w = number.unwrap_or(0.0) as u32,
        (Some("property-change"), Some("dheight")) => s.h = number.unwrap_or(0.0) as u32,
        (Some("property-change"), Some("eof-reached")) => s.ended = said["data"] == true,
        (None, _) if said["request_id"] == ASKED => s.sound_only = said["error"] != "success",
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kabar_dari_pemutarnya() {
        let mut s = Seen::default();
        for text in [
            r#"{"event":"property-change","id":1,"name":"time-pos"}"#,
            r#"{"event":"file-loaded"}"#,
            r#"{"event":"property-change","id":2,"name":"duration","data":12.5}"#,
            r#"{"event":"property-change","id":3,"name":"dwidth","data":1920}"#,
            r#"{"event":"property-change","id":4,"name":"dheight","data":1080}"#,
            r#"{"event":"property-change","id":1,"name":"time-pos","data":3.25}"#,
            r#"{"data":1,"request_id":71,"error":"success"}"#,
            r#"{"request_id":0,"error":"success"}"#,
        ] {
            learn(&mut s, &serde_json::from_str(text).unwrap());
        }
        assert_eq!(s, Seen { at: 3.25, length: Some(12.5), w: 1920, h: 1080, loaded: true, sound_only: false, ended: false });
        for text in [r#"{"request_id":71,"error":"property unavailable"}"#, r#"{"event":"property-change","id":5,"name":"eof-reached","data":true}"#] {
            learn(&mut s, &serde_json::from_str(text).unwrap());
        }
        assert!(s.sound_only && s.ended);
    }
}
