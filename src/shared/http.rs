//! Alamat server, pengamanan teks untuk alamat, dan server tiruan untuk menguji klien web tiap sistem.

/// Tujuan permintaan yang mengalir. Tanpa HTTPS hanya untuk server tiruan di komputer ini saat menguji.
#[derive(Clone, Debug)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub secure: bool,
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
    use crate::win::http::*;
    use std::{
        thread::sleep,
        time::{Duration, Instant},
    };

    #[test]
    fn mengamankan_teks() {
        assert_eq!(escape("Kota Padang é&"), "Kota%20Padang%20%C3%A9%26");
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
