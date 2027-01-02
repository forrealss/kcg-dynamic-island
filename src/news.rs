//! Kabar dari thread latar ke lingkaran utama.
use crate::{app::App, core::{lyrics::Found, media::Track, weather::Report}, gfx::Picture, settings::Place, theme::Color, win::window::{self, Handle}};
use std::sync::mpsc::Sender;

pub enum News {
    Media(Option<Track>),
    /// Sampul lagu beserta warna yang paling terasa darinya.
    Cover(Option<(Picture, Color)>),
    Volume { level: Option<f32>, muted: bool, by_user: bool },
    /// Persen, dan apakah diubah dari luar KCG Notch.
    Brightness(Option<u8>, bool),
    /// Keadaan radio; `turned` perubahan yang baru saja diminta, dan apakah Windows menurutinya.
    /// Cahaya malam sistemnya, dan berhasil atau tidaknya bila baru saja diminta berganti.
    Night(Option<bool>, Option<bool>),
    Radios { wifi: Option<bool>, bluetooth: Option<bool>, network: String, hotspot: Option<bool>, turned: Option<(crate::win::radio::Change, bool)> },
    /// None berarti internetnya terputus.
    Network(Option<crate::win::radio::Network>),
    /// Headset baru dipasang atau dilepas.
    Headset(bool),
    /// Hasil kerja latar untuk sebuah fitur.
    Part(&'static str, Box<dyn std::any::Any + Send>),
    /// Wallpaper yang sudah diburamkan, beserta kunci setelannya.
    Glass(String, Option<Picture>),
    Lyrics(String, Found),
    Weather(Place, Option<Report>),
    /// Pekerjaan untuk lingkaran utama, misalnya lanjutan dari yang dikerjakan di latar.
    Do(Box<dyn FnOnce(&mut App) + Send>),
    /// Pengingat ibadah selesai diucapkan, jadi azannya boleh mulai. Isinya nomor pengingatnya.
    Spoken(u32),
}

#[derive(Clone)]
pub struct Link {
    to: Sender<News>,
    hwnd: isize,
}

impl Link {
    pub fn new(to: Sender<News>, hwnd: Handle) -> Link {
        Link { to, hwnd: hwnd.0 as isize }
    }
    /// Menjalankan `f` di lingkaran utama.
    pub fn run(&self, f: impl FnOnce(&mut App) + Send + 'static) {
        self.send(News::Do(Box::new(f)));
    }
    pub fn send(&self, news: News) {
        if self.to.send(news).is_ok() {
            window::wake(self.hwnd);
        }
    }
}
