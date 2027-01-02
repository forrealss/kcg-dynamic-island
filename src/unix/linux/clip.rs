//! Papan klip X11: mendengar perubahannya, membaca, dan memilikinya. Isinya hanya di memori, tidak pernah ditulis ke disk atau log.
//!
//! Di X11 isinya tetap dipegang aplikasi yang menyalin dan dikirim langsung ke yang menempel. Karena itu salinan milik KCG Notch
//! dilayani sebuah thread selama KCG Notch berjalan, sedangkan yang membaca memakai sambungan sementara.
use super::{
    keymap::Keymap,
    tools,
    x11::{Server, side},
};
use crate::{
    news::{Link, News},
    win::{images, keys::*, window::Handle},
};
pub use crate::shared::clip::*;
use std::{
    io::Cursor,
    os::fd::AsRawFd,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, Sender, channel},
    },
    thread::spawn,
    time::{Duration, Instant},
};
use x11rb::{
    COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE,
    connection::Connection as _,
    protocol::{
        Event,
        xfixes::{ConnectionExt as _, SelectionEventMask},
        xproto::{ConnectionExt as _, *},
        xtest::ConnectionExt as _,
    },
    wrapper::ConnectionExt as _,
};

/// Lebih besar dari ini tidak dicatat, misalnya foto panorama puluhan megapiksel.
const MOST_PIXELS: u64 = 40_000_000;
const MOST_BYTES: usize = 200 << 20;
/// Yang lebih panjang dari ini dikirim sepotong-sepotong, karena panjang satu permintaan dibatasi server.
const PIECE: usize = 1 << 18;
const CLIPBOARD: &str = "CLIPBOARD";
/// Penanda yang dipasang pengelola kata sandi agar isinya tidak dicatat.
const SECRET: &str = "x-kde-passwordManagerHint";
const FILES: &str = "text/uri-list";
/// Nama bentuk teks, yang paling baik lebih dulu.
const TEXTS: [&str; 5] = ["UTF8_STRING", "text/plain;charset=utf-8", "text/plain", "TEXT", "STRING"];
const IMAGES: [&str; 5] = ["image/png", "image/bmp", "image/jpeg", "image/webp", "image/gif"];

/// Jendela yang tidak pernah tampil, untuk mengirim dan menerima isinya.
fn blank(x: &Server) -> Option<u32> {
    let (id, set) = (x.conn.generate_id().ok()?, CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE));
    x.conn.create_window(COPY_DEPTH_FROM_PARENT, id, x.root, -10, -10, 1, 1, 0, WindowClass::INPUT_OUTPUT, COPY_FROM_PARENT, &set).ok()?.check().ok()?;
    Some(id)
}

// ---------------------------------------------------------------- memiliki dan mendengar

/// Dikabari setiap kali papan klip berubah, selama nilai ini hidup.
pub struct Listener(u64);
impl Listener {
    pub fn new(link: Link, owner: &'static str) -> Option<Listener> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Relaxed);
        order(Order::Hear(id, link, owner)).then_some(Listener(id))
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        order(Order::Deaf(self.0));
    }
}

