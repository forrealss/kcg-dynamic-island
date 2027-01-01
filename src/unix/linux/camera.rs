//! Membaca gambar kamera hanya di memori, lewat V4L2. Kamera menyala selama `Camera` hidup.
pub use crate::shared::camera::*;
use crate::{
    news::{Link, News},
    win::images,
};
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread::spawn,
};

pub struct Camera {
    stop: Arc<AtomicBool>,
    /// Gambar terakhir belum sempat dipakai, jadi yang baru dilewati.
    pub pending: Arc<AtomicBool>,
}
impl Camera {
    pub fn start(link: Link) -> Camera {
        let (stop, pending) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let camera = Camera { stop: stop.clone(), pending: pending.clone() };
        spawn(move || {
            let send = |seen: Seen| link.send(News::Part("warna", Box::new(seen)));
            let stream = match open() {
                Ok(s) => s,
                Err(state) => return send(Seen::State(state)),
            };
            if !stop.load(Relaxed) {
                send(Seen::State(State::Running));
            }
            let mut id = crate::clock::unix_ms() as u64 ^ 0x3C3C_0000_0000;
            while !stop.load(Relaxed) {
                let Ok(raw) = stream.next() else { return send(Seen::State(State::NoCamera)) };
                // Selama gambar sebelumnya belum dipakai, yang baru tidak perlu diubah dulu.
                if let Some(raw) = raw.filter(|_| !pending.load(Relaxed))
                    && let Some((w, h, px)) = stream.decode(raw)
                {
                    pending.store(true, Relaxed);
                    id += 1;
                    send(prepare(&px, w, h, id));
                }
            }
        });
        camera
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// Kamera pertama yang mau memberi gambar.
fn open() -> Result<Stream, State> {
    if cfg!(test) {
        return Err(State::NoCamera);
    }
    let mut state = State::NoCamera;
    let mut all: Vec<_> = fs::read_dir("/dev").into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("video"))).collect();
    all.sort();
    for device in all {
        match Stream::open(&device) {
            Ok(Some(s)) => return Ok(s),
            Ok(None) => {}
            Err(e) => match e.raw_os_error() {
                Some(libc::EACCES | libc::EPERM) => state = State::Denied,
                Some(libc::EBUSY) => state = State::Busy,
                _ => {}
            },
        }
    }
    Err(state)
}

// Nomor perintah dan letak isinya mengikuti linux/videodev2.h untuk prosesor 64 bit.
const QUERY_CAP: u32 = 0x8068_5600;
const SET_FORMAT: u32 = 0xC0D0_5605;
const REQUEST: u32 = 0xC014_5608;
const QUERY: u32 = 0xC058_5609;
const QUEUE: u32 = 0xC058_560F;
const DEQUEUE: u32 = 0xC058_5611;
const ON: u32 = 0x4004_5612;
const OFF: u32 = 0x4004_5613;
const YUYV: u32 = u32::from_le_bytes(*b"YUYV");
const MJPEG: u32 = u32::from_le_bytes(*b"MJPG");

