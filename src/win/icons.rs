//! Ikon aplikasi dan berkas seperti di Explorer.
pub use crate::shared::icons::*;
use crate::{core::pixels, gfx::Picture};
use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::*,
        Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES,
        UI::Shell::*,
    },
    core::{HSTRING, Result},
};

/// E_PENDING: datanya belum siap.
const PENDING: u32 = 0x8000_000A;
/// Membaca langsung; dipanggil dari thread yang COM-nya sudah disiapkan sebagai STA.
pub fn read(path: &str, size: u32, icon_only: bool) -> Option<Picture> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let side = size as i32;
        let flags = if icon_only { SIIGBF_BIGGERSIZEOK | SIIGBF_ICONONLY } else { SIIGBF_BIGGERSIZEOK };
        let mut wait = 20;
        let bitmap = loop {
            match item.GetImage(SIZE { cx: side, cy: side }, flags) {
                Ok(b) => break b,
                // Saat diminta beberapa thread sekaligus untuk pertama kali, Windows menjawab "belum siap".
                Err(e) if e.code().0 as u32 == PENDING && wait < 1000 => {
                    std::thread::sleep(std::time::Duration::from_millis(wait));
                    wait *= 2;
                }
                Err(_) => return None,
            }
        };
        let found = pixels_of(bitmap);
        let _ = DeleteObject(bitmap.into());
        let (w, h, mut px) = found.ok()?;
        pixels::settle_alpha(&mut px);
        let small = pixels::fit((w, h), size);
        Some(picture(small.0, small.1, pixels::shrink(&px, (w, h), small)))
    }
}

pub fn size_of_bitmap(bitmap: HBITMAP) -> Option<(u32, u32)> {
    let mut info = BITMAP::default();
    let ok = unsafe { GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut info).cast())) } != 0;
    (ok && info.bmWidth > 0 && info.bmHeight > 0).then_some((info.bmWidth as u32, info.bmHeight as u32))
}
/// Lebar, tinggi, dan piksel BGRA sebuah bitmap Windows.
pub fn pixels_of(bitmap: HBITMAP) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h) = size_of_bitmap(bitmap).ok_or_else(windows::core::Error::empty)?;
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
        ..Default::default()
    };
    let mut px = vec![0u8; w as usize * h as usize * 4];
    let lines = unsafe {
        let dc = GetDC(None);
        let n = GetDIBits(dc, bitmap, 0, h, Some(px.as_mut_ptr().cast()), &mut header, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        n
    };
    if lines == 0 { Err(windows::core::Error::empty()) } else { Ok((w, h, px)) }
}

/// Nama jenis berkas seperti di Explorer, dalam bahasa Windows.
pub fn type_name(path: &str) -> String {
    let mut info = SHFILEINFOW::default();
    let ok = unsafe { SHGetFileInfoW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME) };
    if ok == 0 { String::new() } else { String::from_utf16_lossy(info.szTypeName.split(|c| *c == 0).next().unwrap_or_default()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "membaca ikon program bawaan Windows"]
    fn ikon_program_bawaan() {
        crate::win::com_alone();
        let p = read(r"C:\Windows\System32\notepad.exe", 48, true).unwrap();
        assert!(p.w == 48 && p.h == 48 && p.pixels.chunks(4).any(|p| p[3] == 255) && p.pixels.chunks(4).any(|p| p[3] == 0));
        assert!(!type_name(r"C:\Windows\System32\notepad.exe").is_empty());
        assert!(read(r"C:\tidak ada.exe", 48, false).is_none());
    }
}
