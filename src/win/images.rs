//! Memadatkan gambar ke PNG.
use windows::{
    Win32::{
        Foundation::HGLOBAL,
        Graphics::Imaging::*,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, STREAM_SEEK_END, STREAM_SEEK_SET, StructuredStorage::CreateStreamOnHGlobal},
    },
    core::Result,
};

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
    }
}
