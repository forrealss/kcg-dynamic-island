//! Mengikuti pemutar musik apa pun lewat MPRIS, standar kontrol media di desktop Linux.
use super::{
    bus::{self, Look, Props, Session},
    tools,
};
use crate::{
    clock::unix_ms,
    core::media::{Track, tone},
    gfx::Picture,
    news::{Link, News},
    shared::media::Ask,
    theme::Color,
    win::{http, icons, media::decode},
};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread::{sleep, spawn},
    time::Duration,
};
use zbus::zvariant::{ObjectPath, Value};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// Sisi sampul yang disimpan; cukup tajam untuk layar 200 persen.
const COVER: u32 = 272;
const LARGEST: u64 = 20_000_000;

/// Keadaan satu pemutar. Setiap pemutar mengisi datanya dengan caranya sendiri, jadi tipe yang meleset diabaikan.
struct Song {
    service: String,
    track: Track,
    /// Posisi seperti yang dilaporkan pemutarnya.
    told: i64,
    /// Penanda lagu untuk menggeser posisinya.
    id: Option<String>,
    /// Alamat sampul seperti yang ditulis pemutarnya; belum diperiksa.
    art: String,
}

pub fn start(link: Link) -> Sender<Ask> {
    let (to, from) = channel::<Ask>();
    let me = to.clone();
    spawn(move || {
        let jumped = Arc::new(AtomicBool::new(false));
        let jump = jumped.clone();
        let rules = [
            "type='signal',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',path='/org/mpris/MediaPlayer2'",
            "type='signal',interface='org.mpris.MediaPlayer2.Player',member='Seeked',path='/org/mpris/MediaPlayer2'",
            "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'",
        ];
        bus::listen(Session, &rules, move |m| {
            if m.header().member().is_some_and(|m| m.as_str() == "Seeked") {
                jump.store(true, Relaxed);
            }
            let _ = me.send(Ask::Changed);
        });
        let (mut followed, mut shown) = (None::<Song>, None::<Track>);
        let (mut cover_of, turn) = ((String::new(), String::new()), Arc::new(AtomicU64::new(0)));
        let mut wait = Duration::ZERO;
        loop {
            match from.recv_timeout(wait) {
                Ok(Ask::Changed) | Err(RecvTimeoutError::Timeout) => {}
                Ok(ask) => followed.iter().for_each(|s| s.run(ask)),
                Err(RecvTimeoutError::Disconnected) => return,
            }
            // Satu pergantian lagu memicu banyak sinyal; cukup dibaca sekali setelah reda.
            sleep(Duration::from_millis(60));
            while let Ok(ask) = from.try_recv() {
                followed.iter().for_each(|s| s.run(ask));
            }
            let before = followed.take();
            followed = pick(songs(), before.as_ref().map(|b| b.service.as_str()));
            if let (Some(new), Some(old), false) = (&mut followed, &before, jumped.swap(false, Relaxed))
                && (&new.service, new.track.key()) == (&old.service, old.track.key())
                && (new.told, old.told) == (0, 0)
            {
                // Sebagian pemutar selalu melaporkan posisi nol, jadi dihitung sendiri sejak lagunya mulai.
                new.track.position = old.track.now(new.track.at);
            }
            let track = followed.as_ref().map(|s| s.track.clone());
            // Sebagian pemutar baru mengisi datanya belakangan, jadi yang belum lengkap dibaca lagi.
            let whole = track.as_ref().is_some_and(|t| t.length > 0 && !t.artist.is_empty());
            wait = if track.as_ref().is_none_or(|t| !t.playing) || whole { Duration::from_secs(3600) } else { Duration::from_millis(3500) };
            let steady = match (&shown, &track) {
                (Some(a), Some(b)) => unchanged(a, b),
                (a, b) => a == b,
            };
            if !steady {
                link.send(News::Media(track.clone()));
                shown = track;
            }
            let cover = followed.as_ref().map(|s| (s.track.key(), s.art.clone())).unwrap_or_default();
            if cover != cover_of {
                let mine = turn.fetch_add(1, Relaxed) + 1;
                if cover.1.is_empty() { link.send(News::Cover(None)) } else { bring(cover.1.clone(), mine, turn.clone(), link.clone()) }
                cover_of = cover;
            }
        }
    });
    to
}
/// Lagu dan keadaannya sama. Selisih posisi yang kecil hanya jeda membacanya, bukan lompatan.
fn unchanged(a: &Track, b: &Track) -> bool {
    let still = |t: &Track| Track { position: 0, at: 0, ..t.clone() };
    still(a) == still(b) && (a.now(b.at) - b.position).abs() < 700
}

