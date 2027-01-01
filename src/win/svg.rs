//! Menggambar SVG menjadi piksel dengan Direct2D perangkat lunak.
use super::icons;
use crate::gfx::Picture;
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

/// Menggambar dokumen yang lebar dan tingginya sudah ditulis `px`. Dipanggil dari thread yang COM-nya sudah disiapkan.
pub fn draw(text: &str, px: u32) -> Result<Picture> {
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

    #[test]
    fn coba() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let tests = [
            ("atribut", r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="40" height="40"><rect width="10" height="5" fill="#ff0000"/><circle cx="5" cy="7.5" r="2" fill="url(#g)"/><defs><linearGradient id="g"><stop offset="0" stop-color="#00f"/><stop offset="1" stop-color="#0f0"/></linearGradient></defs></svg>"##),
            ("style", r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="40" height="40"><rect width="10" height="5" style="fill:#ff0000;opacity:0.5"/></svg>"##),
            ("css", r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="40" height="40"><style>.a{fill:#ff0000}</style><rect class="a" width="10" height="5"/></svg>"##),
            ("grup", r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10" width="40" height="40"><defs><path id="p" d="M0 0h10v5H0z"/></defs><g transform="translate(0 5)" fill="#00ff00"><use xlink:href="#p"/></g></svg>"##),
            ("topeng", r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="40" height="40"><clipPath id="c"><rect width="5" height="10"/></clipPath><mask id="m"><rect width="10" height="10" fill="#fff"/></mask><g clip-path="url(#c)"><rect width="10" height="10" fill="#00f"/></g><g mask="url(#m)"><rect x="5" width="5" height="5" fill="#f0f"/></g></svg>"##),
        ];
        for (name, text) in tests {
            match draw(text, 40) {
                Ok(p) => {
                    let at = |x: usize, y: usize| &p.pixels[(y * 40 + x) * 4..][..4];
                    println!("{name}: atas {:?} bawah {:?} kanan atas {:?}", at(10, 8), at(20, 30), at(30, 8));
                }
                Err(e) => println!("{name}: {e}"),
            }
        }
    }
}
