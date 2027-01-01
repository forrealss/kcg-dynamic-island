//! Memutar berkas video atau suara dengan pemutar bawaan Windows, langsung ke sebuah jendela.
use crate::news::{Link, News};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        Media::MediaFoundation::*,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            LibraryLoader::LoadLibraryW,
        },
        UI::WindowsAndMessaging::*,
    },
    core::{BSTR, Interface, PCWSTR, Result, implement, w},
};

/// Kabar untuk pemiliknya, beserta nomor yang diberikan saat membukanya.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    /// Ukuran dan lamanya sudah diketahui.
    Ready,
    Ended,
    Failed,
}
pub struct Told(pub u64, pub Event);

pub struct Film {
    engine: IMFMediaEngine,
    /// Jendela tempat gambarnya; None untuk suara saja.
    screen: Option<HWND>,
}

#[implement(IMFMediaEngineNotify)]
struct Ear(Link, &'static str, u64);

impl IMFMediaEngineNotify_Impl for Ear_Impl {
    fn EventNotify(&self, event: u32, _a: usize, _b: u32) -> Result<()> {
        let e = match MF_MEDIA_ENGINE_EVENT(event as i32) {
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => Event::Ready,
            MF_MEDIA_ENGINE_EVENT_ENDED => Event::Ended,
            MF_MEDIA_ENGINE_EVENT_ERROR => Event::Failed,
            _ => return Ok(()),
        };
        self.0.send(News::Part(self.1, Box::new(Told(self.2, e))));
        Ok(())
    }
}

/// Alamat berkas sebagai file:///, dengan tanda khususnya disandikan.
fn address(path: &str) -> String {
    let escaped = path.replace('\\', "/").chars().fold(String::new(), |mut out, c| {
        match c {
            '%' | '#' | '?' | ' ' | '[' | ']' | '{' | '}' => out.push_str(&format!("%{:02X}", c as u32)),
            _ => out.push(c),
        }
        out
    });
    format!("file:{}{escaped}", if escaped.starts_with("//") { "" } else { "///" })
}

impl Film {
    /// Langsung diputar. `parent` jendela yang memuat gambarnya.
    pub fn open(path: &str, parent: Option<HWND>, link: Link, owner: &'static str, serial: u64) -> Result<Film> {
        unsafe {
            // Tidak ada di Windows N tanpa Media Feature Pack.
            LoadLibraryW(w!("mfplat.dll"))?;
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            let open = || -> Result<Film> {
                // Jendela STATIC meneruskan klik ke induknya.
                let screen = parent.map(|p| CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), PCWSTR::null(), WS_CHILD, 0, 0, 1, 1, Some(p), None, None, None)).transpose()?;
                let mut set = None;
                MFCreateAttributes(&mut set, 2)?;
                let set = set.ok_or_else(windows::core::Error::empty)?;
                let ear: IMFMediaEngineNotify = Ear(link, owner, serial).into();
                set.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &ear)?;
                if let Some(s) = screen {
                    set.SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, s.0 as u64)?;
                }
                let maker: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
                let engine = maker.CreateInstance(if screen.is_some() { 0 } else { MF_MEDIA_ENGINE_AUDIOONLY.0 as u32 }, &set)?;
                let film = Film { engine, screen };
                film.engine.SetVolume(if cfg!(test) { 0.0 } else { 0.6 })?;
                film.engine.SetSource(&BSTR::from(address(path)))?;
                film.engine.Play()?;
                Ok(film)
            };
            open().inspect_err(|_| drop(MFShutdown()))
        }
    }
    pub fn play(&self, on: bool) {
        let _ = unsafe { if on { self.engine.Play() } else { self.engine.Pause() } };
    }
    /// Detik.
    pub fn at(&self) -> f64 {
        unsafe { self.engine.GetCurrentTime() }.max(0.0)
    }
    pub fn seek(&self, to: f64) {
        let _ = unsafe { self.engine.SetCurrentTime(to) };
    }
    /// Lamanya dalam detik; None selama belum diketahui.
    pub fn length(&self) -> Option<f64> {
        Some(unsafe { self.engine.GetDuration() }).filter(|d| d.is_finite() && *d > 0.0)
    }
    pub fn video_size(&self) -> Option<(u32, u32)> {
        let (mut w, mut h) = (0, 0);
        unsafe { self.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)) }.ok().filter(|_| w > 0 && h > 0).map(|_| (w, h))
    }
    /// Letak gambarnya di dalam jendela induknya, dalam piksel.
    pub fn place(&self, (x, y, w, h): (i32, i32, i32, i32)) {
        let Some(s) = self.screen else { return };
        unsafe {
            let _ = SetWindowPos(s, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            if let Ok(e) = self.engine.cast::<IMFMediaEngineEx>() {
                let _ = e.UpdateVideoStream(None, Some(&RECT { left: 0, top: 0, right: w, bottom: h }), None);
            }
        }
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        unsafe {
            let _ = self.engine.Shutdown();
            if let Some(s) = self.screen {
                let _ = DestroyWindow(s);
            }
            let _ = MFShutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc::channel, time::Duration};

    #[test]
    fn alamat_berkas() {
        assert_eq!(address(r"C:\Lagu #1\50% é.mp3"), "file:///C:/Lagu%20%231/50%25%20é.mp3");
        assert_eq!(address(r"\\server\a.mp3"), "file://server/a.mp3");
    }

    /// Menjalankan pesan jendela selama ini, atau sampai pemutarnya siap.
    fn pump(from: &std::sync::mpsc::Receiver<News>, rounds: u32) -> bool {
        (0..rounds).any(|_| unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            matches!(from.recv_timeout(Duration::from_millis(20)), Ok(News::Part(_, t)) if t.downcast_ref::<Told>().unwrap().1 == Event::Ready)
        })
    }

    #[test]
    #[ignore = "memutar video 640x360 di HANZDECK_VIDEO tanpa bunyi, pada jendela jauh di luar layar"]
    fn video_digambar() {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn PrintWindow(hwnd: HWND, dc: windows::Win32::Graphics::Gdi::HDC, flags: u32) -> i32;
        }
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let (to, from) = channel();
        let parent = crate::win::sheet::Sheet::new("uji", true, false).unwrap();
        parent.place(-30_000, -30_000, 640, 412);
        let _ = unsafe { ShowWindow(parent.hwnd, SW_SHOWNOACTIVATE) };
        let film = Film::open(&std::env::var("HANZDECK_VIDEO").unwrap(), Some(parent.hwnd), Link::new(to, HWND::default()), "x", 1).unwrap();
        assert!(pump(&from, 500));
        assert_eq!(film.video_size(), Some((640, 360)));
        film.place((0, 0, 640, 360));
        pump(&from, 50);
        let s = crate::gfx::Surface::new(640, 412).unwrap();
        unsafe { PrintWindow(parent.hwnd, s.dc, 2) };
        let colors: std::collections::HashSet<[u8; 3]> = s.pixels().chunks(4).map(|p| [p[0], p[1], p[2]]).collect();
        assert!(film.at() > 0.3 && colors.len() > 50, "{} {}", film.at(), colors.len());
    }

    #[test]
    #[ignore = "memutar suara tanpa bunyi yang dibuat sendiri"]
    fn suara_dibuka_dan_digeser() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let file = std::env::temp_dir().join(format!("hanzdeck film #{}.wav", std::process::id()));
        let n = 8000u32 * 3;
        let mut wav = [b"RIFF".as_slice(), &(36 + n).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &[1, 0, 1, 0], &8000u32.to_le_bytes(), &8000u32.to_le_bytes(), &[1, 0, 8, 0], b"data", &n.to_le_bytes()].concat();
        wav.resize(wav.len() + n as usize, 128);
        std::fs::write(&file, wav).unwrap();
        let (to, from) = channel();
        let film = Film::open(&file.display().to_string(), None, Link::new(to, HWND::default()), "x", 9).unwrap();
        let next = || match from.recv_timeout(Duration::from_secs(10)) {
            Ok(News::Part("x", t)) => *t.downcast::<Told>().unwrap(),
            _ => panic!("tidak ada kabar"),
        };
        let ready = next();
        assert!(ready.0 == 9 && ready.1 == Event::Ready, "{:?}", ready.1);
        assert!((film.length().unwrap() - 3.0).abs() < 0.2 && film.video_size().is_none());
        film.seek(2.6);
        assert_eq!(next().1, Event::Ended);
        drop(film);
        std::fs::write(&file, "bukan suara").unwrap();
        let bad = Film::open(&file.display().to_string(), None, { let (to, _keep) = channel(); Link::new(to, HWND::default()) }, "x", 9);
        drop(bad);
        std::fs::remove_file(file).unwrap();
    }
}
