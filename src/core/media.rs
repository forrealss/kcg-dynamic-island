use crate::theme::Color;

/// Lagu yang sedang dibuka. Semua waktu dalam milidetik.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Track {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub can_seek: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub length: i64,
    pub position: i64,
    /// Kapan `position` dicatat, sejak 1970 (UTC).
    pub at: i64,
    pub rate: f64,
}

impl Track {
    pub fn key(&self) -> String {
        format!("{}|{}|{}", self.title, self.artist, self.album)
    }
    pub fn now(&self, unix: i64) -> i64 {
        let gone = if self.playing { ((unix - self.at).max(0) as f64 * self.rate) as i64 } else { 0 };
        (self.position + gone).clamp(0, if self.length > 0 { self.length } else { i64::MAX })
    }
    /// Nama pemutarnya, misalnya "Spotify" dari "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".
    pub fn player(&self) -> String {
        let id = self.app.rsplit('!').next().unwrap_or_default();
        let id = id.rsplit(['\\', '/']).next().unwrap_or(id).trim_end_matches(".exe");
        match id.to_lowercase().as_str() {
            "chrome" => "Chrome".into(),
            "msedge" => "Edge".into(),
            "firefox" | "308046b0af4a39cb" => "Firefox".into(),
            "microsoft.zunemusic" | "app" => String::new(),
            _ => {
                let mut c = id.chars();
                c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
            }
        }
    }
}

/// "3:07" atau "1:02:09".
pub fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Warna yang paling terasa dari piksel BGRA sebuah sampul.
pub fn tone(pixels: &[u8]) -> Color {
    const HUES: usize = 12;
    let (mut sums, mut all, mut colorful, mut count) = ([[0.0f64; 4]; HUES], [0.0f64; 3], 0.0, 0.0);
    for p in pixels.chunks_exact(4).step_by(7) {
        let (b, g, r) = (p[0] as f64, p[1] as f64, p[2] as f64);
        count += 1.0;
        for (sum, v) in all.iter_mut().zip([r, g, b]) {
            *sum += v;
        }
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        if high <= 0.0 {
            continue;
        }
        // Warna pekat yang tidak nyaris hitam paling menentukan kesannya.
        let w = (high - low) / high * (high / 255.0);
        colorful += w;
        let d = high - low;
        let hue = if d == 0.0 { 0.0 } else if high == r { (g - b) / d } else if high == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
        let at = ((hue + 6.0) % 6.0 / 6.0 * HUES as f64) as usize % HUES;
        for (sum, v) in sums[at].iter_mut().zip([w, w * r, w * g, w * b]) {
            *sum += v;
        }
    }
    let count = f64::max(count, 1.0);
    // Sampul hitam putih: rata-ratanya saja.
    let [r, g, b] = if colorful / count < 0.04 {
        all.map(|v| v / count)
    } else {
        let best = sums.iter().copied().max_by(|a, b| a[0].total_cmp(&b[0])).unwrap_or_default();
        [best[1] / best[0], best[2] / best[0], best[3] / best[0]]
    };
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posisi_maju_selama_diputar_dan_berhenti_di_ujung() {
        let t = Track { playing: true, position: 10_000, at: 1_000, length: 60_000, rate: 1.0, ..Default::default() };
        assert_eq!(t.now(6_000), 15_000);
        assert_eq!(t.now(999_000), 60_000);
        assert_eq!(Track { playing: false, ..t }.now(6_000), 10_000);
    }

    #[test]
    fn nama_pemutar() {
        let name = |a: &str| Track { app: a.into(), ..Default::default() }.player();
        assert_eq!(name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(name("chrome.exe"), "Chrome");
        assert_eq!(name("Chrome"), "Chrome");
    }

    #[test]
    fn warna_sampul_memilih_yang_paling_pekat() {
        let mut p = vec![];
        for i in 0..7000 {
            p.extend_from_slice(if i % 3 == 0 { &[20, 30, 220, 255] } else { &[128, 128, 128, 255] });
        }
        let c = tone(&p);
        assert!(c.r > 0.8 && c.g < 0.2, "{c:?}");
        let gray = tone(&[90, 90, 90, 255].repeat(700));
        assert!((gray.r - gray.b).abs() < 0.01);
    }
}
