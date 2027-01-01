//! Menggambar SVG menjadi piksel dengan Direct2D perangkat lunak.
pub use crate::shared::svg::*;
use super::icons;
use crate::gfx::Picture;
use windows::{
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        UI::Shell::SHCreateMemStream,
    },
    core::{Error, Interface, Result},
};

/// Menggambar dokumen yang lebar dan tingginya sudah ditulis `px`.
pub fn draw(text: &str, px: u32) -> Result<Picture> {
    unsafe {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let wic = super::images::wic()?;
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