#[derive(Clone)]
enum Goods {
    Text(Arc<Vec<u8>>),
    Image(Arc<Vec<u8>>),
}
enum Order {
    Own(Goods, Sender<bool>),
    Hear(u64, Link, &'static str),
    Deaf(u64),
}
/// Mengirim perintah ke thread pemegangnya, lalu membangunkannya lewat kejadian di jendelanya.
fn order(o: Order) -> bool {
    static KEEPER: OnceLock<Option<(u32, Sender<Order>)>> = OnceLock::new();
    let start = || {
        let x = Server::open().filter(|_| !cfg!(test))?;
        let window = blank(&x)?;
        let (to, from) = channel();
        spawn(move || Keeper { x, window, goods: None, since: 0, ears: vec![], sending: vec![] }.run(&from));
        Some((window, to))
    };
    let Some(((window, to), x)) = KEEPER.get_or_init(start).as_ref().zip(side()) else { return false };
    let sent = to.send(o).is_ok();
    let _ = x.conn.send_event(false, *window, EventMask::NO_EVENT, ClientMessageEvent::new(32, *window, x.atom("KCGNOTCH_PERINTAH"), [0u32; 5]));
    let _ = x.conn.flush();
    sent
}
fn own(goods: Goods) -> bool {
    let (to, done) = channel();
    order(Order::Own(goods, to)) && done.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
}

/// Isi panjang yang sedang dikirim sepotong-sepotong; potongan berikutnya menyusul setelah penerimanya menghapus yang lama.
struct Sending {
    to: u32,
    property: u32,
    kind: u32,
    bytes: Arc<Vec<u8>>,
    at: usize,
}
struct Keeper {
    x: Server,
    window: u32,
    goods: Option<Goods>,
    /// Waktu server saat isinya mulai dipegang.
    since: u32,
    ears: Vec<(u64, Link, &'static str)>,
    sending: Vec<Sending>,
}
impl Keeper {
    fn run(mut self, orders: &Receiver<Order>) {
        // Versinya harus disepakati dulu di tiap sambungan.
        let _ = self.x.conn.xfixes_query_version(5, 0).ok().and_then(|c| c.reply().ok());
        let clipboard = self.x.atom(CLIPBOARD);
        let _ = self.x.conn.xfixes_select_selection_input(self.window, clipboard, SelectionEventMask::SET_SELECTION_OWNER);
        let _ = self.x.conn.flush();
        while let Ok(e) = self.x.conn.wait_for_event() {
            match e {
                Event::ClientMessage(_) => orders.try_iter().for_each(|o| self.obey(o)),
                Event::SelectionRequest(e) => self.answer(&e),
                // Kabarnya bisa terlambat, yaitu setelah papan klipnya dipegang lagi.
                Event::SelectionClear(e) if e.selection == clipboard && !self.holds() => self.goods = None,
                Event::PropertyNotify(e) if e.state == Property::DELETE => self.more(e.window, e.atom),
                Event::XfixesSelectionNotify(e) if e.owner != NONE => {
                    if e.owner == self.window {
                        self.since = e.selection_timestamp;
                    }
                    self.ears.iter().for_each(|(_, link, owner)| link.send(News::Part(owner, Box::new(Changed))));
                }
                _ => {}
            }
            let _ = self.x.conn.flush();
        }
    }
    fn holds(&self) -> bool {
        self.x.conn.get_selection_owner(self.x.atom(CLIPBOARD)).ok().and_then(|c| c.reply().ok()).is_some_and(|r| r.owner == self.window)
    }
    fn obey(&mut self, o: Order) {
        match o {
            Order::Hear(id, link, owner) => self.ears.push((id, link, owner)),
            Order::Deaf(id) => self.ears.retain(|e| e.0 != id),
            Order::Own(goods, done) => {
                let _ = self.x.conn.set_selection_owner(self.window, self.x.atom(CLIPBOARD), CURRENT_TIME);
                let good = self.holds();
                if good {
                    self.goods = Some(goods);
                }
                let _ = done.send(good);
            }
        }
    }
    fn answer(&mut self, e: &SelectionRequestEvent) {
        let property = if e.property == NONE { e.target } else { e.property };
        let good = e.selection == self.x.atom(CLIPBOARD) && self.goods.is_some() && if e.target == self.x.atom("MULTIPLE") { self.several(e.requestor, property) } else { self.give(e.requestor, e.target, property) };
        let notice = SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: e.time, requestor: e.requestor, selection: e.selection, target: e.target, property: if good { property } else { NONE } };
        let _ = self.x.conn.send_event(false, e.requestor, EventMask::NO_EVENT, notice);
    }
    /// Beberapa bentuk sekaligus: pasangan bentuk dan tempatnya. Yang tidak bisa diberikan ditandai kosong.
    fn several(&mut self, to: u32, property: u32) -> bool {
        let ask = self.x.conn.get_property(false, to, property, AtomEnum::ANY, 0, 64).ok().and_then(|c| c.reply().ok());
        let Some(mut pairs) = ask.as_ref().and_then(|r| r.value32()).map(Iterator::collect::<Vec<u32>>) else { return false };
        for p in pairs.chunks_exact_mut(2) {
            if !self.give(to, p[0], p[1]) {
                p[1] = NONE;
            }
        }
        let _ = self.x.conn.change_property32(PropMode::REPLACE, to, property, self.x.atom("ATOM_PAIR"), &pairs);
        true
    }
    /// Menaruh isinya dalam bentuk ini di jendela yang meminta; salah bila bentuknya tidak ada.
    fn give(&mut self, to: u32, target: u32, property: u32) -> bool {
        let Some(goods) = self.goods.clone().filter(|_| property != NONE) else { return false };
        let names: &[&str] = if let Goods::Text(_) = goods { &TEXTS } else { &IMAGES[..1] };
        let all: Vec<u32> = names.iter().map(|n| self.x.atom(n)).collect();
        if target == self.x.atom("TARGETS") {
            let more = ["TARGETS", "TIMESTAMP", "MULTIPLE"].map(|n| self.x.atom(n));
            return self.x.conn.change_property32(PropMode::REPLACE, to, property, AtomEnum::ATOM, &[&all[..], &more].concat()).is_ok();
        }
        if target == self.x.atom("TIMESTAMP") {
            return self.x.conn.change_property32(PropMode::REPLACE, to, property, AtomEnum::INTEGER, &[self.since]).is_ok();
        }
        let Some(name) = all.iter().position(|a| *a == target).map(|i| names[i]) else { return false };
        let (bytes, kind) = match (goods, name) {
            (Goods::Text(t), "STRING") => (Arc::new(latin(&t)), target),
            (Goods::Text(t), "TEXT") => (t, self.x.atom("UTF8_STRING")),
            (Goods::Text(b) | Goods::Image(b), _) => (b, target),
        };
        if bytes.len() <= PIECE {
            return self.x.conn.change_property8(PropMode::REPLACE, to, property, kind, &bytes).is_ok();
        }
        let _ = self.x.conn.change_window_attributes(to, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE));
        let incr = self.x.atom("INCR");
        let _ = self.x.conn.change_property32(PropMode::REPLACE, to, property, incr, &[bytes.len() as u32]);
        // Penerima yang berhenti di tengah jalan tidak memberi kabar; cukup beberapa yang terakhir yang diingat.
        self.sending.retain(|s| (s.to, s.property) != (to, property));
        if self.sending.len() >= 8 {
            self.sending.remove(0);
        }
        self.sending.push(Sending { to, property, kind, bytes, at: 0 });
        true
    }
    fn more(&mut self, to: u32, property: u32) {
        let Some(i) = self.sending.iter().position(|s| (s.to, s.property) == (to, property)) else { return };
        let s = &mut self.sending[i];
        let part = &s.bytes[s.at..(s.at + PIECE).min(s.bytes.len())];
        // Potongan kosong menandai akhirnya.
        let _ = self.x.conn.change_property8(PropMode::REPLACE, to, property, s.kind, part);
        s.at += part.len();
        if part.is_empty() {
            self.sending.remove(i);
            if self.sending.iter().all(|s| s.to != to) {
                let _ = self.x.conn.change_window_attributes(to, &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT));
            }
        }
    }
}
/// Untuk aplikasi lama yang hanya mengenal huruf Eropa Barat.
fn latin(text: &[u8]) -> Vec<u8> {
    String::from_utf8_lossy(text).chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect()
}

