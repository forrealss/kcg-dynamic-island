//! Menangkap layar, dan membaca tulisannya dengan pengenal teks bawaan Windows, tanpa internet.
use windows::{
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::{
        Foundation::{HWND, LPARAM, RECT, TRUE},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::*,
        },
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, Result},
};

/// Persegi dalam piksel layar.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    pub fn right(&self) -> i32 {
        self.left + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.top + self.h
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.left && y >= self.top && x < self.right() && y < self.bottom()
    }
    /// Bagian yang sama-sama dimiliki; kosong bila tidak bersinggungan.
    pub fn cross(&self, o: Area) -> Area {
        let (left, top) = (self.left.max(o.left), self.top.max(o.top));
        Area { left, top, w: (self.right().min(o.right()) - left).max(0), h: (self.bottom().min(o.bottom()) - top).max(0) }
    }
    /// Persegi terkecil yang memuat keduanya; yang kosong diabaikan.
    pub fn with(&self, o: Area) -> Area {
        if self.w <= 0 || self.h <= 0 {
            return o;
        }
        if o.w <= 0 || o.h <= 0 {
            return *self;
        }
        let (left, top) = (self.left.min(o.left), self.top.min(o.top));
        Area { left, top, w: self.right().max(o.right()) - left, h: self.bottom().max(o.bottom()) - top }
    }
    pub fn grown(&self, by: i32) -> Area {
        Area { left: self.left - by, top: self.top - by, w: self.w + by * 2, h: self.h + by * 2 }
    }
    pub fn moved(&self, dx: i32, dy: i32) -> Area {
        Area { left: self.left + dx, top: self.top + dy, ..*self }
    }
}

/// Gambar semua monitor sekaligus: BGRX, baris atas lebih dulu.
pub struct Shot {
    pub area: Area,
    pub pixels: Vec<u8>,
}

impl Shot {
    /// Potongannya saja; None bila tidak ada yang tersisa.
    pub fn crop(&self, area: Area) -> Option<(u32, u32, Vec<u8>)> {
        let a = self.area.cross(area);
        if a.w < 1 || a.h < 1 {
            return None;
        }
        let (stride, from) = (self.area.w as usize * 4, (a.left - self.area.left) as usize * 4);
        let rows = (a.top - self.area.top) as usize..(a.bottom() - self.area.top) as usize;
        Some((a.w as u32, a.h as u32, rows.flat_map(|y| &self.pixels[y * stride + from..y * stride + from + a.w as usize * 4]).copied().collect()))
    }
}

/// None bila Windows menolak, misalnya saat layar terkunci.
pub fn grab() -> Option<Shot> {
    unsafe {
        let of = |i| GetSystemMetrics(i);
        let area = Area { left: of(SM_XVIRTUALSCREEN), top: of(SM_YVIRTUALSCREEN), w: of(SM_CXVIRTUALSCREEN), h: of(SM_CYVIRTUALSCREEN) };
        let surface = crate::gfx::Surface::new(area.w, area.h).ok()?;
        let screen = GetDC(None);
        let ok = BitBlt(surface.dc, 0, 0, area.w, area.h, Some(screen), area.left, area.top, SRCCOPY | CAPTUREBLT).is_ok();
        ReleaseDC(None, screen);
        ok.then(|| Shot { area, pixels: surface.pixels().to_vec() })
    }
}

/// Jendela ini tidak ikut terlihat di tangkapan layar atau berbagi layar.
pub fn hide(window: isize, hidden: bool) {
    let _ = unsafe { SetWindowDisplayAffinity(HWND(window as *mut _), if hidden { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) };
}

/// Jendela aplikasi lain yang terlihat, dari yang paling depan.
pub fn windows() -> Vec<Area> {
    extern "system" fn add(hwnd: HWND, all: LPARAM) -> BOOL {
        unsafe {
            let mut id = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut id));
            if hwnd == GetShellWindow() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || id == std::process::id() {
                return TRUE;
            }
            let (mut cloaked, mut r) = (0u32, RECT::default());
            // Yang tersembunyi berada di desktop virtual lain; lapisan tembus klik bukan jendela yang dimaksud pengguna.
            let away = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4).is_ok() && cloaked != 0;
            let through = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
            if !away && !through && DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32).is_ok() && r.right - r.left > 40 && r.bottom - r.top > 20 {
                (*(all.0 as *mut Vec<Area>)).push(Area { left: r.left, top: r.top, w: r.right - r.left, h: r.bottom - r.top });
            }
            TRUE
        }
    }
    let mut all: Vec<Area> = vec![];
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut all as isize)) };
    all
}

/// Windows belum memasang satu pun bahasa pengenal teks.
pub fn no_reader() -> bool {
    OcrEngine::AvailableRecognizerLanguages().and_then(|l| l.Size()).unwrap_or(0) == 0
}
/// Sisi terpanjang gambar yang bisa dibaca.
pub fn longest() -> u32 {
    OcrEngine::MaxImageDimension().unwrap_or(2600)
}

