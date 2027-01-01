//! Halaman PDF untuk pratinjau, digambar program dari poppler-utils.
use super::tools;
use crate::{
    gfx::{Error, Picture, Result},
    win::{icons, images},
};

pub struct Pdf {
    path: String,
    /// Lebar dan tinggi tiap halaman seperti tampilnya, dalam titik (1/72 inci).
    sizes: Vec<(f32, f32)>,
    count: usize,
}
/// Halaman sesudah ini dianggap seukuran halaman pertama.
const MEASURED: &str = "400";

/// Semuanya dipanggil dari thread latar.
impl Pdf {
    /// Galat bila berkasnya rusak atau dikunci kata sandi.
    pub fn open(path: &str) -> Result<Pdf> {
        let text = tools::bytes("pdfinfo", &["-f", "1", "-l", MEASURED, path], &[], 15).ok_or(Error)?;
        let (count, sizes) = measure(&String::from_utf8_lossy(&text));
        if count == 0 { Err(Error) } else { Ok(Pdf { path: path.to_owned(), sizes, count }) }
    }
    pub fn count(&self) -> usize {
        self.count
    }
    fn size(&self, i: usize) -> (f32, f32) {
        self.sizes.get(i).or(self.sizes.first()).copied().unwrap_or((595.0, 842.0))
    }
    /// Perbandingan tinggi terhadap lebar.
    pub fn ratio(&self, i: usize) -> f32 {
        let (w, h) = self.size(i);
        h / w
    }
    pub fn render(&self, i: usize, width: u32) -> Result<Picture> {
        let ((points, _), page) = (self.size(i), (i + 1).to_string());
        let to = (width.max(1), ((width as f32 * self.ratio(i)).round() as u32).max(1));
        let dense = format!("{:.4}", 72.0 * f64::from(to.0) / f64::from(points));
        let data = tools::bytes("pdftoppm", &["-cropbox", "-f", &page, "-l", &page, "-r", &dense, &self.path], &[], 30).ok_or(Error)?;
        let (size, px) = pixels(&data).ok_or(Error)?;
        // Poppler membulatkan ukurannya ke atas, jadi bisa berlebih satu piksel.
        let near = size.0.abs_diff(to.0) <= 2 && size.1.abs_diff(to.1) <= 2;
        Ok(icons::picture(to.0, to.1, if near { trimmed(size, &px, to) } else { images::scale(size, &px, to)? }))
    }
}
/// Jumlah halaman dan ukuran tiap halaman dari keluaran pdfinfo. Halaman yang diputar sudah ditukar lebar dan tingginya.
fn measure(text: &str) -> (usize, Vec<(f32, f32)>) {
    let value = |l: &str, name: &str| l.strip_prefix(name).and_then(|r| r.trim_start().strip_prefix(':').map(|v| v.trim().to_owned()));
    let count = text.lines().find_map(|l| value(l, "Pages")?.parse().ok()).unwrap_or(0);
    let mut all: Vec<(f32, f32)> = vec![];
    // "Page    1 size: 612 x 792 pts (letter)", lalu "Page    1 rot:  90".
    for line in text.lines().filter_map(|l| l.strip_prefix("Page ")) {
        let line = line.trim_start().trim_start_matches(|c: char| c.is_ascii_digit()).trim_start();
        if let Some(size) = value(line, "size") {
            let n: Vec<f32> = size.split_whitespace().filter_map(|w| w.parse().ok()).collect();
            all.extend(n.get(..2).filter(|n| n[0] > 0.0 && n[1] > 0.0).map(|n| (n[0], n[1])));
        } else if let (Some("90" | "270"), Some(last)) = (value(line, "rot").as_deref(), all.last_mut()) {
            *last = (last.1, last.0);
        }
    }
    (count, all)
}
/// Membaca gambar PPM menjadi BGRA.
fn pixels(data: &[u8]) -> Option<((u32, u32), Vec<u8>)> {
    let (mut at, mut head) = (0, vec![]);
    while head.len() < 4 {
        let word = data.get(at..)?.iter().position(u8::is_ascii_whitespace)?;
        if word > 0 {
            head.push(std::str::from_utf8(&data[at..at + word]).ok()?);
        }
        at += word + 1;
    }
    let (w, h) = (head[1].parse::<u32>().ok()?, head[2].parse::<u32>().ok()?);
    let body = data.get(at..at + w as usize * h as usize * 3).filter(|_| head[0] == "P6" && head[3] == "255")?;
    Some(((w, h), body.chunks_exact(3).flat_map(|p| [p[2], p[1], p[0], 255]).collect()))
}
/// Memotong kelebihannya, atau menambah putih bila kurang.
fn trimmed((w, h): (u32, u32), px: &[u8], (tw, th): (u32, u32)) -> Vec<u8> {
    let (w, tw, wide) = (w as usize, tw as usize, w.min(tw) as usize * 4);
    let mut to = vec![255u8; tw * th as usize * 4];
    for y in 0..h.min(th) as usize {
        to[y * tw * 4..][..wide].copy_from_slice(&px[y * w * 4..][..wide]);
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ukuran_halaman() {
        let text = "Title:          x\nPages:          3\nEncrypted:      no\nPage    1 size: 612 x 792 pts (letter)\nPage    1 rot:  0\nPage    2 size: 595.276 x 841.89 pts (A4)\nPage    2 rot:  90\nFile size:      1000 bytes\n";
        assert_eq!(measure(text), (3, vec![(612.0, 792.0), (841.89, 595.276)]));
        assert_eq!(measure("Pages: 1\nPage size:      612 x 792 pts (letter)\nPage rot:       0\n"), (1, vec![(612.0, 792.0)]));
        assert_eq!(measure(""), (0, vec![]));
    }

    #[test]
    fn gambar_ppm_dipotong_ke_ukurannya() {
        let (size, px) = pixels(b"P6\n2 1\n255\n\x01\x02\x03\x20\x0A\x09").unwrap();
        assert_eq!((size, &px[..]), ((2, 1), &[3, 2, 1, 255, 9, 10, 32, 255][..]));
        assert!(pixels(b"P6\n2 1\n255\n\x01").is_none() && pixels(b"").is_none());
        assert_eq!(trimmed(size, &px, (1, 2)), [3, 2, 1, 255, 255, 255, 255, 255]);
    }
}