pub fn write_text(_owner: Handle, text: &str) -> bool {
    own(Goods::Text(Arc::new(text.replace("\r\n", "\n").into_bytes())))
}
/// `px` BGRA, baris atas lebih dulu.
pub fn write_image(_owner: Handle, size: (u32, u32), px: &[u8]) -> bool {
    !cfg!(test) && images::png(size, px).is_ok_and(|png| own(Goods::Image(Arc::new(png))))
}
/// Menyalin gambar dari riwayat. `done` menerima berhasil tidaknya.
pub fn write_png(_owner: Handle, png: Arc<Vec<u8>>, done: impl FnOnce(bool) + Send + 'static) {
    spawn(move || done(own(Goods::Image(png))));
}

// ---------------------------------------------------------------- membaca

/// Yang menyalin bisa lambat atau macet, jadi setiap penantian dibatasi.
struct Reader {
    x: Server,
    window: u32,
    patience: Duration,
}
impl Reader {
    fn open(patience: u64) -> Option<Reader> {
        let x = Server::open().filter(|_| !cfg!(test))?;
        Some(Reader { window: blank(&x)?, x, patience: Duration::from_millis(patience) })
    }
    fn next(&self, until: Instant) -> Option<Event> {
        loop {
            if let Some(e) = self.x.conn.poll_for_event().ok()? {
                return Some(e);
            }
            let left = until.checked_duration_since(Instant::now())?;
            let mut wait = libc::pollfd { fd: self.x.conn.stream().as_raw_fd(), events: libc::POLLIN, revents: 0 };
            unsafe { libc::poll(&mut wait, 1, left.as_millis() as i32 + 1) };
        }
    }
    /// Isi papan klip dalam bentuk ini, beserta jenisnya.
    fn get(&self, name: &str) -> Option<GetPropertyReply> {
        let (target, place) = (self.x.atom(name), self.x.atom("KCGNOTCH_ISI"));
        self.x.conn.convert_selection(self.window, self.x.atom(CLIPBOARD), target, place, CURRENT_TIME).ok()?;
        self.x.conn.flush().ok()?;
        let until = Instant::now() + self.patience;
        loop {
            if let Event::SelectionNotify(e) = self.next(until)?
                && e.target == target
            {
                if e.property == NONE {
                    return None;
                }
                break;
            }
        }
        let mut whole = self.take(place)?;
        if whole.type_ != self.x.atom("INCR") {
            return Some(whole);
        }
        whole.value.clear();
        loop {
            let until = Instant::now() + self.patience;
            while !matches!(self.next(until)?, Event::PropertyNotify(e) if e.atom == place && e.state == Property::NEW_VALUE) {}
            let part = self.take(place)?;
            (whole.type_, whole.format) = (part.type_, part.format);
            if part.value.is_empty() {
                return Some(whole);
            }
            whole.value.extend(part.value);
            if whole.value.len() > MOST_BYTES {
                return None;
            }
        }
    }
    /// Membaca sekaligus menghapusnya, yang juga meminta potongan berikutnya.
    fn take(&self, place: u32) -> Option<GetPropertyReply> {
        let reply = self.x.conn.get_property(true, self.window, place, AtomEnum::ANY, 0, u32::MAX / 4).ok()?.reply().ok()?;
        self.x.conn.flush().ok()?;
        Some(reply)
    }
    /// Semua bentuk yang ditawarkan.
    fn targets(&self) -> Vec<u32> {
        self.get("TARGETS").and_then(|r| r.value32().map(Iterator::collect)).unwrap_or_default()
    }
    fn text(&self, offered: &[u32]) -> Option<String> {
        let name = TEXTS.iter().find(|t| offered.contains(&self.x.atom(t)))?;
        let r = self.get(name)?;
        let text = if r.type_ == u32::from(AtomEnum::STRING) { r.value.iter().map(|b| *b as char).collect() } else { String::from_utf8_lossy(&r.value).into_owned() };
        Some(text.trim_end_matches('\0').replace("\r\n", "\n"))
    }
    fn files(&self, offered: &[u32]) -> Vec<String> {
        if offered.contains(&self.x.atom(FILES)) { self.get(FILES).map(|r| paths(&String::from_utf8_lossy(&r.value))).unwrap_or_default() } else { vec![] }
    }
    /// Yang boleh masuk riwayat: teks, atau gambar yang tidak terlalu besar.
    fn content(&self, images: bool) -> Option<Copied> {
        let offered = self.targets();
        let has = |name: &&&str| offered.contains(&self.x.atom(name));
        if has(&&SECRET) && self.get(SECRET).is_none_or(|r| r.value.starts_with(b"secret")) {
            return None;
        }
        // Berkas yang disalin di pengelola berkas tetap berkas, bukan teks atau gambar.
        if !self.files(&offered).is_empty() {
            return None;
        }
        if TEXTS.iter().any(|t| has(&t)) {
            return self.text(&offered).map(Copied::Text);
        }
        let bytes = self.get(IMAGES.iter().filter(|_| images).find(has)?)?.value;
        let (w, h) = image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format().ok()?.into_dimensions().ok()?;
        if u64::from(w) * u64::from(h) > MOST_PIXELS {
            return None;
        }
        let p = images::photo(&bytes, (f64::INFINITY, f64::INFINITY)).ok()?;
        pack(p.shown, p.pixels).map(Copied::Image)
    }
}
/// Berkas di dalam daftar alamat; baris berawalan # hanya keterangan.
fn paths(list: &str) -> Vec<String> {
    list.lines().filter(|l| !l.starts_with('#')).filter_map(tools::path_of).collect()
}