/// Membaca tulisan di gambar; dipanggil dari thread latar.
pub fn read_text((w, h): (u32, u32), pixels: &[u8]) -> Result<String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| OcrEngine::TryCreateFromLanguage(&OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?))?;
    let writer = DataWriter::new()?;
    writer.WriteBytes(pixels)?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, w as i32, h as i32, BitmapAlphaMode::Ignore)?;
    let found = engine.RecognizeAsync(&bitmap)?.join()?;
    let _ = bitmap.Close();
    let mut lines = vec![];
    for line in found.Lines()? {
        lines.push(join(line.Words()?.into_iter().filter_map(|w| w.Text().ok()).map(|t| t.to_string_lossy())));
    }
    Ok(lines.join("\n"))
}

/// Pengenalnya memisahkan tiap huruf Jepang dan Mandarin dengan spasi.
fn join(words: impl Iterator<Item = String>) -> String {
    let dense = |c: Option<char>| c.is_some_and(|c| matches!(c, '\u{3000}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{FF00}'..='\u{FFEF}'));
    words.fold(String::new(), |mut line, word| {
        if !line.is_empty() && !word.is_empty() && !(dense(line.chars().next_back()) && dense(word.chars().next())) {
            line.push(' ');
        }
        line + &word
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn potongan_gambar() {
        let shot = Shot { area: Area { left: -2, top: 1, w: 4, h: 3 }, pixels: (0..4 * 3u8).flat_map(|i| [i, 0, 0, 0]).collect() };
        let (w, h, px) = shot.crop(Area { left: -1, top: 2, w: 2, h: 99 }).unwrap();
        assert_eq!((w, h, px.chunks(4).map(|p| p[0]).collect::<Vec<_>>()), (2, 2, vec![5, 6, 9, 10]));
        assert!(shot.crop(Area { left: 50, top: 2, w: 2, h: 9 }).is_none() && shot.crop(Area::default()).is_none());
        let (a, b) = (Area { left: 0, top: 0, w: 10, h: 10 }, Area { left: 20, top: 5, w: 5, h: 20 });
        assert_eq!((a.with(b), a.cross(b).w, a.with(Area::default())), (Area { left: 0, top: 0, w: 25, h: 25 }, 0, a));
    }

    #[test]
    fn huruf_rapat_tidak_diberi_spasi() {
        let all = |w: &[&str]| join(w.iter().map(|w| (*w).to_owned()));
        assert_eq!(all(&["Halo", "dunia"]), "Halo dunia");
        assert_eq!(all(&["日", "本", "語", "OK"]), "日本語 OK");
    }

    #[test]
    #[ignore = "menangkap layar di memori saja; isinya tidak dilihat dan tidak disimpan"]
    fn layar_ditangkap_dan_notch_disembunyikan() {
        let start = std::time::Instant::now();
        let shot = grab().unwrap();
        println!("{} x {} dalam {:?}", shot.area.w, shot.area.h, start.elapsed());
        assert!(shot.area.w >= 640 && shot.pixels.len() == (shot.area.w * shot.area.h * 4) as usize);
        assert!(windows().iter().all(|w| w.w > 40 && w.h > 20));
        // Jendela notch yang sebenarnya, tetapi tidak pernah ditampilkan.
        let notch = crate::win::window::Window::new().unwrap();
        for (hidden, wanted) in [(true, WDA_EXCLUDEFROMCAPTURE), (false, WDA_NONE)] {
            hide(notch.hwnd.0 as isize, hidden);
            let mut now = 0;
            unsafe { GetWindowDisplayAffinity(notch.hwnd, &mut now) }.unwrap();
            assert_eq!(now, wanted.0);
        }
    }

    #[test]
    #[ignore = "memakai pengenal teks Windows pada gambar buatan"]
    fn tulisan_terbaca() {
        use crate::{geom::rect, gfx::{Gfx, Surface, Txt}, theme::{BLACK, WHITE}};
        let _ = unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) };
        let (g, s) = (Gfx::new().unwrap(), Surface::new(700, 160).unwrap());
        g.begin(&s).unwrap();
        g.fill(rect(0.0, 0.0, 700.0, 160.0), 0.0, WHITE);
        g.text("Rapat pukul 10.00", rect(20.0, 10.0, 660.0, 60.0), Txt::new(40.0, BLACK));
        g.text("di ruang Melati", rect(20.0, 80.0, 660.0, 60.0), Txt::new(40.0, BLACK));
        g.end().unwrap();
        assert!(!no_reader() && longest() > 1000);
        let text = read_text((700, 160), s.pixels()).unwrap();
        assert!(text.contains("Rapat pukul") && text.contains('\n') && text.contains("Melati"), "{text}");
    }
}
