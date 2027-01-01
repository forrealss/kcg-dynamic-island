//! Membuka, mengubah ukuran, dan memadatkan gambar.
use windows::{
    Win32::{
        Foundation::HGLOBAL,
        Graphics::Imaging::*,
        System::Com::{
            CLSCTX_INPROC_SERVER, CoCreateInstance, STREAM_SEEK_END, STREAM_SEEK_SET,
            StructuredStorage::{CreateStreamOnHGlobal, PROPBAG2, PROPVARIANT},
        },
        System::Variant::VARIANT,
        UI::Shell::SHCreateMemStream,
    },
    core::{GUID, PWSTR, Result, w},
};

/// Pembaca dan penulis gambar bawaan Windows.
pub fn wic() -> Result<IWICImagingFactory> {
    super::keep_com();
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Foto yang sudah ditegakkan menurut arah kameranya dan dikecilkan seperlunya.
pub struct Photo {
    /// Ukuran aslinya setelah ditegakkan.
    pub size: (u32, u32),
    pub shown: (u32, u32),
    pub pixels: Vec<u8>,
}

/// Galat bila datanya bukan gambar yang dikenali. Hasilnya muat dalam `room` piksel tanpa diperbesar.
pub fn photo(bytes: &[u8], room: (f64, f64)) -> Result<Photo> {
    unsafe {
        let wic = wic()?;
        let stream = SHCreateMemStream(Some(bytes)).ok_or_else(windows::core::Error::empty)?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 {
            return Err(windows::core::Error::empty());
        }
        let turn = match direction(&frame) {
            3 | 4 => WICBitmapTransformRotate180,
            5 | 6 => WICBitmapTransformRotate90,
            7 | 8 => WICBitmapTransformRotate270,
            _ => WICBitmapTransformRotate0,
        };
        let sideways = turn == WICBitmapTransformRotate90 || turn == WICBitmapTransformRotate270;
        let size = if sideways { (h, w) } else { (w, h) };
        let k = (room.0 / size.0 as f64).min(room.1 / size.1 as f64).min(1.0);
        let small = ((w as f64 * k).round().max(1.0) as u32, (h as f64 * k).round().max(1.0) as u32);
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, small.0, small.1, WICBitmapInterpolationModeFant)?;
        let plain = wic.CreateFormatConverter()?;
        plain.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let kept = wic.CreateBitmapFromSource(&plain, WICBitmapCacheOnLoad)?;
        let upright = wic.CreateBitmapFlipRotator()?;
        upright.Initialize(&kept, turn)?;
        let shown = if sideways { (small.1, small.0) } else { small };
        let mut pixels = vec![0u8; shown.0 as usize * shown.1 as usize * 4];
        upright.CopyPixels(std::ptr::null(), shown.0 * 4, &mut pixels)?;
        Ok(Photo { size, shown, pixels })
    }
}

