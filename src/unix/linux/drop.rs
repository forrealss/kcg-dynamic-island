//! Menyeret berkas ke notch, dan dari notch ke aplikasi lain, lewat protokol XDND.
pub use crate::shared::drop::*;
use super::{
    view::{Desk, desk},
    x11::Server,
};
use crate::{
    gfx::{Error, Result},
    news::{Link, News},
    win::window::Handle,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    protocol::{Event, xproto::*},
};

const VERSION: u32 = 5;
const LIST: &str = "text/uri-list";

/// Siapa yang dikabari untuk sebuah jendela.
struct Receiver {
    link: Link,
    owner: &'static str,
    /// Dikabari letaknya; benar selama yang ditunjuk adalah Tempat Sampah.
    placed: Option<Arc<AtomicBool>>,
}
impl Receiver {
    fn tell(&self, window: u32, what: What) {
        let window = window as isize;
        let news: Box<dyn std::any::Any + Send> = match (&self.placed, what) {
            (Some(_), What::At(x, y)) => Box::new(Placed::At(window, x, y)),
            (Some(_), What::Left) => Box::new(Placed::Left(window)),
            (Some(_), What::Files(x, y, all)) => Box::new(Placed::Files(window, x, y, all)),
            (None, What::At(..)) => Box::new(Dragged::Over),
            (None, What::Left) => Box::new(Dragged::Left),
            (None, What::Files(.., all)) => Box::new(Dragged::Dropped(all)),
        };
        self.link.send(News::Part(self.owner, news));
    }
}
enum What {
    At(i32, i32),
    Left,
    Files(i32, i32, Vec<String>),
}

/// Seretan yang sedang berada di atas salah satu jendela.
#[derive(Default)]
struct Visit {
    source: u32,
    over: u32,
    files: bool,
    at: Option<(i32, i32)>,
}

thread_local! {
    static KNOWN: RefCell<HashMap<u32, Receiver>> = RefCell::default();
    static VISIT: RefCell<Visit> = RefCell::default();
}

/// Jendelanya menerima berkas selama nilai ini hidup.
pub struct Target(u32);
impl Target {
    /// Dipanggil dari thread pemilik jendelanya.
    pub fn new(window: Handle, link: Link, owner: &'static str) -> Option<Target> {
        Target::with(window, Receiver { link, owner, placed: None })
    }
    /// Pemiliknya dikabari lewat `Placed`. `discards` benar selama yang ditunjuk adalah Tempat Sampah.
    pub fn placed(window: Handle, link: Link, owner: &'static str, discards: Arc<AtomicBool>) -> Option<Target> {
        Target::with(window, Receiver { link, owner, placed: Some(discards) })
    }
    fn with(window: Handle, receiver: Receiver) -> Option<Target> {
        let (d, id) = (desk()?, window.0 as u32);
        d.x.set_numbers(id, "XdndAware", AtomEnum::ATOM, &[VERSION]);
        let _ = d.x.conn.flush();
        KNOWN.with_borrow_mut(|k| k.insert(id, receiver));
        Some(Target(id))
    }
}
impl Drop for Target {
    fn drop(&mut self) {
        let _ = KNOWN.try_with(|k| k.borrow_mut().remove(&self.0));
    }
}

fn send(x: &Server, to: u32, window: u32, what: &str, data: [u32; 5]) {
    let message = ClientMessageEvent::new(32, window, x.atom(what), data);
    let _ = x.conn.send_event(false, to, EventMask::NO_EVENT, message);
    let _ = x.conn.flush();
}
fn tell(window: u32, what: What) {
    KNOWN.with_borrow(|k| {
        if let Some(r) = k.get(&window) {
            r.tell(window, what);
        }
    });
}

