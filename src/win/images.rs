//! Memadatkan gambar ke PNG.
use windows::{
    Win32::{
        Foundation::HGLOBAL,
        Graphics::Imaging::*,
        System::Com::{
            CLSCTX_INPROC_SERVER, CoCreateInstance, STREAM_SEEK_END, STREAM_SEEK_SET,
            StructuredStorage::{CreateStreamOnHGlobal, PROPVARIANT},
        },
        UI::Shell::SHCreateMemStream,
    },
    core::{Result, w},
};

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
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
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
pub fn scale((w, h): (u32, u32), px: &[u8], (tw, th): (u32, u32)) -> Result<Vec<u8>> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let from = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, px)?;
        let to = wic.CreateBitmapScaler()?;
        to.Initialize(&from, tw, th, if tw < w { WICBitmapInterpolationModeFant } else { WICBitmapInterpolationModeCubic })?;
        let mut out = vec![0u8; tw as usize * th as usize * 4];
        to.CopyPixels(std::ptr::null(), tw * 4, &mut out)?;
        Ok(out)
    }
}

/// `px` berurutan biru, hijau, merah, lalu satu byte yang diabaikan. Dipanggil dari thread yang COM-nya sudah disiapkan.
pub fn png((w, h): (u32, u32), px: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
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
}
