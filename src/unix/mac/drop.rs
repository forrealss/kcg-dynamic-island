//! Berkas yang diseret ke jendela KCG Notch, dan dari sana ke aplikasi lain.
pub use crate::shared::drop::*;
use super::{
    clip,
    sys::{self, ns},
    view::desk,
    window::{cursor, pressed},
};
use crate::{
    gfx::{Error, Result},
    news::{Link, News},
    win::window::Handle,
};
use objc2::{AnyThread, rc::autoreleasepool, runtime::ProtocolObject};
use objc2_app_kit::{NSDragOperation, NSDraggingInfo, NSDraggingItem, NSWorkspace};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::{
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

/// Jendelanya menerima berkas selama nilai ini hidup.
pub struct Target(isize);
impl Target {
    /// Dipanggil dari thread pemilik jendelanya.
    pub fn new(window: Handle, link: Link, owner: &'static str) -> Option<Target> {
        Target::with(window, Receiver { link, owner, files: Cell::new(false), placed: None })
    }
    /// Pemiliknya dikabari lewat `Placed`. `discards` benar selama yang ditunjuk adalah Tempat Sampah.
    pub fn placed(window: Handle, link: Link, owner: &'static str, discards: Arc<AtomicBool>) -> Option<Target> {
        Target::with(window, Receiver { link, owner, files: Cell::new(false), placed: Some((window.0, discards, Cell::default())) })
    }
    fn with(window: Handle, by: Receiver) -> Option<Target> {
        let canvas = desk()?.canvas(window.0)?;
        autoreleasepool(|_| canvas.receive(Some(by)));
        Some(Target(window.0))
    }
}
impl Drop for Target {
    fn drop(&mut self) {
        if let Some(c) = desk().and_then(|d| d.canvas(self.0)) {
            autoreleasepool(|_| c.receive(None));
        }
    }
}

/// Yang dikabari tentang seretan di atas sebuah jendela.
pub struct Receiver {
    link: Link,
    owner: &'static str,
    /// Yang sedang diseret memang berkas.
    files: Cell<bool>,
    /// Nomor jendelanya, apakah Tempat Sampah yang ditunjuk, dan letak mouse yang terakhir dikabarkan.
    placed: Option<(isize, Arc<AtomicBool>, Cell<(i32, i32)>)>,
}
impl Receiver {
    fn tell(&self, d: impl std::any::Any + Send) {
        self.link.send(News::Part(self.owner, Box::new(d)));
    }
    /// Berkasnya hanya ditautkan; aslinya tidak pernah dipindahkan, kecuali ke Tempat Sampah.
    fn answer(&self, offered: NSDragOperation) -> NSDragOperation {
        if self.placed.as_ref().is_some_and(|p| p.1.load(Relaxed)) {
            return offered & NSDragOperation::Move;
        }
        [NSDragOperation::Link, NSDragOperation::Copy, NSDragOperation::Generic].into_iter().find(|o| offered.contains(*o)).unwrap_or(NSDragOperation::None)
    }
    /// Seretannya masuk (`fresh`) atau bergerak.
    pub fn moved(&self, info: &ProtocolObject<dyn NSDraggingInfo>, fresh: bool) -> NSDragOperation {
        if fresh {
            self.files.set(!clip::paths(&info.draggingPasteboard()).is_empty());
            if self.files.get() && self.placed.is_none() {
                self.tell(Dragged::Over);
            }
        }
        if !self.files.get() {
            return NSDragOperation::None;
        }
        if let Some((window, _, last)) = &self.placed {
            let at = cursor();
            if last.replace(at) != at || fresh {
                self.tell(Placed::At(*window, at.0, at.1));
            }
        }
        self.answer(info.draggingSourceOperationMask())
    }
    pub fn left(&self) {
        if self.files.take() {
            match &self.placed {
                Some(p) => self.tell(Placed::Left(p.0)),
                None => self.tell(Dragged::Left),
            }
        }
    }
    pub fn dropped(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
        if !self.files.take() {
            return false;
        }
        let (files, (x, y)) = (clip::paths(&info.draggingPasteboard()), cursor());
        match &self.placed {
            Some(p) => self.tell(Placed::Files(p.0, x, y, files)),
            None => self.tell(Dragged::Dropped(files)),
        }
        true
    }
}

/// Menyeret satu berkas ke aplikasi lain. Baru kembali setelah tombol mouse-nya dilepas.
pub fn drag_out(window: Handle, path: &str) -> Result<()> {
    let d = desk().ok_or(Error)?;
    let canvas = d.canvas(window.0).ok_or(Error)?;
    let started = autoreleasepool(|_| {
        let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), ProtocolObject::from_ref(&*sys::file(path)));
        let (icon, at) = (NSWorkspace::sharedWorkspace().iconForFile(&ns(path)), canvas.pointer());
        unsafe { item.setDraggingFrame_contents(NSRect::new(NSPoint::new(at.x - 24.0, at.y - 24.0), NSSize::new(48.0, 48.0)), Some(&icon)) };
        canvas.drag(&item)
    });
    // Seretannya berjalan lewat kejadian biasa, jadi antreannya harus tetap diolah. Sesudah dilepas, kabar selesainya datang
    // setelah gerakan kembalinya; bila tidak pernah datang, ditinggalkan.
    let mut held = Instant::now();
    while started && canvas.dragging() && held.elapsed() < Duration::from_secs(3) {
        d.turn(100.0);
        if pressed() {
            held = Instant::now();
        }
    }
    canvas.end_drag();
    if started { Ok(()) } else { Err(Error) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn jawaban_untuk_yang_menyeret() {
        let bin = Arc::new(AtomicBool::new(false));
        let of = |placed| Receiver { link: Link::new(channel().0, Handle::default()), owner: "rak", files: Cell::new(true), placed };
        let all = NSDragOperation::Copy | NSDragOperation::Link | NSDragOperation::Move;
        assert_eq!((of(None).answer(all), of(None).answer(NSDragOperation::Copy), of(None).answer(NSDragOperation::Move)), (NSDragOperation::Link, NSDragOperation::Copy, NSDragOperation::None));
        let dock = of(Some((7, bin.clone(), Cell::default())));
        assert_eq!(dock.answer(all), NSDragOperation::Link);
        bin.store(true, Relaxed);
        assert_eq!(dock.answer(all), NSDragOperation::Move, "di atas Tempat Sampah");
        dock.left();
        assert!(!dock.files.get());
    }
}
