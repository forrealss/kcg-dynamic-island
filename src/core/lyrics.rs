//! Lirik: membaca LRC, menentukan baris yang dinyanyikan, dan mencarinya di lrclib.net.
use super::media::Track;
use crate::win::http;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Lyrics {
    /// Waktu mulai (milidetik) dan kata-katanya.
    pub lines: Vec<(i64, String)>,
    pub synced: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Loading,
    Ready(Lyrics),
    Instrumental,
    Missing,
    Offline,
    /// Bukan lagu, atau pencariannya dimatikan.
    Off,
}

impl Lyrics {
    pub fn plain(text: &str) -> Option<Lyrics> {
        let lines: Vec<_> = text.trim().lines().map(|l| (0, l.trim().to_owned())).collect();
        lines.iter().any(|l| !l.1.is_empty()).then_some(Lyrics { lines, synced: false })
    }

    pub fn lrc(text: &str) -> Option<Lyrics> {
        let (mut lines, mut shift) = (vec![], 0);
        for raw in text.lines() {
            let mut rest = raw.trim().trim_start_matches('\u{FEFF}');
            if let Some(v) = rest.to_ascii_lowercase().strip_prefix("[offset:").and_then(|v| v.strip_suffix(']')) {
                shift = v.trim().trim_start_matches('+').parse().unwrap_or(0);
                continue;
            }
            let mut stamps = vec![];
            while let Some((stamp, tail)) = rest.trim_start().strip_prefix('[').and_then(|r| r.split_once(']')) {
                let Some(ms) = stamp_ms(stamp) else { break };
                stamps.push(ms);
                rest = tail;
            }
            let words = without_word_stamps(rest);
            lines.extend(stamps.into_iter().map(|t| (t, words.clone())));
        }
        // Tag offset positif berarti lirik tampil lebih awal.
        lines.iter_mut().for_each(|l| l.0 = (l.0 - shift).max(0));
        lines.sort_by_key(|l| l.0);
        lines.iter().any(|l| !l.1.is_empty()).then_some(Lyrics { lines, synced: true })
    }

    /// Baris yang sedang dinyanyikan; None sebelum baris pertama.
    pub fn index(&self, at: i64) -> Option<usize> {
        if !self.synced {
            return None;
        }
        self.lines.partition_point(|l| l.0 <= at).checked_sub(1)
    }
    /// Perkiraan lama satu baris dinyanyikan, dalam milidetik. Penanda waktu hanya ada di awal baris, jadi dihitung dari kecepatan
    /// bernyanyi lagu ini sendiri.
    pub fn sung_for(&self, i: usize) -> i64 {
        let Some((start, words)) = self.lines.get(i).filter(|l| self.synced && !l.1.is_empty()) else { return 0 };
        let wanted = words.chars().count() as f64 * self.pace() + 250.0;
        let room = self.lines.get(i + 1).map_or(wanted, |n| (n.0 - start) as f64 * 0.95);
        wanted.min(room).max(0.0) as i64
    }
    /// Milidetik per huruf. Nilai tengahnya tidak terpengaruh jeda musik yang panjang di antara dua baris.
    fn pace(&self) -> f64 {
        let mut each: Vec<f64> = self.lines.windows(2).filter(|w| !w[0].1.is_empty() && w[1].0 > w[0].0).map(|w| (w[1].0 - w[0].0) as f64 / w[0].1.chars().count() as f64).collect();
        each.sort_by(f64::total_cmp);
        each.get(each.len() / 2).map_or(100.0, |p| p.clamp(40.0, 240.0))
    }
    /// Baris yang ditampilkan; untuk lirik tanpa penanda waktu, diperkirakan dari posisi lagunya.
    pub fn preview(&self, at: i64, length: i64) -> Option<usize> {
        if self.synced {
            return self.index(at);
        }
        let last = self.lines.len() - 1;
        let mut i = if length <= 0 { 0 } else { (at as f64 / length as f64 * self.lines.len() as f64) as usize }.min(last);
        while i < last && self.lines[i].1.is_empty() {
            i += 1;
        }
        Some(i)
    }
    pub fn next_at(&self, at: i64) -> Option<i64> {
        self.synced.then(|| self.lines.get(self.lines.partition_point(|l| l.0 <= at)).map(|l| l.0)).flatten()
    }
}

