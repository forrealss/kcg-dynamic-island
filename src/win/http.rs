//! Mengambil halaman lewat WinHTTP bawaan Windows, jadi tidak perlu pustaka TLS sendiri.
use std::sync::{Arc, Mutex};
use windows::{
    Win32::{Foundation::WIN32_ERROR, Networking::WinHttp::*},
    core::*,
};

struct Handle(*mut core::ffi::c_void);
impl Handle {
    fn new(raw: *mut core::ffi::c_void) -> Result<Handle> {
        if raw.is_null() { Err(Error::from_thread()) } else { Ok(Handle(raw)) }
    }
    /// Penutupannya diurus pemanggil.
    fn keep(self) -> *mut core::ffi::c_void {
        std::mem::ManuallyDrop::new(self).0
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

const MOST: usize = 8 << 20;

/// Mengembalikan kode status dan isinya. Hanya HTTPS. Jaringan yang sempat putus dicoba sekali lagi.
pub fn get(host: &str, path: &str) -> Result<(u32, Vec<u8>)> {
    once(host, path).or_else(|_| {
        std::thread::sleep(std::time::Duration::from_millis(900));
        once(host, path)
    })
}

fn once(host: &str, path: &str) -> Result<(u32, Vec<u8>)> {
    request("GET", host, path, "", &[], 12, &mut |_| true)
}

/// Permintaan lengkap. `headers` dipisah `\r\n`; `part` menerima setiap potongan yang datang, dan jawaban salah menghentikannya.
pub fn request(method: &str, host: &str, path: &str, headers: &str, send: &[u8], seconds: i32, part_in: &mut dyn FnMut(&[u8]) -> bool) -> Result<(u32, Vec<u8>)> {
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("HanzDeck"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(session.0, 8000, 8000, 8000, seconds * 1000)?;
        let connect = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(connect.0, &HSTRING::from(method), &HSTRING::from(path), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        let headers: Vec<u16> = headers.encode_utf16().collect();
        WinHttpSendRequest(request.0, if headers.is_empty() { None } else { Some(&headers[..]) }, if send.is_empty() { None } else { Some(send.as_ptr().cast()) }, send.len() as u32, send.len() as u32, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some((&raw mut status).cast()), &mut size, std::ptr::null_mut())?;
        let (mut body, mut part) = (vec![], vec![0u8; 16 << 10]);
        loop {
            let mut n = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n)?;
            if n == 0 || !part_in(&part[..n as usize]) {
                return Ok((status, body));
            }
            body.extend_from_slice(&part[..n as usize]);
            if body.len() > MOST {
                return Err(Error::empty());
            }
        }
    }
}

/// Tujuan permintaan yang mengalir. Tanpa HTTPS hanya untuk server tiruan di komputer ini saat menguji.
#[derive(Clone, Debug)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub secure: bool,
}

/// Menghentikan permintaan dari thread lain, juga selagi menunggu server.
#[derive(Clone, Default)]
pub struct Halt(Arc<Mutex<(bool, usize)>>);

impl Halt {
    pub fn stop(&self) {
        if let Ok(mut s) = self.0.lock() {
            s.0 = true;
            close(&mut s.1);
        }
    }
    pub fn stopped(&self) -> bool {
        self.0.lock().is_ok_and(|s| s.0)
    }
    /// Menunggu sebelum mencoba lagi; salah bila keburu dihentikan.
    pub fn pause(&self, seconds: f64) -> bool {
        let until = std::time::Instant::now() + std::time::Duration::from_secs_f64(seconds);
        while std::time::Instant::now() < until && !self.stopped() {
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        !self.stopped()
    }
}
/// Menutup permintaan; panggilan yang sedang menunggunya langsung kembali dengan galat.
fn close(request: &mut usize) {
    if *request != 0 {
        let _ = unsafe { WinHttpCloseHandle(std::mem::take(request) as *mut _) };
    }
}

/// Jawaban yang isinya sedang datang.
pub struct Open {
    pub status: u32,
    request: usize,
    halt: Halt,
    _connect: Handle,
    _session: Handle,
}

/// Mengirim permintaan dan menunggu kepala jawabannya. `seconds` batas menunggu setiap potongannya.
pub fn open(to: &Server, method: &str, path: &str, headers: &str, send: &[u8], seconds: i32, halt: &Halt) -> Result<Open> {
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("desktop-notch/1.0"), if to.secure { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY } else { WINHTTP_ACCESS_TYPE_NO_PROXY }, None, None, 0))?;
        WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, seconds * 1000)?;
        let connect = Handle::new(WinHttpConnect(session.0, &HSTRING::from(&to.host), to.port, 0))?;
        let raw = WinHttpOpenRequest(connect.0, &HSTRING::from(method), &HSTRING::from(path), None, None, std::ptr::null(), if to.secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) });
        let mut o = Open { status: 0, request: Handle::new(raw)?.keep() as usize, halt: halt.clone(), _connect: connect, _session: session };
        if let Ok(mut s) = halt.0.lock() {
            if s.0 {
                close(&mut o.request);
                return Err(Error::empty());
            }
            s.1 = o.request;
        }
        let headers: Vec<u16> = headers.encode_utf16().collect();
        WinHttpSendRequest(raw, if headers.is_empty() { None } else { Some(&headers[..]) }, if send.is_empty() { None } else { Some(send.as_ptr().cast()) }, send.len() as u32, send.len() as u32, 0)?;
        WinHttpReceiveResponse(raw, std::ptr::null_mut())?;
        let mut size = 4u32;
        WinHttpQueryHeaders(raw, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some((&raw mut o.status).cast()), &mut size, std::ptr::null_mut())?;
        Ok(o)
    }
}

