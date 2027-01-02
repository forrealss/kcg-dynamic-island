//! Lagu yang sedang diputar.
//!
//! Sejak macOS 15.4, MediaRemote (yang mengenal semua pemutar, seperti Pusat Kontrol) hanya menjawab program milik macOS sendiri.
//! Jadi yang mendengarkannya `osascript` bawaan macOS dengan naskah media.js, satu proses selama KCG Notch hidup dan tanpa izin apa pun.
//! Bila itu pun suatu saat ditutup, dipakai kabar yang disiarkan Music dan Spotify, dan keduanya ditanyai lewat Apple event.
use super::cfkit::{Dict, dict, number, private, text};
use crate::{
    clock::unix_ms,
    core::media::{Track, tone},
    gfx::Picture,
    news::{Link, News},
    shared::media::Ask,
    theme::Color,
    win::{http, media::decode, program},
};
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFDictionary, CFNotificationCenter, CFNotificationName, CFNotificationSuspensionBehavior, CFString};
use objc2_foundation::{NSData, NSDataBase64DecodingOptions, NSString};
use serde::Deserialize;
use std::{
    ffi::{CStr, c_void},
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    ptr::null,
    sync::{
        Mutex, MutexGuard, OnceLock,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

/// Sisi sampul yang disimpan; cukup tajam untuk layar 200 persen.
const COVER: u32 = 272;
/// Selama ini pendengar MediaRemote ditunggu, sebelum kabar dari pemutarnya sendiri dipakai.
const PATIENCE: Duration = Duration::from_millis(1500);
const IDLE: Duration = Duration::from_secs(3600);
const MUSIC: &str = "com.apple.Music";
const SPOTIFY: &str = "com.spotify.client";

/// Keadaan pemutar menurut salah satu sumbernya. Waktunya dalam detik, seperti yang dikirim macOS; `at` kapan posisinya dicatat.
#[derive(Clone, Default, PartialEq, Debug, Deserialize)]
#[serde(default)]
struct Told {
    app: Option<String>,
    id: Option<String>,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    length: Option<f64>,
    position: Option<f64>,
    at: Option<f64>,
    rate: Option<f64>,
    playing: Option<bool>,
}
/// Satu baris dari media.js.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Line {
    Track(Option<Told>),
    Art(String),
}

#[derive(Default)]
struct Heard {
    /// Menurut MediaRemote.
    system: Option<Told>,
    /// MediaRemote pernah menyebut sebuah lagu, jadi diamnya berarti memang tidak ada yang diputar.
    proven: bool,
    /// Menurut Music atau Spotify, dan sejak kapan mereka mengabarkan.
    player: Option<Told>,
    since: Option<Instant>,
    /// Kunci lagunya dan isi berkas sampulnya, sampai dipakai.
    art: Option<(String, Vec<u8>)>,
}
static HEARD: Mutex<Option<Heard>> = Mutex::new(None);
static TO: OnceLock<Sender<Ask>> = OnceLock::new();

fn heard<T>(f: impl FnOnce(&mut Heard) -> T) -> T {
    let mut all: MutexGuard<Option<Heard>> = HEARD.lock().unwrap_or_else(|e| e.into_inner());
    f(all.get_or_insert_default())
}
/// Meminta keadaannya dibaca lagi.
fn poke() {
    if let Some(to) = TO.get() {
        let _ = to.send(Ask::Changed);
    }
}

/// Dipanggil dari thread utama, karena ke sanalah kabar dari aplikasi lain selalu dikirim.
pub fn start(link: Link) -> Sender<Ask> {
    let (to, from) = channel::<Ask>();
    if cfg!(test) || TO.set(to.clone()).is_err() {
        return to;
    }
    if let Some(center) = CFNotificationCenter::distributed_center() {
        for name in ["com.apple.Music.playerInfo", "com.spotify.client.PlaybackStateChanged"] {
            // Tanpa pilihan terakhir ini, kabarnya ditahan selama KCG Notch bukan aplikasi yang sedang aktif.
            unsafe { center.add_observer(c"KCG Notch".as_ptr().cast(), Some(played), Some(&CFString::from_str(name)), null(), CFNotificationSuspensionBehavior::DeliverImmediately) };
        }
    }
    std::thread::spawn(listen);
    std::thread::spawn(move || work(link, from));
    to
}

// ---------------------------------------------------------------- sumbernya

/// Menjalankan media.js dan mencatat yang ditulisnya. Naskahnya berhenti sendiri begitu KCG Notch tidak ada lagi.
fn listen() {
    loop {
        let start = Instant::now();
        let run = Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", include_str!("media.js")]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let Ok(mut child) = run else { return };
        for line in child.stdout.take().into_iter().flat_map(|out| BufReader::new(out).lines()).map_while(Result::ok) {
            match serde_json::from_str(&line) {
                Ok(Line::Track(t)) => heard(|h| {
                    h.proven |= t.is_some();
                    h.system = t.map(dated);
                }),
                Ok(Line::Art(a)) => {
                    let bytes = autoreleasepool(|_| NSData::initWithBase64EncodedString_options(objc2::AnyThread::alloc(), &NSString::from_str(&a), NSDataBase64DecodingOptions::empty()).map(|d| d.to_vec()));
                    heard(|h| h.art = h.system.as_ref().map(key).zip(bytes));
                }
                Err(_) => continue,
            }
            poke();
        }
        let _ = child.wait();
        heard(|h| h.system = None);
        poke();
        // Yang langsung berhenti berarti memang tidak bisa dipakai di macOS ini.
        if start.elapsed() < Duration::from_secs(60) {
            return;
        }
    }
}
/// Posisi tanpa keterangan waktu berarti posisi saat kabarnya diterima.
fn dated(mut t: Told) -> Told {
    let now = unix_ms() as f64 / 1000.0;
    t.at = t.at.filter(|at| *at <= now + 1.0).or(Some(now));
    t
}

/// Dipanggil di thread utama setiap kali Music atau Spotify berganti lagu, dijeda, atau ditutup.
unsafe extern "C-unwind" fn played(_: *mut CFNotificationCenter, _: *mut c_void, name: *const CFNotificationName, _: *const c_void, about: *const CFDictionary) {
    let (Some(name), Some(about)) = (unsafe { (name.as_ref(), about.as_ref()) }) else { return };
    let spotify = name.to_string().starts_with("com.spotify");
    let told = announced(dict(about), spotify);
    heard(|h| {
        h.since = h.since.or(Some(Instant::now()));
        h.player = told.map(dated);
    });
    poke();
}
/// Isi kabarnya; None bila pemutarnya berhenti. Lamanya dalam milidetik, sedangkan posisinya, yang hanya disebut Spotify, dalam detik.
fn announced(d: &Dict, spotify: bool) -> Option<Told> {
    let state = text(d, "Player State").filter(|s| s != "Stopped")?;
    let (app, id, length) = if spotify { ("Spotify", SPOTIFY, "Duration") } else { ("Music", MUSIC, "Total Time") };
    Some(Told {
        app: Some(app.into()),
        id: Some(id.into()),
        title: text(d, "Name"),
        artist: text(d, "Artist").filter(|a| !a.is_empty()).or_else(|| text(d, "Album Artist")),
        album: text(d, "Album"),
        length: number(d, length).map(|ms| ms / 1000.0),
        position: number(d, "Playback Position"),
        at: None,
        rate: None,
        playing: Some(state == "Playing"),
    })
}

/// Sumber yang dipakai sekarang, apakah itu pemutarnya sendiri, dan berapa lama lagi perlu menunggu sebelum memutuskan.
fn pick(h: &Heard, now: Instant) -> (Option<&Told>, bool, Option<Duration>) {
    match (&h.system, &h.player, h.since) {
        (Some(t), ..) => (Some(t), false, None),
        (None, Some(t), Some(since)) if !h.proven => match PATIENCE.checked_sub(now.saturating_duration_since(since)) {
            Some(left) if !left.is_zero() => (None, false, Some(left)),
            _ => (Some(t), true, None),
        },
        _ => (None, false, None),
    }
}

fn clean(s: &Option<String>) -> String {
    s.as_deref().unwrap_or_default().trim().to_owned()
}
/// Sama dengan `Track::key` untuk lagu yang sama.
fn key(t: &Told) -> String {
    format!("{}|{}|{}", clean(&t.title), clean(&t.artist), clean(&t.album))
}
fn track(t: &Told, before: Option<&Track>, now: i64) -> Option<Track> {
    let ms = |s: Option<f64>| s.filter(|s| s.is_finite()).map(|s| (s * 1000.0).round() as i64);
    // Siaran langsung kadang mengaku sepanjang berhari-hari.
    let length = ms(t.length).filter(|l| (1..=24 * 3_600_000).contains(l)).unwrap_or(0);
    let mut new = Track {
        app: clean(&t.app),
        title: clean(&t.title),
        artist: clean(&t.artist),
        album: clean(&t.album),
        playing: t.playing.unwrap_or(true) && t.rate.unwrap_or(1.0) > 0.0,
        can_seek: length > 0,
        can_next: true,
        can_previous: true,
        length,
        position: 0,
        at: now,
        rate: t.rate.filter(|r| *r > 0.0).unwrap_or(1.0),
    };
    if new.title.is_empty() {
        return None;
    }
    match ms(t.position) {
        Some(p) => (new.position, new.at) = (p.max(0), ms(t.at).unwrap_or(now)),
        // Music tidak menyebut posisinya, jadi dilanjutkan dari yang terakhir diketahui.
        None => new.position = before.filter(|b| b.key() == new.key()).map_or(0, |b| b.now(now)),
    }
    Some(new)
}

// ---------------------------------------------------------------- mengikuti dan mengendalikan

/// Perintah MediaRemote tetap diterima dari aplikasi mana pun, hanya bacaannya yang ditutup.
struct Remote {
    command: unsafe extern "C" fn(u32, *const c_void) -> u8,
    seek: unsafe extern "C" fn(f64),
}
impl Remote {
    fn open() -> Option<Remote> {
        const LIBRARY: &CStr = c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote";
        unsafe { Some(Remote { command: private(LIBRARY, c"MRMediaRemoteSendCommand")?, seek: private(LIBRARY, c"MRMediaRemoteSetElapsedTime")? }) }
    }
    fn obey(&self, ask: Ask) {
        let command = |n| unsafe { (self.command)(n, null()) };
        match ask {
            Ask::Toggle => drop(command(2)),
            Ask::Next => drop(command(4)),
            Ask::Previous => drop(command(5)),
            Ask::Seek(ms) => unsafe { (self.seek)(ms as f64 / 1000.0) },
            Ask::Changed => {}
        }
    }
}

/// Sampul lagu yang sedang ditampilkan: kunci lagunya, sejak kapan dicari, dan apakah sudah ada atau sudah dimintakan ke pemutarnya.
struct Cover {
    of: String,
    since: Instant,
    done: bool,
}

fn work(link: Link, from: Receiver<Ask>) {
    let remote = Remote::open();
    let (mut shown, mut wait) = (None::<Track>, IDLE);
    let mut cover = Cover { of: String::new(), since: Instant::now(), done: false };
    let (mut by_player, mut player, mut located) = (false, String::new(), None::<Told>);
    loop {
        let mut asks = vec![match from.recv_timeout(wait) {
            Ok(ask) => ask,
            Err(RecvTimeoutError::Timeout) => Ask::Changed,
            Err(RecvTimeoutError::Disconnected) => return,
        }];
        // Satu pergantian lagu memicu banyak kabar; cukup dibaca sekali setelah reda.
        std::thread::sleep(Duration::from_millis(60));
        asks.extend(from.try_iter());
        for ask in asks.into_iter().filter(|a| *a != Ask::Changed && shown.is_some()) {
            match &remote {
                Some(r) if !by_player => r.obey(ask),
                _ => tell(&player, ask),
            }
        }
        let (told, scripted, left) = heard(|h| {
            let (told, scripted, left) = pick(h, Instant::now());
            (told.cloned(), scripted, left)
        });
        wait = left.unwrap_or(IDLE);
        (by_player, player) = (scripted, told.as_ref().map(|t| clean(&t.id)).unwrap_or_default());
        // Posisinya ditanyakan sekali untuk setiap kabar dari Music.
        if let Some(t) = told.as_ref().filter(|t| scripted && t.position.is_none() && located.as_ref() != Some(t)) {
            located = Some(t.clone());
            let asked = t.clone();
            std::thread::spawn(move || locate(asked));
        }
        let track = told.as_ref().and_then(|t| track(t, shown.as_ref(), unix_ms()));
        let now = track.as_ref().map(Track::key).unwrap_or_default();
        if track != shown {
            link.send(News::Media(track.clone()));
            shown = track;
        }
        let (new, art) = (now != cover.of, heard(|h| h.art.take_if(|a| a.0 == now)));
        if new {
            cover = Cover { done: now.is_empty(), of: now, since: Instant::now() };
        }
        if let Some((_, bytes)) = art {
            cover.done = true;
            link.send(News::Cover(autoreleasepool(|_| picture(&bytes))));
        } else if new {
            link.send(News::Cover(None));
        }
        if !cover.done {
            // Sampulnya sering menyusul setelah judulnya.
            match PATIENCE.checked_sub(cover.since.elapsed()) {
                Some(left) => wait = wait.min(left + Duration::from_millis(1)),
                None => {
                    cover.done = true;
                    let (of, player) = (cover.of.clone(), player.clone());
                    std::thread::spawn(move || fetch(&player, of));
                }
            }
        }
    }
}

fn picture(bytes: &[u8]) -> Option<(Picture, Color)> {
    let (w, h, pixels) = decode(bytes, COVER).ok()?;
    let color = tone(&pixels);
    Some((Picture { w, h, pixels, id: unix_ms() as u64 }, color))
}

// ---------------------------------------------------------------- Apple event ke Music dan Spotify

/// Menanyai atau menyuruh pemutarnya lewat Apple event. Pertama kalinya, macOS menanyakan ke pengguna apakah KCG Notch boleh
/// mengendalikannya. Pemutar yang sudah ditutup tidak boleh ikut terbuka lagi, jadi diperiksa dulu.
fn script(player: &str, what: &str) -> Option<String> {
    program::output("osascript", &["-l", "JavaScript", "-e", &format!("const a = Application('{player}'); a.running() ? (a.{what}) : null")])
}
fn tell(player: &str, ask: Ask) {
    if ![MUSIC, SPOTIFY].contains(&player) {
        return;
    }
    let order = match ask {
        Ask::Toggle => "playpause()".to_owned(),
        Ask::Next => "nextTrack()".into(),
        Ask::Previous => "previousTrack()".into(),
        Ask::Seek(ms) => format!("playerPosition = {}", ms.max(0) as f64 / 1000.0),
        Ask::Changed => return,
    };
    let player = player.to_owned();
    std::thread::spawn(move || {
        script(&player, &order);
        // Pemutarnya tidak mengabarkan lagu yang digeser.
        if let Ask::Seek(ms) = ask {
            heard(|h| {
                if let Some(t) = &mut h.player {
                    (t.position, t.at) = (Some(ms.max(0) as f64 / 1000.0), Some(unix_ms() as f64 / 1000.0));
                }
            });
            poke();
        }
    });
}
/// Mengisi posisi lagu yang baru dikabarkan Music.
fn locate(asked: Told) {
    let found = script(MUSIC, "playerPosition()").and_then(|t| t.trim().parse().ok());
    heard(|h| {
        if let Some(t) = h.player.as_mut().filter(|t| **t == asked && found.is_some()) {
            (t.position, t.at) = (found, Some(unix_ms() as f64 / 1000.0));
        }
    });
    poke();
}
/// Mengambil sampul dari pemutarnya sendiri.
fn fetch(player: &str, of: String) {
    let bytes = match player {
        // Hanya AppleScript yang bisa menuliskan isi gambarnya.
        MUSIC => program::output("osascript", &["-e", &format!("if application id \"{MUSIC}\" is running then tell application id \"{MUSIC}\" to get raw data of artwork 1 of current track")]).and_then(|t| unhex(&t)),
        SPOTIFY => script(SPOTIFY, "currentTrack.artworkUrl()").and_then(|url| {
            let (host, path) = address(url.trim())?;
            http::get(host, path).ok().filter(|a| a.0 == 200).map(|a| a.1)
        }),
        _ => None,
    };
    if let Some(bytes) = bytes {
        heard(|h| h.art = Some((of, bytes)));
        poke();
    }
}
/// Data yang ditulis AppleScript sebagai «data tdtaFFD8...»: empat huruf jenisnya, lalu isinya dalam heksadesimal.
fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.trim().strip_prefix("«data ")?.strip_suffix('»')?.get(4..)?.as_bytes();
    let digit = |b: u8| char::from(b).to_digit(16).map(|d| d as u8);
    (!digits.is_empty() && digits.len() % 2 == 0).then(|| digits.chunks_exact(2).map(|p| Some(digit(p[0])? << 4 | digit(p[1])?)).collect())?
}
/// Server dan alamat sampul Spotify. Server lain tidak pernah dihubungi.
fn address(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_at(rest.find('/')?);
    [".scdn.co", ".spotifycdn.com"].iter().any(|s| host.ends_with(s)).then_some((host, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(position: Option<f64>) -> Told {
        Told { app: Some("Music".into()), title: Some(" Lagu ".into()), artist: Some("A".into()), length: Some(200.5), position, at: Some(1_700_000_000.25), rate: Some(1.0), playing: Some(true), ..Default::default() }
    }

    #[test]
    fn baris_dari_pendengar_menjadi_lagu() {
        let line = r#"{"track":{"app":"Music","id":"com.apple.Music","title":"Lagu","artist":"A","length":200.5,"position":3,"at":1700000000.25,"rate":1,"playing":true}}"#;
        let Ok(Line::Track(Some(t))) = serde_json::from_str(line) else { panic!("tidak terbaca") };
        let now = 1_700_000_010_250;
        let got = track(&t, None, now).unwrap();
        assert_eq!((got.title.as_str(), got.album.as_str(), got.length, got.position, got.at), ("Lagu", "", 200_500, 3000, 1_700_000_000_250));
        assert!(got.playing && got.can_seek && got.now(now) == 13_000 && got.key() == key(&t));
        assert!(matches!(serde_json::from_str(r#"{"track":null}"#), Ok(Line::Track(None))) && matches!(serde_json::from_str(r#"{"art":"AQID"}"#), Ok(Line::Art(a)) if a == "AQID"));
        let paused = Told { rate: Some(0.0), length: Some(f64::MAX), ..t };
        let got = track(&paused, None, now).unwrap();
        assert!(!got.playing && got.length == 0 && !got.can_seek && got.rate == 1.0);
        assert!(track(&Told::default(), None, now).is_none());
    }

    #[test]
    fn posisi_yang_tidak_disebut_dilanjutkan() {
        let now = 1_700_000_010_250;
        let before = track(&song(Some(3.0)), None, now).unwrap();
        assert_eq!(track(&song(None), Some(&before), now).map(|t| (t.position, t.at)), Some((13_000, now)));
        let other = Told { title: Some("Lain".into()), ..song(None) };
        assert_eq!(track(&other, Some(&before), now).map(|t| t.position), Some(0));
    }

    #[test]
    fn kabar_pemutar_dipakai_bila_pendengarnya_diam() {
        let now = Instant::now();
        let mut h = Heard { player: Some(song(None)), since: Some(now), ..Default::default() };
        assert_eq!(pick(&h, now), (None, false, Some(PATIENCE)), "pendengarnya ditunggu dulu");
        assert_eq!(pick(&h, now + PATIENCE), (Some(&song(None)), true, None));
        h.proven = true;
        assert_eq!(pick(&h, now + PATIENCE), (None, false, None), "diamnya berarti memang tidak ada yang diputar");
        h.system = Some(song(Some(1.0)));
        assert_eq!(pick(&h, now), (Some(&song(Some(1.0))), false, None));
    }

    #[test]
    fn sampul_dari_pemutarnya() {
        assert_eq!(unhex("«data tdtaFFD8ff00»\n"), Some(vec![0xFF, 0xD8, 0xFF, 0]));
        assert_eq!((unhex("missing value"), unhex("«data tdta»"), unhex("«data tdtaFFD»"), unhex("«data tdtaZZ»")), (None, None, None, None));
        assert_eq!(address("https://i.scdn.co/image/ab67"), Some(("i.scdn.co", "/image/ab67")));
        assert_eq!((address("http://i.scdn.co/a"), address("https://contoh.com/scdn.co"), address("https://scdn.co.contoh.com/a")), (None, None, None));
    }
}
