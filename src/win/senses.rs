//! Hal yang ditanyakan ke Windows sesekali: lama diam, kolom kata sandi, dan lokasi perangkat.
use windows::{
    Devices::Geolocation::{GeolocationAccessStatus, Geolocator},
    Foundation::{IReference, TimeSpan},
    Win32::{
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            Power::{CallNtPowerInformation, POWER_INFORMATION_LEVEL},
            SystemInformation::GetTickCount,
        },
        UI::{
            Accessibility::{CUIAutomation8, IUIAutomation2},
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        },
    },
    core::Result,
};

/// Lama sejak mouse atau keyboard terakhir disentuh, dalam milidetik.
pub fn idle() -> u32 {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { if GetLastInputInfo(&mut info).as_bool() { GetTickCount().wrapping_sub(info.dwTime) } else { 0 } }
}

/// Ada aplikasi yang meminta layar tetap menyala, misalnya pemutar video atau presentasi.
pub fn screen_in_use() -> bool {
    let mut state = 0u32;
    // 16: SystemExecutionState; bit kedua berarti layarnya diperlukan.
    unsafe { CallNtPowerInformation(POWER_INFORMATION_LEVEL(16), None, 0, Some((&raw mut state).cast()), 4).is_ok() && state & 2 != 0 }
}

/// Menanyakan apakah kolom yang sedang dipakai kolom kata sandi. Hanya jenis kolomnya yang ditanyakan;
/// isinya, nama kolomnya, dan aplikasinya tidak pernah dibaca.
pub struct Passwords(IUIAutomation2);
impl Passwords {
    pub fn new() -> Result<Passwords> {
        unsafe {
            let ui: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_ALL)?;
            // Aplikasi yang macet tidak boleh menahan pertanyaannya terlalu lama.
            ui.SetConnectionTimeout(1000)?;
            ui.SetTransactionTimeout(1000)?;
            Ok(Passwords(ui))
        }
    }
    pub fn typing(&self) -> bool {
        unsafe { self.0.GetFocusedElement().and_then(|e| e.CurrentIsPassword()).is_ok_and(|p| p.as_bool()) }
    }
}

/// Lokasi perangkat bila Windows mengizinkan: lintang, bujur, dan ketinggian.
pub fn location() -> Option<(f64, f64, f64)> {
    let read = || -> Result<Option<(f64, f64, f64)>> {
        if Geolocator::RequestAccessAsync()?.join()? != GeolocationAccessStatus::Allowed {
            return Ok(None);
        }
        let g = Geolocator::new()?;
        g.SetDesiredAccuracyInMeters(&IReference::from(3000u32))?;
        const SECOND: i64 = 10_000_000;
        let found = g.GetGeopositionAsyncWithAgeAndTimeout(TimeSpan { duration: 6 * 3600 * SECOND }, TimeSpan { duration: 12 * SECOND })?.join()?;
        let p = found.Coordinate()?.Point()?.Position()?;
        Ok(Some((p.Latitude, p.Longitude, p.Altitude.max(0.0))))
    };
    read().ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "menanyakan kolom yang sedang dipakai di laptop ini, hanya jenisnya"]
    fn kolom_kata_sandi() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let p = Passwords::new().unwrap();
        let start = std::time::Instant::now();
        println!("kolom kata sandi: {}, {} ms, diam {} ms", p.typing(), start.elapsed().as_millis(), idle());
    }
}
