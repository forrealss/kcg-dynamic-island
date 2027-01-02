//! Halaman PDF sebagai gambar, digambar oleh Windows sendiri dengan prosesor.
//! Cara bawaannya memakai kartu grafis: itu memuat drivernya ke memori KCG Notch, dan driver AMD macet saat programnya ditutup.
use super::icons;
use crate::gfx::Picture;
use windows::{
    Data::Pdf::PdfDocument,
    Storage::StorageFile,
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::D3D_DRIVER_TYPE_WARP,
            Direct3D11::*,
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
        },
        System::WinRT::Pdf::*,
    },
    core::{Error, HSTRING, Interface, Result},
};

pub struct Pdf {
    file: PdfDocument,
    context: ID2D1DeviceContext,
    renderer: IPdfRendererNative,
}

/// Semuanya dipanggil dari thread latar.
impl Pdf {
    /// Galat bila berkasnya rusak atau dikunci kata sandi. `path` harus memakai garis miring terbalik.
    pub fn open(path: &str) -> Result<Pdf> {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
        let file = PdfDocument::LoadFromFileAsync(&file)?.join()?;
        unsafe {
            let mut device = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, None)?;
            let device: IDXGIDevice = device.ok_or_else(Error::empty)?.cast()?;
            let context = D2D1CreateDevice(&device, None)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            Ok(Pdf { file, context, renderer: PdfCreateRenderer(&device)? })
        }
    }
    pub fn count(&self) -> usize {
        self.file.PageCount().unwrap_or(0) as usize
    }
    /// Perbandingan tinggi terhadap lebar.
    pub fn ratio(&self, i: usize) -> f32 {
        self.file.GetPage(i as u32).and_then(|p| p.Size()).ok().filter(|s| s.Width > 0.0).map_or(1.414, |s| s.Height / s.Width)
    }
    pub fn render(&self, i: usize, width: u32) -> Result<Picture> {
        const WHITE: D2D_COLOR_F = D2D_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let (w, h) = (width, ((width as f32 * self.ratio(i)).round() as u32).max(1));
        let page = self.file.GetPage(i as u32)?;
        let bitmap = |options| unsafe {
            let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, bitmapOptions: options, ..Default::default() };
            self.context.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &p)
        };
        unsafe {
            let (target, copy) = (bitmap(D2D1_BITMAP_OPTIONS_TARGET)?, bitmap(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)?);
            self.context.SetTarget(&target);
            self.context.BeginDraw();
            self.context.Clear(Some(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }));
            let how = PDF_RENDER_PARAMS { DestinationWidth: w, DestinationHeight: h, BackgroundColor: WHITE, IgnoreHighContrast: 1, ..Default::default() };
            let drawn = self.renderer.RenderPageToDeviceContext(&page, &self.context, Some(&how));
            self.context.EndDraw(None, None)?;
            self.context.SetTarget(None);
            drawn?;
            copy.CopyFromBitmap(None, &target, None)?;
            let map = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let pixels = (0..h as usize).flat_map(|y| std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), w as usize * 4)).copied().collect();
            copy.Unmap()?;
            let _ = page.Close();
            Ok(icons::picture(w, h, pixels))
        }
    }
}