/// Pesan dari aplikasi yang sedang menyeret sesuatu di atas jendela KCG Notch.
pub(super) fn message(d: &Desk, e: &ClientMessageEvent) {
    let (x, data, me) = (&d.x, e.data.as_data32(), e.window);
    let is = |name: &str| e.type_ == x.atom(name);
    if is("XdndEnter") {
        // Lebih dari tiga jenis isi ditulis di properti milik sumbernya.
        let kinds = if data[1] & 1 != 0 { x.numbers(data[0], "XdndTypeList") } else { data[2..].to_vec() };
        VISIT.set(Visit { source: data[0], over: me, files: kinds.contains(&x.atom(LIST)), at: None });
    } else if is("XdndPosition") {
        let at = ((data[2] >> 16) as i32, (data[2] & 0xFFFF) as i32);
        let (files, before) = VISIT.with_borrow_mut(|v| (v.files && v.source == data[0], v.at.replace(at)));
        let follows = KNOWN.with_borrow(|k| k.get(&me).is_some_and(|r| r.placed.is_some()));
        if files && (before.is_none() || follows && before != Some(at)) {
            tell(me, What::At(at.0, at.1));
        }
        // Berkasnya hanya ditautkan; aslinya tidak pernah dipindahkan. Yang dijawab ke Tempat Sampah "pindah", supaya tandanya benar.
        let bin = KNOWN.with_borrow(|k| k.get(&me).and_then(|r| r.placed.as_ref()).is_some_and(|p| p.load(Relaxed)));
        let action = if bin { "XdndActionMove" } else if data[4] == x.atom("XdndActionLink") { "XdndActionLink" } else { "XdndActionCopy" };
        send(x, data[0], data[0], "XdndStatus", [me, if files { 3 } else { 2 }, 0, 0, if files { x.atom(action) } else { 0 }]);
    } else if is("XdndLeave") {
        let v = VISIT.take();
        if v.files && v.at.is_some() {
            tell(me, What::Left);
        }
    } else if is("XdndDrop") {
        if VISIT.with_borrow(|v| v.files && v.source == data[0]) {
            let _ = x.conn.convert_selection(me, x.atom("XdndSelection"), x.atom(LIST), x.atom("KCGNOTCH_SERET"), data[2]);
            let _ = x.conn.flush();
        } else {
            send(x, data[0], data[0], "XdndFinished", [me, 0, 0, 0, 0]);
            VISIT.take();
        }
    }
}
/// Isi seretannya sudah sampai.
pub(super) fn arrived(d: &Desk, e: &SelectionNotifyEvent) {
    let x = &d.x;
    if e.selection != x.atom("XdndSelection") {
        return;
    }
    let v = VISIT.take();
    let all = if e.property == 0 { vec![] } else { paths(&x.text(e.requestor, "KCGNOTCH_SERET")) };
    let _ = x.conn.delete_property(e.requestor, x.atom("KCGNOTCH_SERET"));
    // Jawabannya selalu "salin": kalau "pindah", pengelola berkasnya ikut menghapus berkas yang sama.
    send(x, v.source, v.source, "XdndFinished", [v.over, u32::from(!all.is_empty()), if all.is_empty() { 0 } else { x.atom("XdndActionCopy") }, 0, 0]);
    let (l, t) = v.at.unwrap_or_default();
    tell(v.over, if all.is_empty() { What::Left } else { What::Files(l, t, all) });
}