/// Arah kamera menurut EXIF; 1 berarti tegak. JPEG dan HEIC menyimpannya di tempat yang berbeda.
fn direction(frame: &IWICBitmapFrameDecode) -> u32 {
    let Ok(data) = (unsafe { frame.GetMetadataQueryReader() }) else { return 1 };
    [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")]
        .into_iter()
        .find_map(|q| {
            let mut v = PROPVARIANT::default();
            unsafe { data.GetMetadataByName(q, &mut v) }.ok()?;
            u32::try_from(&v).ok()
        })
        .unwrap_or(1)
}

/// Mengubah ukuran gambar 32 bit dengan halus, juga untuk memperbesar.
pub fn scale(size: (u32, u32), px: &[u8], to: (u32, u32)) -> Result<Vec<u8>> {
    resize(&GUID_WICPixelFormat32bppBGR, size, px, to)
}
fn resize(format: &GUID, (w, h): (u32, u32), px: &[u8], (tw, th): (u32, u32)) -> Result<Vec<u8>> {
    unsafe {
        let wic = wic()?;
        let from = wic.CreateBitmapFromMemory(w, h, format, w * 4, px)?;
        let to = wic.CreateBitmapScaler()?;
        to.Initialize(&from, tw, th, if tw < w { WICBitmapInterpolationModeFant } else { WICBitmapInterpolationModeCubic })?;
        let mut out = vec![0u8; tw as usize * th as usize * 4];
        to.CopyPixels(std::ptr::null(), tw * 4, &mut out)?;
        Ok(out)
    }
}

/// Bagian tengah gambarnya, memenuhi ukuran ini.
pub fn cover(p: &Photo, (w, h): (u32, u32)) -> Result<Vec<u8>> {
    let (iw, ih) = p.shown;
    let k = (w as f64 / iw as f64).max(h as f64 / ih as f64);
    let (cw, ch) = (((w as f64 / k).round() as u32).clamp(1, iw), ((h as f64 / k).round() as u32).clamp(1, ih));
    let (x, y) = ((iw - cw) as usize / 2, (ih - ch) as usize / 2);
    let part: Vec<u8> = p.pixels.chunks_exact(iw as usize * 4).skip(y).take(ch as usize).flat_map(|row| &row[x * 4..(x + cw as usize) * 4]).copied().collect();
    let mut out = resize(&GUID_WICPixelFormat32bppPBGRA, (cw, ch), &part, (w, h))?;
    // Bagian tembus pandang menjadi hitam, karena wallpaper tidak bisa tembus pandang.
    out.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    Ok(out)
}
/// Gambar utuh di tengah; sisa tempatnya diisi salinan buramnya sendiri yang digelapkan.
pub fn whole(p: &Photo, (w, h): (u32, u32)) -> Result<Vec<u8>> {
    // Dibuat kecil lalu diperbesar: lebih cepat, dan hasil akhirnya sama halusnya.
    let small = (320, (320 * h / w).max(1));
    let mut soft = cover(p, small)?;
    super::wallpaper::soft(&mut soft, small.0 as usize, small.1 as usize, 14);
    let mut out = scale(small, &soft, (w, h))?;
    out.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[dark(p[0]), dark(p[1]), dark(p[2]), 255]));
    let (iw, ih) = p.shown;
    let k = (w as f64 / iw as f64).min(h as f64 / ih as f64);
    let (tw, th) = (((iw as f64 * k).round() as u32).clamp(1, w), ((ih as f64 * k).round() as u32).clamp(1, h));
    let front = resize(&GUID_WICPixelFormat32bppPBGRA, p.shown, &p.pixels, (tw, th))?;
    let (x, y) = ((w - tw) as usize / 2, (h - th) as usize / 2);
    for (row, from) in out.chunks_exact_mut(w as usize * 4).skip(y).zip(front.chunks_exact(tw as usize * 4)) {
        for (to, from) in row[x * 4..].chunks_exact_mut(4).zip(from.chunks_exact(4)) {
            let keep = 255 - from[3] as u32;
            (0..3).for_each(|c| to[c] = (from[c] as u32 + to[c] as u32 * keep / 255).min(255) as u8);
        }
    }
    Ok(out)
}
fn dark(v: u8) -> u8 {
    (v as u32 * (255 - 0x48) / 255) as u8
}

