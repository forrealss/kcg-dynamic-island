//! Menggambar SVG menjadi piksel dengan Direct2D perangkat lunak.
use super::icons;
use crate::{core::svg::Svg, gfx::Picture};
use windows::{
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Shell::SHCreateMemStream,
    },
    core::{Error, Interface, Result},
};

/// Sisi gambar kecil untuk mencari batas isinya.
const PROBE: u32 = 160;

/// Isi SVG ini memenuhi kotak bersisi `px`, tanpa pinggiran kosongnya. Dipanggil dari thread yang COM-nya sudah disiapkan.
pub fn read(text: &str, px: u32) -> Option<Picture> {
    let svg = Svg::read(text)?;
    let [x, y, w, h] = svg.view();
    let small = draw(&svg.document([x, y, w, h], PROBE), PROBE).ok()?;
    let (left, top, right, bottom) = bounds(&small)?;
    // Dari piksel gambar kecil ke satuan gambarnya; yang tidak persegi digambar di tengah.
    let (unit, side) = (w.max(h) / PROBE as f32, (right - left).max(bottom - top) as f32);
    let place = |from: u32, to: u32, start: f32, long: f32| start - (w.max(h) - long) / 2.0 + ((from + to) as f32 - side) / 2.0 * unit;
    draw(&svg.document([place(left, right, x, w), place(top, bottom, y, h), side * unit, side * unit], px), px).ok()
}

/// Batas isi yang terlihat: kiri, atas, kanan, bawah. None bila kosong.
fn bounds(p: &Picture) -> Option<(u32, u32, u32, u32)> {
    let mut all: Option<(u32, u32, u32, u32)> = None;
    for (i, _) in p.pixels.chunks_exact(4).enumerate().filter(|p| p.1[3] > 8) {
        let (x, y) = (i as u32 % p.w, i as u32 / p.w);
        let b = all.unwrap_or((x, y, x + 1, y + 1));
        all = Some((b.0.min(x), b.1.min(y), b.2.max(x + 1), b.3.max(y + 1)));
    }
    all
}

/// Menggambar dokumen yang lebar dan tingginya sudah ditulis `px`.
fn draw(text: &str, px: u32) -> Result<Picture> {
    unsafe {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bitmap = wic.CreateBitmap(px, px, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let target = factory.CreateWicBitmapRenderTarget(
            &bitmap,
            &D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            },
        )?;
        let canvas: ID2D1DeviceContext5 = target.cast()?;
        let stream = SHCreateMemStream(Some(text.as_bytes())).ok_or_else(Error::empty)?;
        let side = px as f32;
        let drawing = canvas.CreateSvgDocument(&stream, D2D_SIZE_F { width: side, height: side })?;
        canvas.BeginDraw();
        canvas.Clear(Some(&D2D1_COLOR_F::default()));
        canvas.DrawSvgDocument(&drawing);
        canvas.EndDraw(None, None)?;
        let mut pixels = vec![0u8; (px * px * 4) as usize];
        bitmap.CopyPixels(std::ptr::null(), px * 4, &mut pixels)?;
        Ok(icons::picture(px, px, pixels))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(p: &Picture, x: f32, y: f32) -> [u8; 4] {
        let i = ((y * p.h as f32) as u32 * p.w + (x * p.w as f32) as u32) as usize * 4;
        p.pixels[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn svg_memenuhi_kotaknya_tanpa_pinggiran_kosong() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        // Kotak merah dan biru di tengah bidang 100 x 60, dengan gaya dari <style>, atribut, dan salinan.
        let text = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 100 60" width="100" height="60"><style>.m{fill:#ff0000}</style>
            <defs><path id="p" d="M0 0h10v20H0z"/></defs><rect class="m" x="40" y="20" width="10" height="20"/><g transform="translate(50 20)" style="fill:#0000ff"><use xlink:href="#p"/></g></svg>"##;
        let p = read(text, 64).unwrap();
        assert_eq!((p.w, p.h), (64, 64));
        assert_eq!((at(&p, 0.1, 0.1), at(&p, 0.1, 0.9)), ([0, 0, 255, 255], [0, 0, 255, 255]), "merah mengisi kiri");
        assert_eq!((at(&p, 0.9, 0.1), at(&p, 0.9, 0.9)), ([255, 0, 0, 255], [255, 0, 0, 255]), "biru mengisi kanan");
        assert!(read("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\"/>", 32).is_none(), "gambar kosong");
    }

    #[test]
    fn gradasi_warna_turunan_dan_lingkaran() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let text = r##"<svg xmlns="http://www.w3.org/2000/svg" color="#00ff00" viewBox="0 0 8 8"><defs><linearGradient id="g" x2="0" y2="1"><stop offset="0" stop-color="#fff"/><stop offset="1" style="stop-color:#000"/></linearGradient></defs><circle cx="4" cy="4" r="4" fill="url(#g)"/><circle cx="4" cy="4" r="1" fill="currentColor"/></svg>"##;
        let p = read(text, 48).unwrap();
        assert!(at(&p, 0.5, 0.08)[0] > 200 && at(&p, 0.5, 0.95)[0] < 60 && at(&p, 0.01, 0.01)[3] == 0);
        assert_eq!(at(&p, 0.5, 0.5), [0, 255, 0, 255]);
    }
}