/// Alamat berkas di dalam daftar `text/uri-list`.
pub(super) fn paths(list: &str) -> Vec<String> {
    list.lines().map(str::trim_end).filter(|l| !l.starts_with('#')).filter_map(|l| l.strip_prefix("file://")).filter_map(|l| l.find('/').map(|i| decoded(&l[i..]))).collect()
}
fn decoded(text: &str) -> String {
    let b = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| text.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// Alamat berkas sebagai URI.
pub(super) fn uri(path: &str) -> String {
    path.bytes().fold("file://".to_owned(), |mut out, b| {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { out.push(b as char) } else { out.push_str(&format!("%{b:02X}")) }
        out
    })
}

/// Jendela di bawah mouse yang mengerti XDND, beserta versinya.
fn aware(x: &Server) -> Option<(u32, u32)> {
    let mut at = x.root;
    for _ in 0..12 {
        let child = x.conn.query_pointer(at).ok()?.reply().ok()?.child;
        if child == 0 {
            return None;
        }
        if let Some(v) = x.number(child, "XdndAware") {
            return Some((child, v.min(VERSION)));
        }
        at = child;
    }
    None
}

/// Menyeret satu berkas ke aplikasi lain. Baru kembali setelah tombol mouse-nya dilepas.
pub fn drag_out(window: Handle, path: &str) -> Result<()> {
    let d = desk().ok_or(Error)?;
    let (x, me, selection) = (&d.x, window.0 as u32, d.x.atom("XdndSelection"));
    let _ = x.conn.set_selection_owner(me, selection, CURRENT_TIME);
    x.set_atoms(me, "XdndTypeList", &[LIST, "text/plain"]);
    let mask = EventMask::POINTER_MOTION | EventMask::BUTTON_RELEASE;
    let hand = d.hand();
    let _ = x.conn.ungrab_pointer(CURRENT_TIME);
    let grabbed = x.conn.grab_pointer(false, x.root, mask, GrabMode::ASYNC, GrabMode::ASYNC, x11rb::NONE, hand, CURRENT_TIME).ok().and_then(|c| c.reply().ok());
    if grabbed.is_none_or(|g| g.status != GrabStatus::SUCCESS) {
        return Err(Error);
    }
    let (mut over, mut ready, mut waiting) = (None::<(u32, u32)>, false, false);
    let position = |to: u32, at: (i32, i32), time: u32| send(x, to, to, "XdndPosition", [me, 0, (at.0 as u32) << 16 | at.1 as u32 & 0xFFFF, time, x.atom("XdndActionCopy")]);
    // Setelah dilepas masih ditunggu sebentar, karena isinya baru diminta saat itu.
    let (mut until, mut dropped) = (Instant::now() + Duration::from_secs(120), false);
    while Instant::now() < until {
        let Ok(Some(e)) = x.conn.poll_for_event() else {
            std::thread::sleep(Duration::from_millis(4));
            continue;
        };
        match e {
            Event::MotionNotify(e) if !dropped => {
                let at = (e.root_x as i32, e.root_y as i32);
                let now = aware(x).filter(|n| n.0 != me);
                if now.map(|n| n.0) != over.map(|o| o.0) {
                    if let Some((old, _)) = over {
                        send(x, old, old, "XdndLeave", [me, 0, 0, 0, 0]);
                    }
                    if let Some((new, version)) = now {
                        send(x, new, new, "XdndEnter", [me, version << 24, x.atom(LIST), x.atom("text/plain"), 0]);
                    }
                    (over, ready, waiting) = (now, false, false);
                }
                // Letak berikutnya baru dikirim setelah yang sebelumnya dijawab.
                if let Some((to, _)) = over.filter(|_| !waiting) {
                    position(to, at, e.time);
                    waiting = true;
                }
            }
            Event::ButtonRelease(e) if !dropped => {
                let _ = x.conn.ungrab_pointer(CURRENT_TIME);
                dropped = true;
                until = Instant::now() + Duration::from_secs(3);
                match over {
                    Some((to, _)) if ready => send(x, to, to, "XdndDrop", [me, 0, e.time, 0, 0]),
                    other => {
                        if let Some((to, _)) = other {
                            send(x, to, to, "XdndLeave", [me, 0, 0, 0, 0]);
                        }
                        break;
                    }
                }
            }
            Event::ClientMessage(e) if e.type_ == x.atom("XdndStatus") => {
                let data = e.data.as_data32();
                if over.is_some_and(|o| o.0 == data[0]) {
                    (ready, waiting) = (data[1] & 1 != 0, false);
                }
            }
            Event::ClientMessage(e) if e.type_ == x.atom("XdndFinished") => break,
            Event::SelectionRequest(e) if e.selection == selection => answer(x, &e, path),
            other => d.later(other),
        }
    }
    let _ = x.conn.ungrab_pointer(CURRENT_TIME);
    let _ = x.conn.flush();
    Ok(())
}
/// Memberikan alamat berkasnya ke aplikasi yang memintanya.
fn answer(x: &Server, e: &SelectionRequestEvent, path: &str) {
    let text = if e.target == x.atom(LIST) { Some(uri(path) + "\r\n") } else if e.target == x.atom("text/plain") { Some(path.to_owned()) } else { None };
    let property = if e.property == 0 { e.target } else { e.property };
    if let Some(text) = &text {
        let _ = x.conn.change_property(PropMode::REPLACE, e.requestor, property, e.target, 8, text.len() as u32, text.as_bytes());
    }
    let back = SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: e.time, requestor: e.requestor, selection: e.selection, target: e.target, property: if text.is_some() { property } else { 0 } };
    let _ = x.conn.send_event(false, e.requestor, EventMask::NO_EVENT, back);
    let _ = x.conn.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daftar_alamat_berkas() {
        let list = "# dari pengelola berkas\r\nfile:///home/ani/foto%20liburan.jpg\r\nfile://komputer/tmp/%C3%A9.txt\r\nhttps://contoh.id\r\n";
        assert_eq!(paths(list), ["/home/ani/foto liburan.jpg", "/tmp/é.txt"]);
        assert_eq!(uri("/tmp/é a.txt"), "file:///tmp/%C3%A9%20a.txt");
        assert_eq!(paths(&uri("/tmp/100% é.txt")), ["/tmp/100% é.txt"]);
        assert_eq!(decoded("%zz%4"), "%zz%4", "yang bukan angka dibiarkan");
    }
}