/// `px` berurutan biru, hijau, merah, lalu satu byte yang diabaikan. Dipanggil dari thread yang COM-nya sudah disiapkan.
pub fn png(size: (u32, u32), px: &[u8]) -> Result<Vec<u8>> {
    pack(&GUID_ContainerFormatPng, size, px, None)
}
/// `quality` 0 sampai 1.
pub fn jpeg(size: (u32, u32), px: &[u8], quality: f32) -> Result<Vec<u8>> {
    pack(&GUID_ContainerFormatJpeg, size, px, Some(quality))
}
fn pack(kind: &GUID, (w, h): (u32, u32), px: &[u8], quality: Option<f32>) -> Result<Vec<u8>> {
    unsafe {
        let wic = wic()?;
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let encoder = wic.CreateEncoder(kind, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        if let (Some(quality), Some(o)) = (quality, &options) {
            let option = PROPBAG2 { pstrName: PWSTR(w!("ImageQuality").as_ptr().cast_mut()), ..Default::default() };
            o.Write(1, &option, &VARIANT::from(quality))?;
        }
        frame.Initialize(options.as_ref())?;
        frame.SetSize(w, h)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        let from = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, px)?;
        frame.WriteSource(&from, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut size = 0u64;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let (mut out, mut read) = (vec![0u8; size as usize], 0u32);
        stream.Read(out.as_mut_ptr().cast(), out.len() as u32, Some(&mut read)).ok()?;
        out.truncate(read as usize);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::media::decode;

    #[test]
    fn png_bolak_balik() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let px: Vec<u8> = (0..30 * 20u32).flat_map(|i| [i as u8, (i * 3) as u8, (i / 30 * 9) as u8, 0]).collect();
        let (w, h, back) = decode(&png((30, 20), &px).unwrap(), 30_000).unwrap();
        assert_eq!((w, h), (30, 20));
        assert!(back.chunks(4).zip(px.chunks(4)).all(|(a, b)| a[..3] == b[..3] && a[3] == 255), "saluran transparannya diabaikan");
        let p = photo(&png((30, 20), &px).unwrap(), (15.0, 100.0)).unwrap();
        assert_eq!((p.size, p.shown, p.pixels.len()), ((30, 20), (15, 10), 600));
        assert!(photo(b"bukan gambar", (9.0, 9.0)).is_err());
    }

    /// Dulu pustaka gambarnya dilepas di tengah pemakaian begitu thread lain yang menyiapkan COM selesai.
    #[test]
    fn gambar_diolah_selagi_thread_lain_datang_dan_pergi() {
        use std::time::{Duration, Instant};
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
        let (px, end) = (vec![90u8; 90 * 30 * 4], Instant::now() + Duration::from_millis(400));
        std::thread::scope(|s| {
            s.spawn(|| {
                while Instant::now() < end {
                    let guest = std::thread::spawn(|| unsafe {
                        if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                            CoUninitialize();
                        }
                    });
                    guest.join().unwrap();
                }
            });
            for _ in 0..3 {
                s.spawn(|| {
                    while Instant::now() < end {
                        jpeg((90, 30), &px, 0.5).unwrap();
                    }
                });
            }
        });
    }

    #[test]
    fn jpeg_penuh_dan_utuh() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        // Gambar lebar: kiri biru, tengah hijau, kanan merah.
        let px: Vec<u8> = (0..90 * 30u32).flat_map(|i| match i % 90 / 30 { 0 => [200, 0, 0, 255], 1 => [0, 200, 0, 255], _ => [0, 0, 200, 255] }).collect();
        let p = Photo { size: (90, 30), shown: (90, 30), pixels: px.clone() };
        let c = cover(&p, (60, 60)).unwrap();
        assert!(c.len() == 60 * 60 * 4 && c.chunks_exact(4).skip(60 * 30 + 10).take(40).all(|p| p[1] > 190 && p[3] == 255), "hanya bagian tengahnya");
        let all = whole(&p, (60, 60)).unwrap();
        let at = |x: usize, y: usize| &all[(y * 60 + x) * 4..][..4];
        assert!(at(5, 30)[0] > 190 && at(30, 30)[1] > 190 && at(55, 30)[2] > 190, "gambarnya utuh di tengah");
        assert!(at(30, 2)[1] > 20 && at(30, 2)[1] < 190, "sisanya buram dan gelap");
        let (small, large) = (jpeg((90, 30), &px, 0.2).unwrap(), jpeg((90, 30), &px, 0.97).unwrap());
        assert!(small[..2] == [0xFF, 0xD8] && small.len() < large.len());
        assert_eq!(photo(&large, (900.0, 900.0)).unwrap().shown, (90, 30));
    }
}
