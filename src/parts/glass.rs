//! Wallpaper yang diburamkan sebagai latar kaca Dock, bar, dan widget. Dihitung sekali tiap wallpaper berganti,
//! jadi tidak membebani apa pun saat jendelanya bergerak.
use super::Part;
use crate::{
    app::App,
    gfx::Picture,
    news::News,
    settings::{PartTheme, Settings},
    theme::{Color, rgb},
    win::{wallpaper, window::Monitor},
};
use std::{any::Any, sync::Arc};

/// Layar dan keburamannya, beserta gambarnya bila sudah jadi.
type Made = (String, Option<Arc<Picture>>);

#[derive(Default)]
pub struct Glass {
    made: Vec<Made>,
    /// Bertambah setiap kali ada gambar baru, supaya pemakainya tahu kapan harus menggambar ulang.
    pub version: u64,
    settle: Option<f64>,
}

fn key(m: &Monitor, blur: i32) -> String {
    format!("{}|{}x{}|{blur}", m.device, m.w, m.h)
}

impl Glass {
    fn find(&self, key: &str) -> Option<&Made> {
        self.made.iter().find(|x| x.0 == key)
    }
    #[cfg(test)]
    pub fn sample(&mut self, m: &Monitor, blur: i32, picture: Picture) {
        self.made.push((key(m, blur), Some(Arc::new(picture))));
    }
    /// Gambar karangan yang terakhir dipasang.
    #[cfg(test)]
    pub fn sampled(&self) -> Option<Arc<Picture>> {
        self.made.iter().rev().find_map(|m| m.1.clone())
    }
}

impl App {
    /// Gambar kaca untuk layar ini. Yang belum ada dihitung di latar; `Glass::version` berubah setelah jadi.
    pub fn glass(&mut self, m: &Monitor, blur: i32) -> Option<Arc<Picture>> {
        let (key, link, at, size) = (key(m, blur), self.link(), (m.left, m.top), (m.w, m.h));
        let g = self.part_mut::<Glass>()?;
        if let Some(made) = g.find(&key) {
            return made.1.clone();
        }
        if g.made.len() > 12 {
            g.made.clear();
        }
        g.made.push((key.clone(), None));
        if !cfg!(test) {
            std::thread::spawn(move || {
                let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
                let all = wallpaper::on_monitors().unwrap_or_default();
                let path = all.iter().find(|s| (s.left, s.top) == at).or(all.first()).map(|s| s.path.clone()).unwrap_or_default();
                let picture = wallpaper::blurred(&path, size, blur).unwrap_or_else(|| {
                    let c = wallpaper::background();
                    let v = |x: f32| (x * 255.0).round() as u8;
                    Picture { w: 2, h: 2, pixels: [v(c.b), v(c.g), v(c.r), 255].repeat(4), id: crate::clock::unix_ms() as u64 ^ 0x6B6B_0000_0000 }
                });
                link.send(News::Part("kaca", Box::new((key, Arc::new(picture)))));
            });
        }
        None
    }
}

impl Part for Glass {
    fn name(&self) -> &'static str {
        "kaca"
    }
    fn heard(&mut self, _a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        if let Ok(made) = news.downcast::<(String, Arc<Picture>)>()
            && let Some(m) = self.made.iter_mut().find(|m| m.0 == made.0)
        {
            m.1 = Some(made.1);
            self.version += 1;
        }
    }
    fn display(&mut self, _a: &mut App, now: f64) {
        // Windows mengabarkan pergantian wallpaper beberapa kali; cukup dihitung sekali setelah tenang.
        if !self.made.is_empty() {
            self.settle = Some(now + 1200.0);
        }
    }
    fn step(&mut self, _a: &mut App, now: f64) {
        if self.settle.is_some_and(|s| now >= s) {
            (self.settle, self.version) = (None, self.version + 1);
            self.made.clear();
        }
    }
    fn wake(&self, _a: &App, _now: f64) -> Option<f64> {
        self.settle
    }
}

/// Dock dan bar bisa memakai tema sendiri, atau mengikuti tema notch.
pub fn is_light(a: &App, theme: PartTheme) -> bool {
    match theme {
        PartTheme::Same => a.th.light,
        PartTheme::Dark => false,
        PartTheme::Light => true,
    }
}
/// Warna dasar alas menurut temanya.
pub fn base(light: bool) -> Color {
    if light { rgb(0xFAFAFC) } else { rgb(0x121215) }
}
/// Tema teks dan ikon untuk bagian yang terang atau gelapnya berbeda dari notch.
pub fn theme(s: &Settings, light: bool) -> crate::theme::Theme {
    let own = Settings { theme: if light { crate::settings::NotchTheme::Light } else { crate::settings::NotchTheme::Dark }, accent: s.accent.clone(), ..Default::default() };
    crate::theme::Theme::of(&own, light)
}
