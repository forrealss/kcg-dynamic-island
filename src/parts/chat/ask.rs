//! Bertanya ke penyedia AI di thread latar. Jawabannya dikumpulkan di `Flow`, lalu diambil lingkaran utama paling
//! sering 20 kali per detik, karena potongannya bisa puluhan per detik.
use crate::{
    core::chat::{Failure, Fault, Model, Turn, wire},
    news::{Link, News},
    settings::ChatProvider,
    win::http::{self, Halt, Open, Server},
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Tanpa teks baru selama ini, jawabannya dianggap macet.
const SILENCE: u64 = 180;
const FRAME: f64 = 50.0;

pub struct Request {
    pub provider: ChatProvider,
    pub key: String,
    pub model: String,
    pub system: String,
    pub turns: Vec<Turn>,
}

#[derive(Default)]
struct Pipe {
    text: String,
    end: Option<Result<(), Failure>>,
    /// Lingkaran utama sudah diberi tahu, dan masih memeriksa isinya sendiri.
    told: bool,
}

/// Satu jawaban yang sedang mengalir; berhenti begitu dilepas.
pub struct Flow {
    pipe: Arc<Mutex<Pipe>>,
    halt: Halt,
    due: Option<f64>,
    last: f64,
}

impl Flow {
    /// Kabarnya dikirim ke fitur `to`, yang lalu memanggil `heard` dan `take`.
    pub fn start(to: &'static str, link: Link, server: Option<Server>, r: Request) -> Flow {
        let (pipe, halt) = (Arc::new(Mutex::new(Pipe::default())), Halt::default());
        let flow = Flow { pipe: pipe.clone(), halt: halt.clone(), due: None, last: f64::MIN };
        std::thread::spawn(move || {
            let put = |text: &str, end: Option<Result<(), Failure>>| {
                let Ok(mut p) = pipe.lock() else { return };
                p.text.push_str(text);
                p.end = end;
                if !std::mem::replace(&mut p.told, true) {
                    drop(p);
                    link.send(News::Part(to, Box::new(())));
                }
            };
            let end = answer(&r, &server, &halt, &mut |text| put(text, None));
            if !halt.stopped() {
                // Penyedia bisa menyebut kuncinya di penjelasannya.
                put("", Some(end.map_err(|f| Failure { detail: f.detail.replace(&r.key, "•••"), ..f })));
            }
        });
        flow
    }
    pub fn heard(&mut self, now: f64) {
        self.due = Some(now.max(self.last + FRAME));
    }
    /// Isi yang datang sejak terakhir diambil, dan akhirnya bila sudah selesai.
    pub fn take(&mut self, now: f64) -> Option<(String, Option<Result<(), Failure>>)> {
        if self.due.is_none_or(|d| now < d) {
            return None;
        }
        let mut p = self.pipe.lock().ok()?;
        let (text, end) = (std::mem::take(&mut p.text), p.end.take());
        self.last = now;
        if text.is_empty() && end.is_none() {
            // Tidak perlu memeriksa lagi; potongan berikutnya mengabari sendiri.
            (p.told, self.due) = (false, None);
            return None;
        }
        self.due = Some(now + FRAME);
        Some((text, end))
    }
    pub fn wake(&self) -> Option<f64> {
        self.due
    }
}

impl Drop for Flow {
    fn drop(&mut self) {
        self.halt.stop();
    }
}

fn net(e: windows::core::Error) -> Failure {
    if http::timed_out(&e) { Fault::Timeout } else { Fault::Offline }.into()
}

/// `server` pengganti untuk menguji. Di tes tidak pernah ada permintaan yang sampai ke penyedia sungguhan.
fn send(p: ChatProvider, ask: &wire::Ask, server: &Option<Server>, seconds: u64, halt: &Halt) -> Result<Open, Failure> {
    let real = if cfg!(test) { Server { host: "127.0.0.1".into(), port: 9, secure: false } } else { Server { host: ask.host.into(), port: 443, secure: true } };
    let server = server.clone().unwrap_or(real);
    // SDK resmi Anthropic mencoba ulang dua kali saat servernya sibuk atau sambungannya putus, jadi di sini juga begitu.
    let most = if p == ChatProvider::Claude { 2 } else { 0 };
    let mut tries = 0;
    loop {
        let (failure, again, wait) = match http::open(&server, ask.method, &ask.path, &ask.headers, &ask.body, seconds as i32, halt) {
            Ok(o) if (200..300).contains(&o.status) => return Ok(o),
            Ok(o) => {
                let failure = wire::failure(p, o.status, &o.rest().map_err(net)?);
                let again = match o.header("x-should-retry").as_deref() {
                    Some("true") => true,
                    Some("false") => false,
                    _ => matches!(o.status, 408 | 409 | 429 | 500..) && failure.fault != Fault::NoCredit,
                };
                (failure, again, o.header("retry-after").and_then(|s| s.trim().parse::<f64>().ok()))
            }
            Err(e) => {
                let failure = net(e);
                let again = failure.fault == Fault::Offline;
                (failure, again, None)
            }
        };
        let wait = wait.filter(|s| (0.0..=60.0).contains(s)).unwrap_or(0.5 * f64::from(1 << tries));
        if tries >= most || !again || !halt.pause(wait) {
            return Err(failure);
        }
        tries += 1;
    }
}

fn answer(r: &Request, server: &Option<Server>, halt: &Halt, got: &mut dyn FnMut(&str)) -> Result<(), Failure> {
    let open = send(r.provider, &wire::question(r.provider, &r.key, &r.model, &r.system, &r.turns), server, SILENCE, halt)?;
    let (mut events, mut part, mut last) = (wire::Events::default(), vec![0u8; 16 << 10], Instant::now());
    loop {
        let n = open.read(&mut part).map_err(net)?;
        if n == 0 {
            return Ok(());
        }
        for data in events.push(&part[..n]) {
            // Yang bukan JSON, misalnya penanda selesai, dilewati.
            let Ok(json) = serde_json::from_str(&data) else { continue };
            if let Some(text) = wire::text(r.provider, &json)?.filter(|t| !t.is_empty()) {
                got(text);
                last = Instant::now();
            }
        }
        if last.elapsed() > Duration::from_secs(SILENCE) {
            return Err(Fault::Timeout.into());
        }
    }
}

/// Model percakapan yang bisa dipakai dengan kunci ini, sekaligus membuktikan kuncinya sah. Menunggu jawabannya.
pub fn models(p: ChatProvider, key: &str, server: &Option<Server>) -> Result<Vec<Model>, Failure> {
    let halt = Halt::default();
    if let Some(check) = wire::key_check(p, key) {
        send(p, &check, server, 20, &halt)?;
    }
    let (mut all, mut after): (Vec<Model>, Option<String>) = (vec![], None);
    loop {
        let open = send(p, &wire::models(p, key, after.as_deref()), server, 20, &halt)?;
        let json = serde_json::from_slice(&open.rest().map_err(net)?).map_err(|_| Fault::Unknown)?;
        let (mut some, next) = wire::read_models(p, &json);
        all.append(&mut some);
        if next.is_none() || next == after {
            return Ok(all);
        }
        after = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::http::fake::{answer as reply, chunk, flow, serve};
    use std::{sync::mpsc::channel, thread::sleep};
    use windows::Win32::Foundation::HWND;

    fn request(provider: ChatProvider) -> Request {
        Request { provider, key: "kunci-uji-123".into(), model: "model-uji".into(), system: "s".into(), turns: vec![Turn { by_user: true, text: "Halo".into() }] }
    }
    fn delta(text: &str) -> String {
        format!("event: content_block_delta\ndata: {{\"type\":\"content_block_delta\",\"index\":0,\"delta\":{{\"type\":\"text_delta\",\"text\":\"{text}\"}}}}\n\n")
    }

    #[test]
    fn jawaban_mengalir_lalu_selesai() {
        let (server, seen) = serve(|_, _, s| {
            flow(s);
            for part in ["Baik, ", "terima ", "kasih."] {
                let text = delta(part);
                // Potongan jaringan tidak pernah tepat di batas kejadiannya.
                let (a, b) = text.split_at(40);
                chunk(s, a);
                sleep(Duration::from_millis(20));
                chunk(s, b);
            }
            chunk(s, "");
        });
        let (to, news) = channel();
        let mut f = Flow::start("uji", Link::new(to, HWND::default()), Some(server), request(ChatProvider::Claude));
        let (mut all, start, mut told) = (String::new(), Instant::now(), 0);
        let end = loop {
            let now = start.elapsed().as_secs_f64() * 1000.0;
            while news.try_recv().is_ok() {
                told += 1;
                f.heard(now);
            }
            if let Some((text, end)) = f.take(now) {
                all.push_str(&text);
                if let Some(end) = end {
                    break end;
                }
            }
            assert!(now < 8000.0, "tidak pernah selesai: {all}");
            sleep(Duration::from_millis(5));
        };
        assert_eq!((all.as_str(), end), ("Baik, terima kasih.", Ok(())));
        assert!((1..=4).contains(&told), "tidak mengabari setiap potongannya: {told}");
        let (head, body) = seen.lock().unwrap()[0].clone();
        assert!(head.starts_with("POST /v1/messages?beta=true ") && head.contains("x-api-key: kunci-uji-123") && body.contains("\"stream\":true"));
    }

    #[test]
    fn berhenti_memutus_sambungannya() {
        let (gone, cut) = channel();
        let (server, _) = serve(move |_, _, s| {
            flow(s);
            chunk(s, &delta("Mulai"));
            // Sambungan yang diputus terbaca sebagai akhir atau galat.
            let mut b = [0u8; 8];
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            let cut = !matches!(std::io::Read::read(s, &mut b), Err(e) if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::WouldBlock);
            let _ = gone.send(cut);
        });
        let (to, news) = channel();
        let mut f = Flow::start("uji", Link::new(to, HWND::default()), Some(server), request(ChatProvider::Claude));
        news.recv_timeout(Duration::from_secs(5)).unwrap();
        f.heard(0.0);
        assert_eq!(f.take(0.0).unwrap().0, "Mulai");
        drop(f);
        assert!(cut.recv_timeout(Duration::from_secs(4)).unwrap(), "servernya tahu jawabannya tidak ditunggu lagi");
        assert!(news.recv_timeout(Duration::from_millis(200)).is_err(), "tidak ada kabar lagi setelah dihentikan");
    }

    #[test]
    fn claude_mencoba_ulang_saat_sibuk() {
        let busy = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
        let (server, seen) = serve(move |n, _, s| if n < 2 { reply(s, 529, "Retry-After: 0\r\n", busy) } else { reply(s, 200, "", &delta("ya")) });
        let mut all = String::new();
        let halt = Halt::default();
        assert_eq!(answer(&request(ChatProvider::Claude), &Some(server), &halt, &mut |t| all.push_str(t)), Ok(()));
        assert_eq!((all.as_str(), seen.lock().unwrap().len()), ("ya", 3));

        // Batas belanja tidak hilang dengan menunggu, dan penyedia lain tidak dicoba ulang.
        for (p, status, body, fault) in [
            (ChatProvider::Claude, 429, r#"{"type":"error","error":{"type":"rate_limit_error","message":"x","details":{"error_code":"enforced_spend_limit_reached"}}}"#, Fault::NoCredit),
            (ChatProvider::Claude, 401, r#"{"error":{"type":"authentication_error","message":"kunci-uji-123 salah"}}"#, Fault::BadKey),
            (ChatProvider::OpenAi, 503, "sibuk", Fault::Overloaded),
        ] {
            let (server, seen) = serve(move |_, _, s| reply(s, status, "", body));
            assert_eq!(answer(&request(p), &Some(server), &halt, &mut |_| {}).unwrap_err().fault, fault);
            assert_eq!(seen.lock().unwrap().len(), 1, "{p:?} {status}");
        }
    }

    #[test]
    fn kunci_tidak_ikut_di_penjelasan_galat() {
        let (server, _) = serve(|_, _, s| reply(s, 400, "", r#"{"error":{"message":"Kunci kunci-uji-123 aneh","code":"x"}}"#));
        let (to, news) = channel();
        let mut f = Flow::start("uji", Link::new(to, HWND::default()), Some(server), request(ChatProvider::OpenAi));
        news.recv_timeout(Duration::from_secs(5)).unwrap();
        f.heard(0.0);
        assert_eq!(f.take(0.0).unwrap().1, Some(Err(Failure { fault: Fault::Unknown, detail: "Kunci ••• aneh".into() })));
    }

    #[test]
    fn daftar_model_bersambung_dan_kunci_openrouter_diperiksa() {
        let (server, seen) = serve(|n, _, s| {
            reply(s, 200, "", if n == 0 { r#"{"data":[{"id":"a","display_name":"A"}],"has_more":true,"last_id":"a"}"# } else { r#"{"data":[{"id":"b","display_name":"B"}],"has_more":false,"last_id":"b"}"# })
        });
        assert_eq!(models(ChatProvider::Claude, "k", &Some(server)).unwrap().len(), 2);
        assert!(seen.lock().unwrap()[1].0.starts_with("GET /v1/models?limit=1000&after_id=a "));

        let (server, seen) = serve(|_, _, s| reply(s, 401, "", r#"{"error":{"message":"Missing Authentication header","code":401}}"#));
        assert_eq!(models(ChatProvider::OpenRouter, "k", &Some(server)).unwrap_err().fault, Fault::BadKey);
        assert!(seen.lock().unwrap()[0].0.starts_with("GET /api/v1/key "));
    }
}