impl Open {
    pub fn header(&self, name: &str) -> Option<String> {
        let (mut text, mut size) = ([0u16; 128], 256);
        unsafe { WinHttpQueryHeaders(self.request as *mut _, WINHTTP_QUERY_CUSTOM, &HSTRING::from(name), Some(text.as_mut_ptr().cast()), &mut size, std::ptr::null_mut()) }.ok()?;
        Some(String::from_utf16_lossy(&text[..size as usize / 2]))
    }
    /// Potongan berikutnya, begitu ada yang datang; 0 berarti selesai.
    pub fn read(&self, part: &mut [u8]) -> Result<usize> {
        let (mut ready, mut n) = (0, 0);
        unsafe {
            WinHttpQueryDataAvailable(self.request as *mut _, &mut ready)?;
            if ready > 0 {
                WinHttpReadData(self.request as *mut _, part.as_mut_ptr().cast(), ready.min(part.len() as u32), &mut n)?;
            }
        }
        Ok(n as usize)
    }
    /// Seluruh sisa isinya.
    pub fn rest(&self) -> Result<Vec<u8>> {
        let (mut all, mut part) = (vec![], vec![0u8; 16 << 10]);
        loop {
            let n = self.read(&mut part)?;
            if n == 0 {
                return Ok(all);
            }
            all.extend_from_slice(&part[..n]);
            if all.len() > MOST {
                return Err(Error::empty());
            }
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // Yang sudah dihentikan dari luar tidak boleh ditutup dua kali.
        if let Ok(mut s) = self.halt.0.lock() {
            close(&mut s.1);
        }
    }
}

pub fn timed_out(e: &Error) -> bool {
    e.code() == WIN32_ERROR(ERROR_WINHTTP_TIMEOUT).to_hresult()
}

/// Mengamankan teks untuk dipakai di alamat.
pub fn escape(s: &str) -> String {
    s.bytes().fold(String::new(), |mut out, b| {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
        out
    })
}

/// Server tiruan di komputer ini, supaya jaringannya bisa diuji tanpa menghubungi siapa pun.
#[cfg(test)]
pub mod fake {
    use super::Server;
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        sync::{Arc, Mutex},
    };

    /// Permintaan yang pernah datang: kepala dan isinya.
    pub type Seen = Arc<Mutex<Vec<(String, String)>>>;

