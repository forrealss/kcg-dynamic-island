//! Pengawas kecil: tombol volume, kolom kata sandi untuk mata notch, dan lokasi perangkat.
use super::Part;
use crate::{
    app::App,
    lang::t,
    news::News,
    settings::{Place, Settings},
    win::{keyhook::VolumeKeys, senses},
};
use std::{
    any::Any,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const HOUR: f64 = 3_600_000.0;
/// Pindah kurang dari ini, dalam kilometer, tidak mengubah jadwal salat maupun cuaca secara berarti.
const NEAR: f64 = 8.0;

#[derive(Default)]
pub struct Watch {
    keys: Option<VolumeKeys>,
    /// Menyala selama kolom kata sandi dipantau; mematikannya menghentikan threadnya.
    eyes: Option<Arc<AtomicBool>>,
    next_place: f64,
    /// Lokasinya dibaca karena pengguna baru menyalakannya, jadi hasilnya dikabarkan.
    asked: bool,
}

enum Seen {
    Password(bool),
    Here(Option<(f64, f64, f64)>),
}

pub fn kilometers(a: (f64, f64), b: (f64, f64)) -> f64 {
    let half = |x: f64, y: f64| ((x - y).to_radians() / 2.0).sin().powi(2);
    let h = half(b.0, a.0) + a.0.to_radians().cos() * b.0.to_radians().cos() * half(b.1, a.1);
    2.0 * 6371.0 * h.sqrt().min(1.0).asin()
}

impl Watch {
    fn follow(&mut self, a: &mut App) {
        let s = &a.set;
        let keys = s.hud_volume && s.hud_replace_windows && !a.hidden() && !cfg!(test);
        if keys != self.keys.is_some() {
            self.keys = a.audio_to().filter(|_| keys).map(VolumeKeys::take);
        }
        let eyes = s.idle_eyes && s.eyes_shy && !s.notch_minimal && !a.hidden() && !cfg!(test);
        if eyes != self.eyes.is_some() {
            if let Some(on) = self.eyes.take() {
                on.store(false, Ordering::Relaxed);
                a.shut_eyes(false);
            }
            if eyes {
                self.eyes = Some(peek(a));
            }
        }
    }
    fn locate(&mut self, a: &App, now: f64) {
        self.next_place = now + HOUR;
        if cfg!(test) {
            return;
        }
        let link = a.link();
        std::thread::spawn(move || {
            let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
            link.send(News::Part("pengawas", Box::new(Seen::Here(senses::location()))));
        });
    }
}

/// Memeriksa kolom yang dipakai tiap 350 milidetik, hanya setelah ada ketikan atau klik baru.
/// Tempat di koordinat ini; dibulatkan, karena jadwal salat dan cuaca tidak perlu lebih tepat.
pub fn place_at((lat, lon, high): (f64, f64, f64)) -> Place {
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    Place { name: t("Lokasi saya"), lat: round(lat), lon: round(lon), zone: String::new(), elevation: high.round(), region: String::new() }
}
fn peek(a: &App) -> Arc<AtomicBool> {
    let (on, link) = (Arc::new(AtomicBool::new(true)), a.link());
    let keep = on.clone();
    std::thread::spawn(move || {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let Ok(passwords) = senses::Passwords::new() else { return };
        let mut last = false;
        while keep.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(350));
            if senses::idle() > 900 {
                continue;
            }
            let typing = passwords.typing();
            if typing != last {
                last = typing;
                link.send(News::Part("pengawas", Box::new(Seen::Password(typing))));
            }
        }
    });
    on
}

impl Part for Watch {
    fn name(&self) -> &'static str {
        "pengawas"
    }
    fn second(&mut self, a: &mut App, now: f64) {
        self.follow(a);
        if a.set.place_auto && now >= self.next_place {
            self.locate(a, now);
        }
    }
    fn settings_changed(&mut self, a: &mut App, before: &Settings, now: f64) {
        self.follow(a);
        if a.set.place_auto && !before.place_auto {
            self.asked = true;
            self.locate(a, now);
        }
    }
    fn heard(&mut self, a: &mut App, news: Box<dyn Any + Send>, _now: f64) {
        let Ok(seen) = news.downcast::<Seen>() else { return };
        match *seen {
            Seen::Password(typing) => a.shut_eyes(typing && self.eyes.is_some()),
            Seen::Here(here) => {
                let asked = std::mem::take(&mut self.asked);
                if !a.set.place_auto {
                    return;
                }
                if let Some((lat, lon, high)) = here {
                    if a.set.place.as_ref().is_none_or(|p| kilometers((p.lat, p.lon), (lat, lon)) >= NEAR) {
                        a.change(|s| s.place = Some(place_at((lat, lon, high))));
                    }
                } else if asked {
                    a.change(|s| s.place_auto = false);
                }
                if asked {
                    a.say(
                        t(if here.is_some() { "Lokasi perangkat dipakai dan diperiksa lagi tiap jam." } else { "Lokasi perangkat tidak bisa dibaca. Izinkan aplikasi desktop memakai lokasi di Pengaturan Windows, bagian Privasi." }),
                        None,
                    );
                }
            }
        }
    }
    fn quit(&mut self, _a: &mut App) {
        self.keys = None;
        if let Some(on) = self.eyes.take() {
            on.store(false, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jarak_dua_kota() {
        // Jakarta ke Bandung sekitar 118 km garis lurus.
        let d = kilometers((-6.2, 106.8), (-6.9, 107.6));
        assert!((115.0..121.0).contains(&d), "{d}");
        assert!(kilometers((-6.2, 106.8), (-6.2, 106.8)) < 1e-9);
    }
}