/// Membaca isi yang baru disalin di thread sendiri.
pub fn read(link: Link, owner: &'static str, images: bool) {
    spawn(move || {
        if let Some(copied) = Reader::open(3000).and_then(|r| r.content(images)) {
            link.send(News::Part(owner, Box::new(copied)));
        }
    });
}
/// Berkas yang disalin di pengelola berkas, atau alamat berkas dalam teksnya.
pub fn files(_owner: Handle) -> Vec<String> {
    let Some(r) = Reader::open(800) else { return vec![] };
    let offered = r.targets();
    let listed = r.files(&offered);
    if !listed.is_empty() {
        return listed;
    }
    r.text(&offered).map(|t| t.lines().map(|l| tools::path_of(l).unwrap_or_else(|| l.to_owned())).collect()).unwrap_or_default()
}
/// Teks di papan klip sekarang.
pub fn text() -> String {
    Reader::open(800).and_then(|r| r.text(&r.targets())).unwrap_or_default()
}

/// Menekan beberapa tombol bersamaan di aplikasi yang sedang aktif, lalu melepasnya dari yang terakhir.
pub fn press(keys: &[VIRTUAL_KEY]) {
    let Some(x) = side() else { return };
    let map = Keymap::read(x);
    // Papan ketiknya hanya mengenal tombol kiri dan kanan.
    let real = |k: &VIRTUAL_KEY| match *k {
        VK_CONTROL => VK_LCONTROL,
        VK_SHIFT => VK_LSHIFT,
        VK_MENU => VK_LMENU,
        k => k,
    };
    let Some(codes) = keys.iter().map(|k| map.codes(real(k)).first().copied()).collect::<Option<Vec<u8>>>() else { return };
    let send = |kind: u8, code: u8| drop(x.conn.xtest_fake_input(kind, code, 0, NONE, 0, 0, 0));
    codes.iter().for_each(|c| send(KEY_PRESS_EVENT, *c));
    codes.iter().rev().for_each(|c| send(KEY_RELEASE_EVENT, *c));
    let _ = x.conn.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daftar_berkas_dan_huruf_lama() {
        assert_eq!(paths("# dari pengelola berkas\r\nfile:///home/a/Foto%201.png\r\nhttps://contoh.id/a\r\nfile:///b\r\n"), ["/home/a/Foto 1.png", "/b"]);
        assert_eq!(latin("é日!".as_bytes()), [0xE9, b'?', b'!']);
    }

    #[test]
    fn tes_tidak_menyentuh_papan_klip() {
        assert!(!write_text(Handle(0), "a") && text().is_empty() && files(Handle(0)).is_empty() && !write_image(Handle(0), (1, 1), &[0; 4]));
    }
}
