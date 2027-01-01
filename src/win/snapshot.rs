//! Gambar kecil sebuah jendela, diambil dari salinan yang sudah dimiliki Windows sehingga aplikasinya tidak terganggu.
use super::appwindows;
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
    UI::WindowsAndMessaging::{GetWindowRect, IsHungAppWindow, IsWindowVisible},
};

/// Lebar, tinggi, dan piksel BGRA; lebarnya paling banyak `most`. None bila jendelanya diperkecil atau tidak mengizinkan.
pub fn read(hwnd: isize, most: i32) -> Option<(u32, u32, Vec<u8>)> {
    let window = HWND(hwnd as *mut _);
    unsafe {
        let mut outer = RECT::default();
        if appwindows::minimized(hwnd) || !IsWindowVisible(window).as_bool() || IsHungAppWindow(window).as_bool() || GetWindowRect(window, &mut outer).is_err() {
            return None;
        }
        let (width, height) = (outer.right - outer.left, outer.bottom - outer.top);
        let seen = appwindows::bounds(hwnd);
        if most < 1 || width <= 0 || height <= 0 || seen.2 < 40 || seen.3 < 40 || width as i64 * height as i64 > 60_000_000 {
            return None;
        }
        let scale = (most as f64 / seen.2 as f64).min(1.5 * most as f64 / seen.3 as f64).min(1.0);
        let (w, h) = (((seen.2 as f64 * scale).round() as i32).max(1), ((seen.3 as f64 * scale).round() as i32).max(1));
        let screen = GetDC(None);
        let (full, half) = (CreateCompatibleDC(Some(screen)), CreateCompatibleDC(Some(screen)));
        let large = CreateCompatibleBitmap(screen, width, height);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let little = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let mut out = None;
        if let (false, Ok(small)) = (large.is_invalid(), &little) {
            let before = (SelectObject(full, large.into()), SelectObject(half, (*small).into()));
            // 2: juga isi yang digambar kartu grafis.
            if PrintWindow(window, full, PRINT_WINDOW_FLAGS(2)).as_bool() {
                SetStretchBltMode(half, HALFTONE);
                let _ = StretchBlt(half, 0, 0, w, h, Some(full), seen.0 - outer.left, seen.1 - outer.top, seen.2, seen.3, SRCCOPY);
                let _ = GdiFlush();
                let mut px = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec();
                // Isi yang dilindungi datang hitam seluruhnya.
                let black = px.chunks_exact(4).all(|p| p[0] | p[1] | p[2] == 0);
                px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
                out = (!black).then_some((w as u32, h as u32, px));
            }
            SelectObject(full, before.0);
            SelectObject(half, before.1);
        }
        if let Ok(b) = little {
            let _ = DeleteObject(b.into());
        }
        let _ = (DeleteObject(large.into()), DeleteDC(full), DeleteDC(half));
        ReleaseDC(None, screen);
        out
    }
}
