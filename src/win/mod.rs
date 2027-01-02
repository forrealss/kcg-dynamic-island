//! Hubungan ke Windows. Kembarannya untuk Linux dan macOS ada di `src/unix`, dengan nama dan tanda tangan yang sama.
use windows::Win32::{
    System::Com::{COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
};

pub mod appbar;
pub mod appmenus;
pub mod apps;
pub mod ask;
pub mod appwindows;
pub mod audio;
pub mod bluetooth;
pub mod brightness;
pub mod camera;
pub mod capture;
pub mod clip;
pub mod drop;
pub mod explorer;
pub mod files;
pub mod film;
pub mod fans;
pub mod firmware;
pub mod home;
pub mod http;
pub mod icons;
pub mod keyboards;
pub mod keyhook;
pub mod keys;
pub mod layer;
pub mod live;
pub mod media;
pub mod net;
pub mod night;
pub mod outputs;
pub mod places;
pub mod program;
pub mod project;
pub mod notices;
pub mod pane;
pub mod pdf;
pub mod plain;
pub mod radio;
pub mod senses;
pub mod images;
pub mod region;
pub mod sheet;
pub mod sensors;
pub mod secrets;
pub mod shell;
pub mod shortcuts;
pub mod snapshot;
pub mod sound;
pub mod speech;
pub mod svg;
pub mod system;
pub mod taskbar;
pub mod time;
pub mod tone;
pub mod tray;
pub mod user;
pub mod vault;
pub mod wallpaper;
pub mod wifi;
pub mod window;
pub mod wording;
pub mod words;

/// Mengubah volume dan kecerahan laptop ini sekejap, lalu mengembalikannya: `cargo test laptop -- --ignored`.
#[cfg(test)]
mod laptop {
    use super::*;
    use crate::news::{Link, News};
    use std::{sync::mpsc::channel, thread::sleep, time::Duration};
    use windows::Win32::Foundation::HWND;

    const WAIT: Duration = Duration::from_secs(4);

    #[test]
    #[ignore = "mengubah volume sebentar"]
    fn volume() {
        let (to, from) = channel();
        let ask = audio::start(Link::new(to, HWND::default()));
        let next = || match from.recv_timeout(WAIT) {
            Ok(News::Volume { level: Some(v), muted, by_user }) => (v, muted, by_user),
            _ => panic!("tidak ada kabar volume"),
        };
        let (before, muted, _) = next();
        let wanted = if before > 0.5 { before - 0.02 } else { before + 0.02 };
        ask.send(audio::Ask::Level(wanted)).unwrap();
        let (now, _, by_user) = next();
        ask.send(audio::Ask::Level(before)).unwrap();
        let (after, ..) = next();
        ask.send(audio::Ask::Mute(!muted)).unwrap();
        let toggled = next().1;
        ask.send(audio::Ask::Mute(muted)).unwrap();
        let back = next().1;
        assert!((now - wanted).abs() < 0.006 && by_user, "{before} -> {now}");
        assert!((after - before).abs() < 0.006, "{before} -> {after}");
        assert_eq!((toggled, back), (!muted, muted));
    }

    #[test]
    #[ignore = "mengubah kecerahan sebentar"]
    fn kecerahan() {
        let (to, from) = channel();
        let ask = brightness::start(Link::new(to, HWND::default()));
        // Peristiwa perubahannya juga ikut datang; yang dicari jawaban atas permintaan membaca.
        let next = || loop {
            match from.recv_timeout(WAIT) {
                Ok(News::Brightness(Some(b), false)) => break b,
                Ok(News::Brightness(Some(_), true)) => {}
                _ => panic!("kecerahan tidak terbaca"),
            }
        };
        let before = next();
        let wanted = if before > 50 { before - 4 } else { before + 4 };
        ask.send(Some(wanted)).unwrap();
        sleep(Duration::from_millis(700));
        ask.send(None).unwrap();
        let now = next();
        ask.send(Some(before)).unwrap();
        sleep(Duration::from_millis(700));
        ask.send(None).unwrap();
        let after = next();
        assert!(now.abs_diff(wanted) <= 2 && after.abs_diff(before) <= 2, "{before} -> {now} -> {after}");
    }
}

/// Menyiapkan thread ini untuk layanan Windows yang dipakai bersama thread lain; salah bila sudah disiapkan dengan cara lain.
pub fn com_shared() -> bool {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok()
}
/// Menyiapkan thread ini untuk pekerjaan shell dan jendela, yang harus selalu dari thread yang sama.
pub fn com_alone() -> bool {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok()
}
/// Menutup yang disiapkan `com_shared` atau `com_alone`.
pub fn com_end() {
    unsafe { CoUninitialize() };
}
/// Ukuran jendela dihitung dengan piksel layar yang sebenarnya.
pub fn sharp() {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Menjaga COM tetap hidup sampai programnya selesai.
///
/// Thread yang tidak menyiapkan COM sendiri menumpang milik thread lain. Tanpa penjaga ini, begitu thread terakhir yang
/// menyiapkannya pergi, Windows melepas pustaka yang sedang dipakai penumpangnya, dan programnya mati.
pub fn keep_com() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() };
    });
}