fn songs() -> Vec<Song> {
    let names: Vec<String> = bus::ask(Session, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", &()).unwrap_or_default();
    // playerctld hanya mengulang pemutar lain, jadi lagunya akan terhitung dua kali.
    let players = names.into_iter().filter(|n| n.starts_with(PREFIX) && !n.ends_with(".playerctld"));
    players
        .filter_map(|n| {
            let mut song = Song::read(&n, &bus::props(Session, &n, PATH, PLAYER)?, unix_ms())?;
            // Semua peramban berbasis Chromium terdaftar dengan nama layanan yang sama; nama aslinya ada di Identity.
            let name = bus::prop(Session, &n, PATH, "org.mpris.MediaPlayer2", "Identity").and_then(|v| bus::text(&v)).unwrap_or_default().replace(['/', '\\', '!'], " ");
            if !name.trim().is_empty() {
                song.track.app = format!("{}/{}", song.track.app.replace("chromium", "chrome"), name.trim());
            }
            Some(song)
        })
        .collect()
}
/// Tetap pada pemutar yang sama selama bisa. Kalau tidak, menjeda lagu lalu menekan putar bisa mengenai aplikasi lain.
fn pick(all: Vec<Song>, followed: Option<&str>) -> Option<Song> {
    let rank = |s: &Song| (s.track.playing, Some(s.service.as_str()) == followed);
    all.into_iter().max_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| b.service.cmp(&a.service)))
}

fn field<'a>(v: &'a Value<'a>, name: &str) -> Option<&'a Value<'a>> {
    match v {
        Value::Value(v) => field(v, name),
        Value::Dict(d) => d.iter().find(|(k, _)| matches!(k, Value::Str(s) if s.as_str() == name)).map(|e| e.1),
        _ => None,
    }
}
/// Teks, atau beberapa teks yang digabung; sebagian pemutar menulis nama artisnya sebagai daftar.
fn words(v: Option<&Value>) -> String {
    let Some(v) = v else { return String::new() };
    let text = bus::text(v).unwrap_or_else(|| bus::list(v).iter().filter_map(bus::text).filter(|t| !t.trim().is_empty()).collect::<Vec<_>>().join(", "));
    text.trim().chars().take(500).collect()
}
/// Mikrodetik menjadi milidetik. Siaran langsung sering melaporkan panjang yang mustahil.
fn milli(micro: Option<f64>) -> i64 {
    micro.filter(|m| *m > 0.0 && *m < 1e12).map_or(0, |m| (m / 1000.0) as i64)
}