    /// Setiap permintaan dijawab `reply`, yang menerima nomor urut dan kepalanya.
    pub fn serve(reply: impl Fn(usize, &str, &mut TcpStream) + Send + 'static) -> (Server, Seen) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, seen) = (listener.local_addr().unwrap().port(), Seen::default());
        let notes = seen.clone();
        std::thread::spawn(move || {
            for s in listener.incoming() {
                let Ok(mut s) = s else { return };
                let (mut all, mut part) = (vec![], [0u8; 4096]);
                let (head, body) = loop {
                    let Ok(n) = s.read(&mut part) else { break (String::new(), String::new()) };
                    all.extend_from_slice(&part[..n]);
                    let text = String::from_utf8_lossy(&all).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let long = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
                        if body.len() >= long {
                            break (head.to_owned(), body.to_owned());
                        }
                    }
                    if n == 0 {
                        break (String::new(), String::new());
                    }
                };
                // Ditutup lagi sebelum meminta apa pun.
                if head.is_empty() {
                    continue;
                }
                let n = notes.lock().map(|mut l| {
                    l.push((head.clone(), body));
                    l.len() - 1
                });
                reply(n.unwrap(), &head, &mut s);
            }
        });
        (Server { host: "127.0.0.1".into(), port, secure: false }, seen)
    }
    pub fn answer(s: &mut TcpStream, status: u32, headers: &str, body: &str) {
        let _ = write!(s, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}", body.len());
    }
    /// Kepala jawaban yang isinya menyusul sepotong demi sepotong lewat `chunk`.
    pub fn flow(s: &mut TcpStream) {
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n");
    }
    pub fn chunk(s: &mut TcpStream, text: &str) {
        let _ = write!(s, "{:x}\r\n{text}\r\n", text.len());
        let _ = s.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        thread::sleep,
        time::{Duration, Instant},
    };

    #[test]
    fn mengamankan_teks() {
        assert_eq!(super::escape("Kota Padang é&"), "Kota%20Padang%20%C3%A9%26");
    }

    #[test]
    fn jawaban_terbaca_begitu_datang_dan_bisa_dihentikan() {
        let (server, seen) = fake::serve(|n, _, s| {
            if n == 1 {
                return fake::answer(s, 429, "Retry-After: 3\r\n", "sibuk");
            }
            fake::flow(s);
            fake::chunk(s, "satu");
            sleep(Duration::from_millis(300));
            fake::chunk(s, "dua");
            sleep(Duration::from_secs(20)); // diam, seperti jawaban yang belum selesai
        });
        let halt = Halt::default();
        let (start, mut part) = (Instant::now(), [0u8; 1024]);
        let o = open(&server, "POST", "/a?b=1", "X-Uji: ya\r\n", b"isi", 30, &halt).unwrap();
        assert_eq!((o.status, o.read(&mut part).unwrap(), &part[..4]), (200, 4, &b"satu"[..]));
        assert!(start.elapsed() < Duration::from_millis(280), "tidak menunggu potongan berikutnya");
        assert_eq!((o.read(&mut part).unwrap(), &part[..3]), (3, &b"dua"[..]));
        let stop = halt.clone();
        std::thread::spawn(move || {
            sleep(Duration::from_millis(100));
            stop.stop();
        });
        let wait = Instant::now();
        assert!(o.read(&mut part).is_err() && halt.stopped() && wait.elapsed() < Duration::from_secs(3), "langsung berhenti menunggu");
        drop(o);
        let (head, body) = seen.lock().unwrap()[0].clone();
        assert!(head.starts_with("POST /a?b=1 HTTP/1.1") && head.contains("X-Uji: ya") && body == "isi");
        assert!(open(&server, "GET", "/", "", &[], 5, &halt).is_err(), "yang sudah dihentikan tidak dikirim");
    }

    #[test]
    fn status_kepala_dan_batas_waktu() {
        // Dijawab menurut alamatnya, bukan urutannya: sambungan yang gagal sebelum sampai tidak menggeser yang lain.
        let (server, _) = fake::serve(|_, head, s| match head.split(' ').nth(1) {
            Some("/sibuk") => fake::answer(s, 429, "Retry-After: 3\r\n", "sibuk"),
            Some("/putus") => {}
            // Lama sekali, karena Windows kadang terlambat beberapa detik memeriksa batas waktunya.
            _ => sleep(Duration::from_secs(60)),
        });
        let o = open(&server, "GET", "/sibuk", "", &[], 5, &Halt::default()).unwrap();
        assert_eq!((o.status, o.header("retry-after").as_deref(), o.header("tidak-ada")), (429, Some("3"), None));
        assert_eq!(o.rest().unwrap(), b"sibuk");
        let gone = open(&server, "POST", "/putus", "", b"x", 5, &Halt::default()).err().unwrap();
        assert!(!timed_out(&gone), "{gone:?}");
        let slow = open(&server, "GET", "/lambat", "", &[], 1, &Halt::default()).err().unwrap();
        assert!(timed_out(&slow), "{slow:?}");
    }
}
