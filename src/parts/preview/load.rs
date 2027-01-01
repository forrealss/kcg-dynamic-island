//! Membaca isi berkas untuk pratinjaunya, di thread sendiri.
use super::{markdown::Document, text::Laid};
use crate::{
    clock,
    core::{
        preview::{self, Kind, extension, is_prose, is_video, size},
        script,
        search::decimal::Dec,
    },
    gfx::{Gfx, Picture},
    lang::{f, t},
    news::{Link, News},
    win::{icons, images, pdf::Pdf, region},
};
use std::{
    fs::File,
    io::{self, ErrorKind, Read},
    os::windows::fs::MetadataExt,
    path::Path,
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, Instant, UNIX_EPOCH},
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

/// Ruang paling besar untuk isinya, tanpa skala, dan skala layarnya.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub w: f32,
    pub h: f32,
    pub k: f32,
}

pub enum Body {
    /// Ikon besar dan keterangan, untuk berkas yang isinya tidak bisa ditampilkan; yang bertanda benar ditulis tebal.
    Card(Option<Picture>, Vec<(String, bool)>),
    Photo(Picture),
    Text(Laid),
    Markdown(Document),
    /// Perbandingan tinggi tiap halaman, dan tempat meminta gambar halamannya: nomor dan lebar piksel.
    Pdf(Vec<f32>, Sender<(usize, u32)>),
    Media { video: bool, icon: Option<Picture> },
    /// Nama dan ukuran isinya, dan berapa yang tidak ditampilkan.
    Archive(Vec<(String, String)>, usize),
}

pub struct Loaded {
    pub serial: u64,
    pub body: Body,
    pub w: f32,
    pub h: f32,
    pub detail: String,
}
/// Gambar satu halaman PDF.
pub struct Page(pub u64, pub usize, pub Picture);

type Content = (Body, f32, f32, String);

const MOST_TEXT: u64 = 200_000;
/// Isi arsip yang ditampilkan.
const MOST_FILES: usize = 400;
/// Berkas OneDrive yang belum diunduh: membacanya akan mengunduh diam-diam.
const IN_CLOUD: u32 = 0x40_0000;

pub fn start(path: String, room: Room, serial: u64, link: Link) {
    std::thread::spawn(move || {
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        let send = |news: Box<dyn std::any::Any + Send>| link.send(News::Part("pratinjau", news));
        let (content, pdf) = open(&path, room);
        let (body, w, h, detail) = content;
        send(Box::new(Loaded { serial, body, w, h, detail }));
        // Halaman PDF digambar saat diminta, selama pratinjaunya masih terbuka.
        if let Some((pdf, from)) = pdf {
            while let Some((i, width)) = newest(&from) {
                if let Ok(p) = pdf.render(i, width) {
                    send(Box::new(Page(serial, i, p)));
                }
            }
        }
    });
}

/// Halaman yang terakhir diminta didahulukan, karena itulah yang sedang dilihat. None setelah pratinjaunya ditutup.
fn newest(from: &Receiver<(usize, u32)>) -> Option<(usize, u32)> {
    thread_local!(static WAITING: std::cell::RefCell<Vec<(usize, u32)>> = const { std::cell::RefCell::new(vec![]) });
    WAITING.with_borrow_mut(|all| {
        if all.is_empty() {
            all.push(from.recv().ok()?);
        }
        all.extend(from.try_iter());
        all.pop()
    })
}

type Served = Option<(Pdf, Receiver<(usize, u32)>)>;

pub fn open(path: &str, room: Room) -> (Content, Served) {
    match read(path, room) {
        Ok(done) => done,
        Err(e) => {
            let why = if e.kind() == ErrorKind::PermissionDenied { "Berkas ini tidak boleh dibaca oleh akun Anda." } else { "Isinya tidak bisa ditampilkan." };
            (card(path, vec![t(why)]), None)
        }
    }
}