impl Song {
    /// None bila pemutarnya terbuka tetapi tidak memuat lagu.
    fn read(service: &str, p: &Props, now: i64) -> Option<Song> {
        let song = |name: &str| p.get("Metadata").and_then(|m| field(m, name));
        let (title, state) = (words(song("xesam:title")), p.text("PlaybackStatus"));
        if title.is_empty() || state == "Stopped" {
            return None;
        }
        // Yang tidak disebutkan dianggap boleh.
        let can = |name: &str| p.get(name).and_then(|v| bus::yes(v)).unwrap_or(true);
        let (length, told) = (milli(song("mpris:length").and_then(bus::number)), milli(p.number("Position")));
        let artist = Some(words(song("xesam:artist"))).filter(|a| !a.is_empty()).unwrap_or_else(|| words(song("xesam:albumArtist")));
        Some(Song {
            service: service.into(),
            track: Track {
                app: service.strip_prefix(PREFIX)?.split(".instance").next()?.into(),
                title,
                artist,
                album: words(song("xesam:album")),
                playing: state == "Playing",
                can_seek: can("CanControl") && can("CanSeek") && length > 0,
                can_next: can("CanControl") && can("CanGoNext"),
                can_previous: can("CanControl") && can("CanGoPrevious"),
                length,
                position: told,
                at: now,
                rate: p.number("Rate").filter(|r| *r > 0.0).unwrap_or(1.0),
            },
            told,
            id: song("mpris:trackid").and_then(bus::text).filter(|i| i.starts_with('/') && !i.ends_with("/NoTrack")),
            art: words(song("mpris:artUrl").filter(|v| bus::text(v).is_some_and(|t| t.len() <= 500))),
        }
        .with_data(song("mpris:artUrl")))
    }
    /// Sampul yang ditulis langsung di alamatnya jauh lebih panjang daripada teks biasa.
    fn with_data(mut self, art: Option<&Value>) -> Song {
        if let Some(t) = art.and_then(bus::text).filter(|t| t.len() > 500 && (t.len() as u64) < LARGEST / 3 * 4) {
            self.art = t;
        }
        self
    }
    fn run(&self, ask: Ask) {
        let send = |member: &str| bus::send(Session, &self.service, PATH, PLAYER, member, &());
        match ask {
            Ask::Toggle => send("PlayPause"),
            Ask::Next => send("Next"),
            Ask::Previous => send("Previous"),
            Ask::Seek(ms) => match self.id.as_deref().and_then(|i| ObjectPath::try_from(i).ok()) {
                Some(id) => bus::send(Session, &self.service, PATH, PLAYER, "SetPosition", &(id, ms * 1000)),
                None => bus::send(Session, &self.service, PATH, PLAYER, "Seek", &((ms - self.track.now(unix_ms())) * 1000)),
            },
            Ask::Changed => true,
        };
    }
}

// ---------------------------------------------------------------- sampul