fn stamp_ms(s: &str) -> Option<i64> {
    let (m, rest) = s.trim().split_once(':')?;
    let sec: f64 = rest.replace(':', ".").parse().ok()?;
    (m.len() <= 3 && (0.0..60.0).contains(&sec)).then_some(m.parse::<i64>().ok()? * 60_000 + (sec * 1000.0).round() as i64)
}
/// Membuang penanda tiap kata, misalnya <00:12.30>.
fn without_word_stamps(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some((a, b)) = rest.split_once('<') {
        out.push_str(a);
        match b.split_once('>') {
            Some((inner, tail)) if stamp_ms(inner).is_some() => rest = tail,
            _ => {
                out.push('<');
                rest = b;
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Judul video biasa tidak perlu dikirim ke layanan lirik. Windows tidak membedakannya dari lagu, jadi dinilai dari bentuknya.
pub fn looks_like_song(t: &Track) -> bool {
    let app = t.app.to_lowercase();
    let browser = ["chrome", "msedge", "brave", "firefox", "opera", "vivaldi", "arc", "safari"].iter().any(|b| app.contains(b));
    (1..=120).contains(&t.title.chars().count()) && !t.title.contains("://") && (t.length == 0 || (40_000..=1_200_000).contains(&t.length)) && (!browser || !t.artist.is_empty())
}

#[derive(PartialEq, Debug)]
struct Query {
    track: String,
    artist: String,
    album: String,
}

const NOISE: [&str; 16] = ["official", "video", "audio", "lyric", "lyrics", "lirik", "visualizer", "visualiser", "mv", "m/v", "hd", "hq", "4k", "remaster", "remastered", "live"];

/// "Lagu (Official Video) feat. X" menjadi "Lagu".
fn clean(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find(['(', '[']) {
        out.push_str(&rest[..i]);
        let close = if rest[i..].starts_with('(') { ')' } else { ']' };
        let Some(end) = rest[i..].find(close) else { break };
        let inner = rest[i + 1..i + end].to_lowercase();
        let junk = inner.split(|c: char| !c.is_alphanumeric() && c != '/').any(|w| NOISE.contains(&w)) || ["feat", "ft"].iter().any(|f| inner.starts_with(f));
        out.push_str(if junk { " " } else { &rest[i..=i + end] });
        rest = &rest[i + end + 1..];
    }
    out.push_str(rest);
    let lower = out.to_lowercase();
    let cut = [" feat.", " feat ", " ft.", " ft ", " featuring "].iter().filter_map(|f| lower.find(f)).min().filter(|c| out.is_char_boundary(*c));
    out.truncate(cut.unwrap_or(out.len()));
    out.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches([' ', '-', '|']).to_owned()
}
fn clean_artist(s: &str) -> String {
    let s = s.trim();
    ["VEVO", " - Topic", " Official"].iter().find_map(|t| s.strip_suffix(t)).unwrap_or(s).trim_matches([' ', '-', ',']).to_owned()
}

/// Kandidat dari yang paling mungkin. Video di peramban sering menulis "Artis - Judul (Official Video)".
fn queries(t: &Track) -> Vec<Query> {
    let (title, artist) = (clean(&t.title), clean_artist(&t.artist));
    let q = |track: &str, artist: &str, album: &str| Query { track: track.into(), artist: artist.into(), album: album.into() };
    let mut list = vec![];
    if title.is_empty() {
        return list;
    }
    let parts = title.split_once(" - ").map(|(a, b)| (a.trim(), b.trim())).filter(|(a, b)| !a.is_empty() && !b.is_empty());
    if let Some((a, b)) = parts {
        list.push(q(b, a, ""));
        if !artist.is_empty() && !artist.eq_ignore_ascii_case(a) {
            list.push(q(a, b, ""));
        }
    }
    if !artist.is_empty() {
        let at = if parts.is_some() && t.album.is_empty() { list.len() } else { 0 };
        list.insert(at, q(&title, &artist, &t.album));
    } else if list.is_empty() {
        list.push(q(&title, "", ""));
    }
    list
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default, rename_all = "camelCase")]
struct Item {
    duration: f64,
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl Item {
    fn read(&self) -> Found {
        match self.synced_lyrics.as_deref().and_then(Lyrics::lrc).or_else(|| self.plain_lyrics.as_deref().and_then(Lyrics::plain)) {
            Some(l) => Found::Ready(l),
            None if self.instrumental => Found::Instrumental,
            None => Found::Missing,
        }
    }
}

/// Mencari lirik: simpanan di komputer dulu, lalu pencocokan persis, lalu pencarian bebas. Dijalankan di thread latar.
pub fn find(t: &Track, folder: &Path) -> Found {
    let file = folder.join(format!("{:016x}.json", hash(&format!("{}\n{}", t.key(), t.length / 1000))));
    if let Ok(text) = std::fs::read_to_string(&file)
        && let Ok(item) = serde_json::from_str::<Item>(&text)
    {
        return item.read();
    }
    let keep = |item: Item| {
        let _ = std::fs::create_dir_all(folder);
        if let Ok(text) = serde_json::to_string(&item) {
            let _ = std::fs::write(&file, text);
        }
        item.read()
    };
    let (seconds, mut plain) = ((t.length as f64 / 1000.0).round(), None);
    for q in queries(t) {
        let mut args = format!("track_name={}", http::escape(&q.track));
        if !q.artist.is_empty() {
            args += &format!("&artist_name={}", http::escape(&q.artist));
        }
        if !q.album.is_empty() {
            args += &format!("&album_name={}", http::escape(&q.album));
        }
        let Ok((status, body)) = http::get("lrclib.net", &format!("/api/get?{args}&duration={seconds}")) else { return Found::Offline };
        if status >= 500 || status == 429 {
            return Found::Offline;
        }
        if status == 200
            && let Ok(item) = serde_json::from_slice::<Item>(&body)
        {
            match item.read() {
                Found::Ready(l) if !l.synced => plain = plain.or(Some(item)),
                Found::Missing => {}
                _ => return keep(item),
            }
        }
        let Ok((_, body)) = http::get("lrclib.net", &format!("/api/search?{args}")) else { return Found::Offline };
        let mut near: Vec<Item> = serde_json::from_slice::<Vec<Item>>(&body).unwrap_or_default();
        near.retain(|i| seconds == 0.0 || (i.duration - seconds).abs() <= 4.0);
        near.sort_by(|a, b| (a.duration - seconds).abs().total_cmp(&(b.duration - seconds).abs()));
        if let Some(i) = near.iter().find(|i| matches!(i.read(), Found::Ready(l) if l.synced)) {
            return keep(i.clone());
        }
        plain = plain.or_else(|| near.into_iter().find(|i| matches!(i.read(), Found::Ready(_))));
    }
    plain.map_or(Found::Missing, keep)
}

/// FNV-1a, cukup untuk nama berkas dan tidak berubah antarversi Rust.
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membaca_lrc() {
        let l = Lyrics::lrc("[ar:Seseorang]\n[offset:+500]\n[00:12.50][01:00.00]Halo <00:13.00>dunia\n[00:05:20] Awal\nbukan lirik").unwrap();
        assert!(l.synced);
        assert_eq!(l.lines, [(4700, "Awal".into()), (12_000, "Halo dunia".into()), (59_500, "Halo dunia".into())]);
        assert_eq!((l.index(0), l.index(4700), l.index(13_000)), (None, Some(0), Some(1)));
        assert_eq!(l.next_at(13_000), Some(59_500));
        assert_eq!(l.next_at(60_000), None);
        assert!(Lyrics::lrc("[00:01.00]\n[00:02.00] ").is_none());
    }

    #[test]
    fn kandidat_pencarian() {
        let t = |title: &str, artist: &str| Track { title: title.into(), artist: artist.into(), ..Default::default() };
        let q = queries(&t("Tulus - Hati-Hati di Jalan (Official Lyric Video)", "TulusVEVO"));
        assert_eq!((q[0].track.as_str(), q[0].artist.as_str()), ("Hati-Hati di Jalan", "Tulus"));
        assert_eq!(q.len(), 2);
        let q = queries(&t("Runtuh (feat. Fiersa Besari)", "Feby Putri"));
        assert_eq!((q[0].track.as_str(), q[0].artist.as_str()), ("Runtuh", "Feby Putri"));
        assert_eq!(clean("Lagu (Versi Akustik) [HD]"), "Lagu (Versi Akustik)");
        assert!(queries(&t("(Official Video)", "")).is_empty());
    }

    #[test]
    fn video_biasa_tidak_dicari() {
        let t = Track { app: "chrome".into(), title: "Cara memasak nasi".into(), length: 300_000, ..Default::default() };
        assert!(!looks_like_song(&t));
        assert!(looks_like_song(&Track { artist: "Seseorang".into(), ..t.clone() }));
        assert!(!looks_like_song(&Track { artist: "Seseorang".into(), length: 15_000, ..t }));
    }
}

/// Menghubungi layanan sungguhan; jalankan dengan `cargo test -- --ignored`.
#[cfg(test)]
mod online {
    use super::*;

    #[test]
    #[ignore = "butuh internet"]
    fn lirik_lagu_dan_simpanannya() {
        let dir = std::env::temp_dir().join(format!("kcgnotch-lirik-{}", std::process::id()));
        let t = Track { title: "Bohemian Rhapsody".into(), artist: "Queen".into(), length: 354_000, ..Default::default() };
        let Found::Ready(l) = find(&t, &dir) else { panic!("lirik tidak ditemukan") };
        assert!(l.synced && l.lines.len() > 20);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "disimpan untuk lain kali");
        assert!(find(&t, &dir) == Found::Ready(l), "dibaca lagi dari simpanan");
        std::fs::remove_dir_all(dir).unwrap();
        let none = Track { title: "qzxv judul yang tidak ada 8127".into(), artist: "qzxv".into(), length: 200_000, ..Default::default() };
        assert!(find(&none, &std::env::temp_dir()) == Found::Missing);
    }
}
