//! Kabar dari thread latar ke lingkaran utama.
use crate::{core::{lyrics::Found, media::Track, weather::Report}, gfx::Picture, settings::Place, theme::Color, win::window::WM_NEWS};
use std::sync::mpsc::Sender;
use windows::Win32::{Foundation::{HWND, LPARAM, WPARAM}, UI::WindowsAndMessaging::PostMessageW};

pub enum News {
    Media(Option<Track>),
    /// Sampul lagu beserta warna yang paling terasa darinya.
    Cover(Option<(Picture, Color)>),
    Volume { level: Option<f32>, muted: bool, by_user: bool },
    Brightness(Option<u8>),
    Radios { wifi: Option<bool>, bluetooth: Option<bool>, network: String },
    Lyrics(String, Found),
    Weather(Place, Option<Report>),
    Places(String, Option<Vec<Place>>),
}

#[derive(Clone)]
pub struct Link {
    to: Sender<News>,
    hwnd: isize,
}

impl Link {
    pub fn new(to: Sender<News>, hwnd: HWND) -> Link {
        Link { to, hwnd: hwnd.0 as isize }
    }
    pub fn send(&self, news: News) {
        if self.to.send(news).is_ok() {
            let _ = unsafe { PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_NEWS, WPARAM(0), LPARAM(0)) };
        }
    }
}