/// Mengambil sampulnya tanpa menahan kabar lain. Yang lama datang didahului kabar kosong, supaya sampul lagu sebelumnya tidak menetap.
fn bring(address: String, mine: u64, turn: Arc<AtomicU64>, link: Link) {
    spawn(move || {
        let (to, from) = channel();
        spawn(move || {
            let read = || cover(&address);
            // Sebagian pemutar baru menulis berkas sampulnya sesaat setelah mengabarkannya.
            let _ = to.send(read().or_else(|| {
                sleep(Duration::from_millis(900));
                read()
            }));
        });
        let tell = |c| {
            if turn.load(Relaxed) == mine {
                link.send(News::Cover(c));
            }
        };
        match from.recv_timeout(Duration::from_millis(600)) {
            Ok(c) => tell(c),
            Err(_) => {
                tell(None);
                if let Ok(Some(c)) = from.recv() {
                    tell(Some(c));
                }
            }
        }
    });
}
fn cover(address: &str) -> Option<(Picture, Color)> {
    let (w, h, pixels) = decode(&fetch(address)?, COVER).ok()?;
    let color = tone(&pixels);
    Some((icons::picture(w, h, pixels), color))
}
/// Alamatnya bisa berasal dari halaman web, jadi tidak dipercaya: hanya berkas biasa, HTTPS, dan data gambar, dengan batas ukuran.
fn fetch(address: &str) -> Option<Vec<u8>> {
    if let Some(path) = tools::path_of(address) {
        // Perangkat dan pipa, misalnya /dev/zero, panjangnya nol; membacanya tidak akan pernah selesai.
        let m = fs::metadata(&path).ok().filter(|m| m.is_file() && (1..=LARGEST).contains(&m.len()))?;
        return fs::read(path).ok().filter(|b| b.len() as u64 <= m.len().max(LARGEST));
    }
    if let Some(data) = address.strip_prefix("data:image/") {
        return tools::from_base64(data.split_once(";base64,")?.1);
    }
    let (host, path) = web(address)?;
    http::get(&host, &path).ok().filter(|r| r.0 == 200).map(|r| r.1)
}
/// Nama server dan alamat di dalamnya; None bila bukan HTTPS biasa.
fn web(address: &str) -> Option<(String, String)> {
    let rest = address.strip_prefix("https://")?.split('#').next()?;
    let (host, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let plain = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    // Alamat lama yang masih ditulis sebagian versi Spotify.
    let moved = host == "open.spotify.com" && path.starts_with("/image/");
    plain.then(|| (if moved { "i.scdn.co".into() } else { host.into() }, if path.starts_with('/') { path.into() } else { format!("/{path}") }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use zbus::zvariant::OwnedValue;

    fn player(status: &str, title: &str, more: &[(&str, Value<'static>)]) -> Props {
        let own = |v: Value<'static>| v.try_into_owned().unwrap();
        let song: HashMap<String, Value> = [
            ("xesam:title".to_owned(), Value::from(title.to_owned())),
            ("xesam:artist".to_owned(), Value::from(vec!["Satu".to_owned(), "Dua".to_owned()])),
            ("mpris:length".to_owned(), Value::from(200_000_000i64)),
            ("mpris:trackid".to_owned(), Value::from(ObjectPath::try_from("/lagu/1").unwrap())),
        ]
        .into();
        let mut p: HashMap<String, OwnedValue> = [("PlaybackStatus".to_owned(), own(status.to_owned().into())), ("Metadata".to_owned(), own(song.into())), ("Position".to_owned(), own(5_000_000i64.into()))].into();
        p.extend(more.iter().map(|(k, v)| ((*k).to_owned(), v.try_to_owned().unwrap())));
        p
    }

    #[test]
    fn keadaan_pemutar_menjadi_lagu() {
        let s = Song::read("org.mpris.MediaPlayer2.firefox.instance_1_42", &player("Playing", " Judul ", &[("CanGoNext", false.into())]), 1000).unwrap();
        let t = &s.track;
        assert_eq!((t.app.as_str(), t.title.as_str(), t.artist.as_str()), ("firefox", "Judul", "Satu, Dua"));
        assert_eq!((t.length, t.position, t.at, t.rate, t.playing), (200_000, 5_000, 1000, 1.0, true));
        assert!(t.can_seek && !t.can_next && t.can_previous && s.id.as_deref() == Some("/lagu/1"));
        assert!(Song::read("org.mpris.MediaPlayer2.x", &player("Stopped", "a", &[]), 0).is_none());
        assert!(Song::read("org.mpris.MediaPlayer2.x", &player("Playing", " ", &[]), 0).is_none());
    }

    #[test]
    fn pemutar_yang_berbunyi_lalu_yang_diikuti() {
        let s = |name: &str, status: &str| Song::read(&format!("{PREFIX}{name}"), &player(status, name, &[]), 0).unwrap();
        let name = |all: Vec<Song>, now: Option<&str>| pick(all, now).unwrap().track.title;
        assert_eq!(name(vec![s("a", "Paused"), s("b", "Playing")], Some("org.mpris.MediaPlayer2.a")), "b");
        assert_eq!(name(vec![s("a", "Paused"), s("b", "Paused")], Some("org.mpris.MediaPlayer2.b")), "b");
        assert_eq!(name(vec![s("b", "Paused"), s("a", "Paused")], None), "a");
        assert!(pick(vec![], None).is_none());
    }

    #[test]
    fn posisi_yang_maju_biasa_bukan_perubahan() {
        let t = Track { title: "x".into(), playing: true, position: 1000, at: 0, length: 100_000, rate: 1.0, ..Default::default() };
        assert!(unchanged(&t, &Track { position: 5_100, at: 4_000, ..t.clone() }));
        assert!(!unchanged(&t, &Track { position: 30_000, at: 4_000, ..t.clone() }));
        assert!(!unchanged(&t, &Track { playing: false, ..t.clone() }));
    }

    #[test]
    fn alamat_sampul_yang_dipercaya() {
        assert_eq!(web("https://i.scdn.co/image/ab?x=1#y"), Some(("i.scdn.co".into(), "/image/ab?x=1".into())));
        assert_eq!(web("https://open.spotify.com/image/ab"), Some(("i.scdn.co".into(), "/image/ab".into())));
        assert_eq!([web("http://contoh.id/a"), web("https://a@b.id/"), web("https://b.id:99/")], [None, None, None]);
        assert!(fetch("file:///dev/zero").is_none() && fetch("ftp://x/y").is_none());
        assert_eq!(fetch("data:image/png;base64,aGFp"), Some(b"hai".to_vec()));
    }
}