fn order(file: &File, what: u32, data: &mut [u32]) -> io::Result<()> {
    // Setiap perintahnya menulis paling banyak sebesar ukuran yang tercatat di nomornya.
    debug_assert!(data.len() * 4 >= (what >> 16 & 0x3FFF) as usize);
    if unsafe { libc::ioctl(file.as_raw_fd(), what as _, data.as_mut_ptr()) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}
/// Keterangan satu penampung gambar, berukuran 88 byte.
#[repr(C, align(8))]
struct Slot([u32; 22]);
impl Slot {
    fn new(index: u32) -> Slot {
        let mut b = [0; 22];
        // Jenis 1 menangkap gambar, memori 1 dipetakan bersama penggeraknya.
        (b[0], b[1], b[15]) = (index, 1, 1);
        Slot(b)
    }
}

/// Kamera yang sedang mengirim gambar.
struct Stream {
    file: File,
    slots: Vec<(*mut libc::c_void, usize)>,
    w: usize,
    h: usize,
    stride: usize,
    packed: bool,
}
// Penampungnya hanya dipakai thread yang membukanya.
impl Stream {
    /// None bila perangkatnya bukan kamera, atau formatnya tidak dikenal.
    fn open(device: &Path) -> io::Result<Option<Stream>> {
        let file = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(device)?;
        let mut about = [0u32; 26];
        order(&file, QUERY_CAP, &mut about)?;
        // Satu kamera bisa punya beberapa perangkat; yang lain hanya berisi keterangan.
        let can = if about[21] >> 31 != 0 { about[22] } else { about[21] };
        if can & 0x0400_0001 != 0x0400_0001 {
            return Ok(None);
        }
        // Resolusi kecil sudah cukup untuk membaca warna dan jauh lebih hemat.
        let mut chosen = None;
        for kind in [YUYV, MJPEG] {
            let mut f = Format([0; 52]);
            (f.0[0], f.0[2], f.0[3], f.0[4], f.0[5]) = (1, 640, 480, kind, 1);
            order(&file, SET_FORMAT, &mut f.0)?;
            if f.0[4] == kind {
                chosen = Some((f.0[2] as usize, f.0[3] as usize, f.0[6] as usize, kind == MJPEG));
                break;
            }
        }
        let Some((w, h, stride, packed)) = chosen.filter(|c| c.0 >= 16 && c.1 >= 16) else { return Ok(None) };
        let mut ask = [4, 1, 1, 0, 0];
        order(&file, REQUEST, &mut ask)?;
        let mut s = Stream { file, slots: vec![], w, h, stride: stride.max(w * 2), packed };
        for i in 0..ask[0] {
            let mut b = Slot::new(i);
            order(&s.file, QUERY, &mut b.0)?;
            let size = b.0[18] as usize;
            let at = unsafe { libc::mmap(std::ptr::null_mut(), size, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, s.file.as_raw_fd(), b.0[16] as libc::off_t) };
            if at == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            s.slots.push((at, size));
            order(&s.file, QUEUE, &mut b.0)?;
        }
        order(&s.file, ON, &mut [1])?;
        Ok(Some(s))
    }
    /// Gambar berikutnya; None bila belum ada yang datang. Galat bila kameranya dicabut.
    fn next(&self) -> io::Result<Option<Vec<u8>>> {
        let mut wait = libc::pollfd { fd: self.file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        if unsafe { libc::poll(&mut wait, 1, 200) } <= 0 {
            return Ok(None);
        }
        let mut b = Slot::new(0);
        match order(&self.file, DEQUEUE, &mut b.0) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            done => done?,
        }
        let raw = self.slots.get(b.0[0] as usize).map(|(at, size)| unsafe { std::slice::from_raw_parts(at.cast::<u8>(), (b.0[2] as usize).min(*size)) }.to_vec());
        order(&self.file, QUEUE, &mut b.0)?;
        Ok(raw)
    }
    fn decode(&self, raw: Vec<u8>) -> Option<(usize, usize, Vec<u8>)> {
        if !self.packed {
            return Some((self.w, self.h, convert(&raw, self.w, self.h, self.stride)?));
        }
        let p = images::photo(&raw, (640.0, 640.0)).ok()?;
        Some((p.shown.0 as usize, p.shown.1 as usize, p.pixels))
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        let _ = order(&self.file, OFF, &mut [1]);
        for (at, size) in &self.slots {
            unsafe { libc::munmap(*at, *size) };
        }
    }
}
/// Permintaan format, berukuran 208 byte.
#[repr(C, align(8))]
struct Format([u32; 52]);

/// Dua piksel berbagi satu pasang warna: terang, biru, terang, merah. Hasilnya BGRA.
fn convert(raw: &[u8], w: usize, h: usize, stride: usize) -> Option<Vec<u8>> {
    let mut px = Vec::with_capacity(w * h * 4);
    for row in raw.chunks(stride).take(h) {
        for c in row.get(..w / 2 * 4)?.chunks_exact(4) {
            let (u, v) = (i32::from(c[1]) - 128, i32::from(c[3]) - 128);
            for y in [c[0], c[2]] {
                let y = 298 * (i32::from(y) - 16) + 128;
                px.extend([y + 516 * u, y - 100 * u - 208 * v, y + 409 * v].map(|n| (n >> 8).clamp(0, 255) as u8));
                px.push(255);
            }
        }
        if w % 2 == 1 {
            px.extend([0, 0, 0, 255]);
        }
    }
    (px.len() == w * h * 4).then_some(px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warna_dari_yuyv() {
        // Putih dan hitam, lalu dua piksel merah; tiap baris punya sisa dua byte.
        let raw = [235, 128, 16, 128, 0, 0, 81, 90, 81, 240, 0, 0];
        assert_eq!(convert(&raw, 2, 2, 6).unwrap(), [255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 255]);
        assert!(convert(&raw[..8], 2, 2, 6).is_none(), "gambar yang terpotong dibuang");
    }

    #[test]
    fn ukuran_perintahnya() {
        assert_eq!([size_of::<Format>(), size_of::<Slot>()], [(SET_FORMAT >> 16 & 0x3FFF) as usize, (QUEUE >> 16 & 0x3FFF) as usize]);
    }
}