fn read(path: &str, room: Room) -> io::Result<(Content, Served)> {
    let info = std::fs::metadata(path)?;
    if info.is_dir() {
        return Ok((folder(path)?, None));
    }
    if info.file_attributes() & IN_CLOUD != 0 {
        return Ok((card(path, vec![t("Berkas ini masih di cloud. Buka untuk mengunduhnya.")]), None));
    }
    let long = info.len();
    let mut kind = preview::kind(path);
    if kind == Kind::Other && long > 0 && preview::looks_text(&first(path, 4096)?) {
        kind = Kind::Text;
    }
    let broken = || io::Error::from(ErrorKind::InvalidData);
    let content = match kind {
        Kind::Image if long < 150_000_000 => match images::photo(&std::fs::read(path)?, ((room.w * room.k) as f64, (room.h * room.k) as f64)) {
            Ok(p) => {
                let (w, h) = p.shown;
                (Body::Photo(icons::picture(w, h, p.pixels)), w as f32 / room.k, h as f32 / room.k, format!("{} × {}  ·  {}", p.size.0, p.size.1, bytes(long)))
            }
            Err(_) => card(path, vec![]),
        },
        Kind::Text => {
            let text = script::decode(&first(path, MOST_TEXT)?);
            let detail = bytes(long) + &if long > MOST_TEXT { format!("  ·  {}", t("bagian awalnya saja")) } else { String::new() };
            let g = Gfx::new().map_err(io::Error::other)?;
            if extension(path) == "md" && text.len() < 60_000 {
                let w = fit(760.0, room.w);
                (Body::Markdown(Document::new(&g, &text, (w, room.h))), w, room.h, detail)
            } else {
                let prose = is_prose(path);
                let w = fit(if prose { 700.0 } else { 860.0 }, room.w);
                (Body::Text(Laid::new(&g, text, prose, (w, room.h), room.k)), w, room.h, detail)
            }
        }
        Kind::Document => {
            let text = script::read(path, &std::fs::read(path)?).map_err(|_| broken())?;
            let detail = format!("{}  ·  {}", counted("{0} kata", script::words(&text) as u64), bytes(long));
            let g = Gfx::new().map_err(io::Error::other)?;
            let w = fit(700.0, room.w);
            (Body::Text(Laid::new(&g, text, true, (w, room.h), room.k)), w, room.h, detail)
        }
        Kind::Pdf => {
            let pdf = Pdf::open(path).map_err(io::Error::other)?;
            let count = pdf.count();
            let first = pdf.ratio(0);
            let ratios = (0..count).map(|i| if count <= 200 { pdf.ratio(i) } else { first }).collect();
            let (to, from) = channel();
            let detail = format!("{}  ·  {}", f("{0} halaman", &[&count]), bytes(long));
            return Ok(((Body::Pdf(ratios, to), room.w.min(780.0), room.h, detail), Some((pdf, from))));
        }
        Kind::Media => {
            let video = is_video(path);
            let icon = if video { None } else { icons::describe(path, 192).0 };
            (Body::Media { video, icon }, if video { 720.0 } else { 440.0 }, if video { 460.0 } else { 200.0 }, bytes(long))
        }
        Kind::Archive => {
            let all = preview::listing(&mut File::open(path)?).ok_or_else(broken)?;
            let count = all.len();
            let lines: Vec<(String, String)> = all.into_iter().take(MOST_FILES).map(|(name, n)| (name, bytes(n))).collect();
            let tall = lines.len() as f32 * 26.0 + 40.0;
            (Body::Archive(lines, count.saturating_sub(MOST_FILES)), 640.0, tall.min(room.h), format!("{}  ·  {}", f("{0} berkas", &[&count]), bytes(long)))
        }
        _ => card(path, vec![]),
    };
    Ok((content, None))
}

/// Lebar yang benar-benar didapat jendelanya.
pub fn fit(w: f32, most: f32) -> f32 {
    w.max(480.0).min(most)
}

fn first(path: &str, most: u64) -> io::Result<Vec<u8>> {
    let mut all = vec![];
    File::open(path)?.take(most).read_to_end(&mut all)?;
    Ok(all)
}
fn bytes(n: u64) -> String {
    size(n, &region::numbers().point)
}
/// Bentuk jamaknya menurut angkanya, lalu angkanya ditulis dengan pemisah ribuan.
fn counted(pattern: &str, n: u64) -> String {
    f(pattern, &[&n]).replacen(&n.to_string(), &Dec::whole(n).show(0, 0, &region::numbers(), true), 1)
}

fn folder(path: &str) -> io::Result<Content> {
    let until = Instant::now() + Duration::from_millis(1500); // folder raksasa cukup dihitung sebagian
    let (mut waiting, mut total, mut whole) = (vec![Path::new(path).to_owned()], 0, true);
    let items = std::fs::read_dir(path)?.take(100_000).count() as u64;
    'all: while let Some(dir) = waiting.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            // Tautan ke folder lain tidak diikuti, supaya tidak berputar-putar.
            if m.file_attributes() & 0x400 != 0 {
                continue;
            }
            if m.is_dir() { waiting.push(e.path()) } else { total += m.len() }
            if Instant::now() > until {
                whole = false;
                break 'all;
            }
        }
    }
    let size = if whole { bytes(total) } else { f("lebih dari {0}", &[&bytes(total)]) };
    Ok(card(path, vec![counted("{0} item", items), size]))
}

fn card(path: &str, notes: Vec<String>) -> Content {
    let (icon, kind) = icons::describe(path, 256);
    let mut lines = vec![(kind, true)];
    lines.extend(notes.into_iter().map(|n| (n, false)));
    if let Ok(info) = std::fs::metadata(path) {
        if info.is_file() {
            lines.push((bytes(info.len()), false));
        }
        if let Some(at) = info.modified().ok().and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64 + clock::offset()) {
            lines.push((f("Diubah {0}", &[&format!("{}, {}", region::date(at, "d MMMM yyyy"), clock::hm(at))]), false));
        }
    }
    lines.retain(|l| !l.0.is_empty());
    (Body::Card(icon, lines), 500.0, 184.0, String::new())
}

/// Kartu untuk video atau suara yang tidak bisa diputar.
pub fn failed(path: &str) -> (Body, f32, f32) {
    let (body, w, h, _) = card(path, vec![t("Windows tidak punya pemutar untuk format ini.")]);
    (body, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jumlah_besar_diberi_pemisah_ribuan() {
        assert_eq!([0, 12, 1234].map(|n| counted("{0} kata", n)), ["0 kata", "12 kata", "1.234 kata"]);
    }

    #[test]
    fn berkas_yang_tidak_bisa_dibaca_menjadi_kartu() {
        let room = Room { w: 900.0, h: 700.0, k: 1.0 };
        let ((body, w, h, _), pdf) = open(r"C:\tidak\ada\laporan.pdf", room);
        let Body::Card(_, lines) = body else { panic!() };
        assert!((w, h) == (500.0, 184.0) && pdf.is_none() && lines.iter().any(|l| l.0 == "Isinya tidak bisa ditampilkan."));
    }
}
