//! Panel ikon tersembunyi milik Windows, dibuka di dekat ikon yang diklik; juga saat taskbar disembunyikan.
use super::taskbar;
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance},
            Variant::VARIANT,
        },
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::{BSTR, PCWSTR, Result, w},
};

/// Letak dalam piksel layar: kiri, atas, lebar, tinggi.
type Place = (i32, i32, i32, i32);

fn panel() -> Option<HWND> {
    [w!("TopLevelWindowForOverflowXamlIsland"), w!("NotifyIconOverflowWindow")].into_iter().find_map(|class| unsafe { FindWindowW(class, PCWSTR::null()).ok().filter(|h| IsWindowVisible(*h).as_bool()) })
}
/// Panelnya sedang terlihat.
pub fn open_now() -> bool {
    panel().is_some()
}

/// Membuka panelnya, atau menutupnya bila sudah terbuka. Menunggu Explorer, jadi dipanggil dari thread latar.
/// Salah bila Windows tidak mau menampilkannya.
pub fn open(icon: Place, above: bool, animate: bool) -> bool {
    taskbar::reach(|| {
        let (was, start) = (open_now(), Instant::now());
        // Taskbar yang baru dimunculkan perlu waktu untuk mengisi dirinya.
        while start.elapsed() < Duration::from_millis(1800) {
            if press().unwrap_or(false) {
                // Klik kedua menutupnya.
                if was {
                    return true;
                }
                let start = Instant::now();
                while !open_now() && start.elapsed() < Duration::from_millis(900) {
                    sleep(Duration::from_millis(10));
                }
                let shown = open_now();
                if shown {
                    move_beside(icon, above, animate);
                }
                return shown;
            }
            sleep(Duration::from_millis(30));
        }
        false
    })
}

/// Tombolnya tidak punya nama tetap antar bahasa, tetapi nomornya sama.
fn press() -> Result<bool> {
    unsafe {
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_ALL)?;
        let named = ui.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(BSTR::from("SystemTrayIcon")))?;
        for bar in taskbar::windows() {
            let Ok(all) = ui.ElementFromHandle(bar).and_then(|e| e.FindAll(TreeScope_Descendants, &named)) else { continue };
            for i in 0..all.Length()? {
                let Ok(button) = all.GetElement(i) else { continue };
                if button.CurrentClassName().map_or(String::new(), |n| String::from_utf16_lossy(&n)) != "SystemTray.NormalButton" {
                    continue;
                }
                if let Ok(p) = button.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                    return p.Invoke().map(|_| true);
                }
                if let Ok(p) = button.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
                    return p.Toggle().map(|_| true);
                }
                break;
            }
        }
    }
    Ok(false)
}

/// Memindahkannya ke dekat ikon yang diklik; bawaannya selalu di pojok kanan bawah.
fn move_beside(icon: Place, above: bool, animate: bool) {
    const GAP: i32 = 8;
    let Some(hwnd) = panel() else { return };
    unsafe {
        let (mut r, mut info) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        let middle = POINT { x: icon.0 + icon.2 / 2, y: icon.1 + icon.3 / 2 };
        if GetWindowRect(hwnd, &mut r).is_err() || !GetMonitorInfoW(MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            return;
        }
        let (w, h, m) = (r.right - r.left, r.bottom - r.top, info.rcMonitor);
        let x = (middle.x - w / 2).min(m.right - w - GAP).max(m.left + GAP);
        let y = if above { icon.1 - h - GAP } else { icon.1 + icon.3 + GAP }.min(m.bottom - h).max(m.top);
        // Ukuran, urutan, dan fokusnya tetap.
        let place = |y: i32| SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        // Explorer mengatur posisi awalnya sendiri. Panelnya diturunkan dari tepi atas tanpa mengubah preferensi animasi Windows.
        let start = Instant::now();
        while animate && !above && IsWindowVisible(hwnd).as_bool() {
            let t = start.elapsed().as_secs_f64() / 0.155;
            if t >= 1.0 {
                break;
            }
            let offset = (h.min(icon.3 + GAP) as f64 * (1.0 - t).powi(3)).round() as i32;
            let _ = place((y - offset).max(m.top));
            sleep(Duration::from_millis(12));
        }
        if IsWindowVisible(hwnd).as_bool() {
            let _ = place(y);
        }
    }
}
