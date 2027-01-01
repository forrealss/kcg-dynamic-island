//! Membaca gambar kamera hanya di memori. Kamera menyala selama `Camera` hidup.
use crate::{
    gfx::Picture,
    news::{Link, News},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::{
        Capture::{
            Frames::{MediaFrameReader, MediaFrameReaderStartStatus, MediaFrameSourceGroup, MediaFrameSourceInfo, MediaFrameSourceKind},
            MediaCapture, MediaCaptureInitializationSettings, MediaCaptureMemoryPreference, MediaCaptureSharingMode, MediaStreamType, StreamingCaptureMode,
        },
        MediaProperties::MediaEncodingSubtypes,
    },
    Storage::Streams::Buffer,
    Win32::{
        Foundation::{E_ACCESSDENIED, E_FAIL},
        System::WinRT::{IBufferByteAccess, RO_INIT_MULTITHREADED, RoInitialize},
    },
    core::{Error, Interface, Result},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Off,
    Starting,
    Running,
    NoCamera,
    Denied,
    Busy,
}

/// Kabar untuk halamannya: keadaan, atau satu gambar beserta warna rata-rata di tengahnya.
pub enum Seen {
    State(State),
    Frame(Picture, [f64; 3]),
}

pub struct Camera {
    stop: Arc<AtomicBool>,
    /// Gambar terakhir belum sempat dipakai, jadi yang baru dilewati.
    pub pending: Arc<AtomicBool>,
}

