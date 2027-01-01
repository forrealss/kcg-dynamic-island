//! Memutar video dan suara di pratinjau.
pub use crate::shared::film::*;
use super::{
    sys,
    view::{Canvas, desk, still},
};
use crate::{
    gfx::{Error, Result},
    news::{Link, News},
    win::window::Handle,
};
use block2::RcBlock;
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, NSObjectProtocol, ProtocolObject},
};
use objc2_av_foundation::*;
use objc2_core_media::CMTime;
use objc2_foundation::{NSArray, NSNotification, NSNotificationCenter, NSNotificationName};
use objc2_quartz_core::CATransaction;
use std::{
    ptr::NonNull,
    sync::{Arc, OnceLock},
};

pub struct Film {
    player: Retained<AVPlayer>,
    item: Retained<AVPlayerItem>,
    /// Lapisan gambarnya dan jendela yang memuatnya; None untuk suara saja.
    screen: Option<(Retained<AVPlayerLayer>, Retained<Canvas>)>,
    /// Diketahui setelah berkasnya dibaca.
    size: Arc<OnceLock<(u32, u32)>>,
    heard: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

/// Ukuran videonya setelah diputar menurut arah kameranya; None untuk suara.
fn size_of(asset: &AVURLAsset) -> Option<(u32, u32)> {
    unsafe {
        // Penggantinya menunggu lewat fungsi lain, sedangkan daftarnya di sini sudah pasti terbaca.
        #[allow(deprecated)]
        let track = asset.tracksWithMediaType(AVMediaTypeVideo?).iter().next()?;
        let (s, t) = (track.naturalSize(), track.preferredTransform());
        let (w, h) = ((s.width * t.a + s.height * t.c).abs().round() as u32, (s.width * t.b + s.height * t.d).abs().round() as u32);
        (w > 0 && h > 0).then_some((w, h))
    }
}

impl Film {
    /// Langsung diputar. `parent` jendela yang memuat gambarnya; None untuk suara saja.
    pub fn open(path: &str, parent: Option<Handle>, link: Link, owner: &'static str, serial: u64) -> Result<Film> {
        let d = desk().ok_or(Error)?;
        let canvas = match parent {
            Some(p) => Some(d.canvas(p.0).ok_or(Error)?),
            None => None,
        };
        let tell = move |e: Event| link.send(News::Part(owner, Box::new(Told(serial, e))));
        autoreleasepool(|_| unsafe {
            let asset = AVURLAsset::URLAssetWithURL_options(&sys::file(path), None);
            let item = AVPlayerItem::playerItemWithAsset(&asset, d.mtm);
            let player = AVPlayer::playerWithPlayerItem(Some(&item), d.mtm);
            player.setVolume(0.6);
            let screen = canvas.and_then(|c| {
                let layer = AVPlayerLayer::playerLayerWithPlayer(Some(&player));
                // Di atas isi jendelanya; ukurannya diberikan lewat `place`.
                still(|| c.base().map(|b| b.addSublayer(&layer)))?;
                Some((layer, c))
            });
            let size = Arc::new(OnceLock::new());
            let (same, known, ready) = (asset.clone(), size.clone(), tell.clone());
            // Dipanggil di thread lain setelah ketiganya terbaca, atau gagal dibaca.
            let read = RcBlock::new(move || {
                if !same.isPlayable() {
                    return ready(Event::Failed);
                }
                if let Some(s) = size_of(&same) {
                    let _ = known.set(s);
                }
                ready(Event::Ready);
            });
            asset.loadValuesAsynchronouslyForKeys_completionHandler(&NSArray::from_retained_slice(&["playable", "duration", "tracks"].map(sys::ns)), Some(&read));
            let on = |name: &NSNotificationName, e: Event| {
                let (tell, item) = (tell.clone(), &*item as &AnyObject);
                let block = RcBlock::new(move |_: NonNull<NSNotification>| tell(e));
                NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(name), Some(item), None, &block)
            };
            let heard = vec![on(AVPlayerItemDidPlayToEndTimeNotification, Event::Ended), on(AVPlayerItemFailedToPlayToEndTimeNotification, Event::Failed)];
            player.play();
            Ok(Film { player, item, screen, size, heard })
        })
    }
    pub fn play(&self, on: bool) {
        autoreleasepool(|_| unsafe { if on { self.player.play() } else { self.player.pause() } });
    }
    /// Detik.
    pub fn at(&self) -> f64 {
        Some(unsafe { self.player.currentTime().seconds() }).filter(|t| t.is_finite()).unwrap_or(0.0).max(0.0)
    }
    pub fn seek(&self, to: f64) {
        // Tanpa kelonggaran, supaya berhenti tepat di tempat yang dipilih dan bukan di gambar utuh terdekat.
        autoreleasepool(|_| unsafe { self.player.seekToTime_toleranceBefore_toleranceAfter(CMTime::with_seconds(to.max(0.0), 600), CMTime::new(0, 1), CMTime::new(0, 1)) });
    }
    /// Lamanya dalam detik; None selama belum diketahui.
    pub fn length(&self) -> Option<f64> {
        Some(unsafe { self.item.duration().seconds() }).filter(|d| d.is_finite() && *d > 0.0)
    }
    pub fn video_size(&self) -> Option<(u32, u32)> {
        self.size.get().copied()
    }
    /// Letak gambarnya di dalam jendela induknya, dalam piksel.
    pub fn place(&self, area: (i32, i32, i32, i32)) {
        if let Some((layer, canvas)) = &self.screen {
            autoreleasepool(|_| still(|| layer.setFrame(canvas.place(area))));
            CATransaction::flush();
        }
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        autoreleasepool(|_| unsafe {
            let center = NSNotificationCenter::defaultCenter();
            for h in &self.heard {
                let token: &ProtocolObject<dyn NSObjectProtocol> = h;
                center.removeObserver(token.as_ref());
            }
            self.player.pause();
            self.player.replaceCurrentItemWithPlayerItem(None);
            if let Some((layer, _)) = &self.screen {
                still(|| layer.removeFromSuperlayer());
            }
        });
    }
}
