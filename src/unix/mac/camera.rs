//! Membaca gambar kamera hanya di memori lewat AVFoundation. Kamera menyala selama `Camera` hidup.
use super::cfkit::declared;
use crate::news::{Link, News};
pub use crate::shared::camera::*;
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, Bool, ProtocolObject},
};
use objc2_av_foundation::*;
use objc2_core_media::CMSampleBuffer;
use objc2_core_video::*;
use objc2_foundation::{NSDictionary, NSNumber, NSObject, NSObjectProtocol, NSString};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{RecvTimeoutError, channel},
    },
    thread::sleep,
    time::Duration,
};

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
            autoreleasepool(|_| {
                let eye = Eye::alloc().set_ivars(Ivars { link: link.clone(), pending, stop: stop.clone() });
                let eye: Retained<Eye> = unsafe { msg_send![super(eye), init] };
                let (state, open) = match open(&eye) {
                    Ok(o) => (State::Running, Some(o)),
                    Err(s) => (s, None),
                };
                if !stop.load(Relaxed) {
                    link.send(News::Part("warna", Box::new(Seen::State(state))));
                }
                let Some((session, output)) = open else { return };
                while !stop.load(Relaxed) {
                    sleep(Duration::from_millis(120));
                }
                unsafe {
                    output.setSampleBufferDelegate_queue(None, None);
                    session.stopRunning();
                }
            });
        });
        camera
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

struct Ivars {
    link: Link,
    pending: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}
define_class!(
    #[unsafe(super(NSObject))]
    #[name = "HanzDeckKamera"]
    #[ivars = Ivars]
    struct Eye;

    unsafe impl NSObjectProtocol for Eye {}

    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Eye {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn seen(&self, _: &AVCaptureOutput, buffer: &CMSampleBuffer, _: &AVCaptureConnection) {
            let me = self.ivars();
            // Selama gambar sebelumnya belum dipakai, yang baru tidak perlu diubah dulu.
            if me.pending.load(Relaxed) || me.stop.load(Relaxed) {
                return;
            }
            if let Some(seen) = frame(buffer) {
                me.pending.store(true, Relaxed);
                me.link.send(News::Part("warna", Box::new(seen)));
            }
        }
    }
);

/// Menunggu jawaban pengguna bila izinnya belum pernah ditanyakan.
fn allowed(video: &AVMediaType, stop: &AtomicBool) -> Result<(), State> {
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(video) } {
        AVAuthorizationStatus::Authorized => return Ok(()),
        AVAuthorizationStatus::NotDetermined => {}
        _ => return Err(State::Denied),
    }
    let (to, from) = channel();
    let answered = RcBlock::new(move |ok: Bool| {
        let _ = to.send(ok.as_bool());
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &answered) };
    loop {
        match from.recv_timeout(Duration::from_millis(200)) {
            Ok(true) => return Ok(()),
            Err(RecvTimeoutError::Timeout) if !stop.load(Relaxed) => {}
            _ => return Err(State::Denied),
        }
    }
}

type Opened = (Retained<AVCaptureSession>, Retained<AVCaptureVideoDataOutput>);

fn open(eye: &Eye) -> Result<Opened, State> {
    if !declared("NSCameraUsageDescription") {
        return Err(State::Denied);
    }
    unsafe {
        let video = AVMediaTypeVideo.ok_or(State::NoCamera)?;
        let device = AVCaptureDevice::defaultDeviceWithMediaType(video).ok_or(State::NoCamera)?;
        allowed(video, &eye.ivars().stop)?;
        let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device).map_err(|_| State::Busy)?;
        let (session, output) = (AVCaptureSession::new(), AVCaptureVideoDataOutput::new());
        // Nama setelannya bertipe teks Core Foundation, yang sama saja dengan NSString.
        let (key, bgra) = (&*(kCVPixelBufferPixelFormatTypeKey as *const _ as *const NSString), NSNumber::new_u32(kCVPixelFormatType_32BGRA));
        output.setVideoSettings(Some(&NSDictionary::from_slices(&[key], &[bgra.as_ref() as &AnyObject])));
        output.setAlwaysDiscardsLateVideoFrames(true);
        output.setSampleBufferDelegate_queue(Some(ProtocolObject::from_ref(eye)), Some(&DispatchQueue::new("kcgnotch.kamera", None)));
        session.beginConfiguration();
        // Resolusi kecil sudah cukup untuk membaca warna dan jauh lebih hemat.
        if session.canSetSessionPreset(AVCaptureSessionPreset640x480) {
            session.setSessionPreset(AVCaptureSessionPreset640x480);
        }
        let fits = session.canAddInput(&input) && session.canAddOutput(&output);
        if fits {
            session.addInput(&input);
            session.addOutput(&output);
        }
        session.commitConfiguration();
        if fits {
            session.startRunning();
        }
        if session.isRunning() { Ok((session, output)) } else { Err(State::Busy) }
    }
}

fn frame(buffer: &CMSampleBuffer) -> Option<Seen> {
    static NEXT: AtomicU64 = AtomicU64::new(1 << 40);
    unsafe {
        let image = buffer.image_buffer()?;
        if CVPixelBufferLockBaseAddress(&image, CVPixelBufferLockFlags::ReadOnly) != kCVReturnSuccess {
            return None;
        }
        let (w, h, stride, start) = (CVPixelBufferGetWidth(&image), CVPixelBufferGetHeight(&image), CVPixelBufferGetBytesPerRow(&image), CVPixelBufferGetBaseAddress(&image).cast::<u8>());
        let sound = !start.is_null() && w >= 16 && h >= 16 && stride >= w * 4 && CVPixelBufferGetPixelFormatType(&image) == kCVPixelFormatType_32BGRA;
        let seen = sound.then(|| {
            // Baris di memorinya bisa lebih panjang daripada gambarnya.
            let mut bytes = Vec::with_capacity(w * h * 4);
            (0..h).for_each(|y| bytes.extend_from_slice(std::slice::from_raw_parts(start.add(y * stride), w * 4)));
            prepare(&bytes, w, h, NEXT.fetch_add(1, Relaxed))
        });
        CVPixelBufferUnlockBaseAddress(&image, CVPixelBufferLockFlags::ReadOnly);
        seen
    }
}
