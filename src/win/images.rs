//! Membuka, mengubah ukuran, dan memadatkan gambar.
pub use crate::shared::images::*;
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
    resize(false, size, px, to)
}
/// `alpha` berarti byte keempatnya kepekatan yang sudah dikalikan ke warnanya.
pub fn resize(alpha: bool, (w, h): (u32, u32), px: &[u8], (tw, th): (u32, u32)) -> Result<Vec<u8>> {
    let format = if alpha { &GUID_WICPixelFormat32bppPBGRA } else { &GUID_WICPixelFormat32bppBGR };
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