impl Camera {
    pub fn start(link: Link) -> Camera {
        let (stop, pending) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let camera = Camera { stop: stop.clone(), pending: pending.clone() };
        std::thread::spawn(move || {
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            let (state, open) = match open(&link, &pending) {
                Ok(o) => (State::Running, Some(o)),
                Err(s) => (s, None),
            };
            if !stop.load(Ordering::Relaxed) {
                link.send(News::Part("warna", Box::new(Seen::State(state))));
            }
            let Some((capture, reader)) = open else { return };
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            let _ = reader.StopAsync().and_then(|a| a.join());
            let _ = reader.Close();
            let _ = capture.Close();
        });
        camera
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

type Opened = (MediaCapture, MediaFrameReader);

fn pick() -> Result<Option<(MediaFrameSourceGroup, MediaFrameSourceInfo)>> {
    let mut best = None;
    for group in MediaFrameSourceGroup::FindAllAsync()?.join()? {
        for info in group.SourceInfos()? {
            if info.SourceKind()? != MediaFrameSourceKind::Color {
                continue;
            }
            match info.MediaStreamType()? {
                MediaStreamType::VideoPreview => return Ok(Some((group.clone(), info))),
                MediaStreamType::VideoRecord if best.is_none() => best = Some((group.clone(), info)),
                _ => {}
            }
        }
    }
    Ok(best)
}

fn open(link: &Link, pending: &Arc<AtomicBool>) -> std::result::Result<Opened, State> {
    let Ok(Some((group, info))) = pick() else { return Err(State::NoCamera) };
    let attempt = |sharing| begin(&group, &info, sharing, link.clone(), pending.clone());
    let denied = |e: &Error| e.code() == E_ACCESSDENIED;
    match attempt(MediaCaptureSharingMode::ExclusiveControl) {
        Ok(o) => Ok(o),
        Err(e) if denied(&e) => Err(State::Denied),
        // Kamera yang sedang dipakai aplikasi lain kadang masih bisa dibaca bersama.
        Err(_) => attempt(MediaCaptureSharingMode::SharedReadOnly).map_err(|e| if denied(&e) { State::Denied } else { State::Busy }),
    }
}

fn begin(group: &MediaFrameSourceGroup, info: &MediaFrameSourceInfo, sharing: MediaCaptureSharingMode, link: Link, pending: Arc<AtomicBool>) -> Result<Opened> {
    let capture = MediaCapture::new()?;
    let set = MediaCaptureInitializationSettings::new()?;
    set.SetSourceGroup(group)?;
    set.SetSharingMode(sharing)?;
    set.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
    set.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
    capture.InitializeWithSettingsAsync(&set)?.join()?;
    match read(&capture, info, sharing, link, pending) {
        Ok(reader) => Ok((capture, reader)),
        Err(e) => {
            let _ = capture.Close();
            Err(e)
        }
    }
}

fn read(capture: &MediaCapture, info: &MediaFrameSourceInfo, sharing: MediaCaptureSharingMode, link: Link, pending: Arc<AtomicBool>) -> Result<MediaFrameReader> {
    let source = capture.FrameSources()?.Lookup(&info.Id()?)?;
    if sharing == MediaCaptureSharingMode::ExclusiveControl {
        // Resolusi kecil sudah cukup untuk membaca warna dan jauh lebih hemat.
        let nv12 = MediaEncodingSubtypes::Nv12()?;
        let mut formats = vec![];
        for f in source.SupportedFormats()? {
            let (v, r) = (f.VideoFormat()?, f.FrameRate()?);
            let (w, h, n, d) = (v.Width()?, v.Height()?, r.Numerator()?, r.Denominator()?);
            if w >= 480 && d > 0 && (10..=31).contains(&(n / d)) {
                formats.push((w * h, f.Subtype()? != nv12, f));
            }
        }
        if let Some((.., f)) = formats.into_iter().min_by_key(|f| (f.0, f.1)) {
            source.SetFormatAsync(&f)?.join()?;
        }
    }
    let reader = capture.CreateFrameReaderWithSubtypeAsync(&source, &MediaEncodingSubtypes::Argb32()?)?.join()?;
    reader.FrameArrived(&TypedEventHandler::new(move |reader: windows::core::Ref<MediaFrameReader>, _| {
        // Selama gambar sebelumnya belum dipakai, yang baru tidak perlu diubah dulu.
        if let Some(reader) = reader.as_ref()
            && !pending.load(Ordering::Relaxed)
            && let Ok(seen) = frame(reader)
        {
            pending.store(true, Ordering::Relaxed);
            link.send(News::Part("warna", Box::new(seen)));
        }
        Ok(())
    }))?;
    if reader.StartAsync()?.join()? == MediaFrameReaderStartStatus::Success { Ok(reader) } else { Err(Error::new(E_FAIL, "Kamera tidak mau memulai.")) }
}

fn frame(reader: &MediaFrameReader) -> Result<Seen> {
    static NEXT: AtomicU64 = AtomicU64::new(1 << 40);
    let frame = reader.TryAcquireLatestFrame()?;
    let bitmap = frame.VideoMediaFrame()?.SoftwareBitmap()?;
    let good = SoftwareBitmap::ConvertWithAlpha(&bitmap, BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)?;
    let _ = (bitmap.Close(), frame.Close());
    let (w, h) = (good.PixelWidth()? as usize, good.PixelHeight()? as usize);
    let buffer = Buffer::Create((w * h * 4) as u32)?;
    good.CopyToBuffer(&buffer)?;
    good.Close()?;
    let bytes = unsafe { std::slice::from_raw_parts(buffer.cast::<IBufferByteAccess>()?.Buffer()?, buffer.Length()? as usize) };
    Ok(prepare(bytes, w, h, NEXT.fetch_add(1, Ordering::Relaxed)))
}

/// Mencerminkan gambarnya, supaya terasa seperti bercermin saat mengarahkan benda, dan merata-ratakan warna tengahnya.
pub fn prepare(bytes: &[u8], w: usize, h: usize, id: u64) -> Seen {
    let mut pixels = vec![0u8; w * h * 4];
    for (to, from) in pixels.chunks_exact_mut(w * 4).zip(bytes.chunks_exact(w * 4)) {
        for (t, f) in to.chunks_exact_mut(4).zip(from.chunks_exact(4).rev()) {
            t.copy_from_slice(&[f[0], f[1], f[2], 255]);
        }
    }
    let half = (w.min(h) / 24).max(2);
    let (mut sum, mut n) = ([0.0; 3], 0.0);
    for y in h / 2 - half..h / 2 + half {
        for x in w / 2 - half..w / 2 + half {
            let p = &pixels[(y * w + x) * 4..];
            for (i, s) in sum.iter_mut().enumerate() {
                *s += p[2 - i] as f64;
            }
            n += 1.0;
        }
    }
    Seen::Frame(Picture { w: w as u32, h: h as u32, pixels, id }, sum.map(|s| s / n))
}
