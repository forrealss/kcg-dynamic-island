//! Ikon aplikasi dan berkas.
pub use crate::shared::icons::*;
use super::{
    apps, bits,
    places::RECYCLE_BIN,
    sys::{self, ns},
};
use crate::{core::pixels, gfx::Picture};
use block2::RcBlock;
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::CGSize;
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSArray, NSError, NSPoint, NSRect, NSSize, NSString, NSURLLocalizedTypeDescriptionKey};
use objc2_quick_look_thumbnailing::*;
use std::{path::Path, sync::mpsc::channel, time::Duration};

/// Berkas yang ikonnya dipakai untuk alamat ini. Program di dalam .app memakai ikon aplikasinya.
fn place(target: &str) -> Option<String> {
    if target == RECYCLE_BIN {
        return Some("/System/Library/CoreServices/Dock.app/Contents/Resources/trashempty.png".into()).filter(|p| Path::new(p).exists());
    }
    let found = apps::bundle_of(target).map_or_else(|| target.to_owned(), |p| p.to_string_lossy().into_owned());
    Path::new(&found).exists().then_some(found)
}
/// Membaca langsung; dipanggil dari thread latar.
pub fn read(path: &str, size: u32, icon_only: bool) -> Option<Picture> {
    if cfg!(test) || size == 0 {
        return None;
    }
    let file = place(path)?;
    // Ikon Tempat Sampah sendiri sebuah gambar, jadi yang dipakai isinya, bukan ikon berkasnya.
    let plain = icon_only && path != RECYCLE_BIN || Path::new(&file).is_dir();
    autoreleasepool(|_| if plain { icon(&file, size) } else { thumbnail(&file, size).or_else(|| icon(&file, size)) })
}
fn fitted(image: &CGImage, size: u32) -> Option<Picture> {
    let (w, h) = bits::size(image);
    let small = pixels::fit((w as u32, h as u32), size);
    Some(picture(small.0, small.1, bits::pixels(image, (small.0 as usize, small.1 as usize))?))
}
fn icon(file: &str, size: u32) -> Option<Picture> {
    let image = NSWorkspace::sharedWorkspace().iconForFile(&ns(file));
    let side = f64::from(size);
    // Memilih ukuran yang paling pas dari beberapa yang tersimpan di dalam ikonnya.
    let mut want = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(side, side));
    let drawn = unsafe { image.CGImageForProposedRect_context_hints(&mut want, None, None) }?;
    fitted(&drawn, size)
}
/// Gambar mini seperti di Finder, untuk foto, video, PDF, dan lainnya. None bila jenisnya tidak punya.
fn thumbnail(file: &str, size: u32) -> Option<Picture> {
    let side = CGSize::new(f64::from(size), f64::from(size));
    let (to, answer) = channel();
    unsafe {
        let want = QLThumbnailGenerationRequest::initWithFileAtURL_size_scale_representationTypes(QLThumbnailGenerationRequest::alloc(), &sys::file(file), side, 1.0, QLThumbnailGenerationRequestRepresentationTypes::Thumbnail);
        // Dijawab di thread lain.
        let done = RcBlock::new(move |made: *mut QLThumbnailRepresentation, _: *mut NSError| {
            let _ = to.send(made.as_ref().and_then(|m| fitted(&m.CGImage(), size)));
        });
        let maker = QLThumbnailGenerator::sharedGenerator();
        maker.generateBestRepresentationForRequest_completionHandler(&want, &done);
        answer.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| {
            maker.cancelRequest(&want);
            None
        })
    }
}
/// Nama jenis berkasnya untuk pengguna.
pub fn type_name(path: &str) -> String {
    if cfg!(test) {
        return String::new();
    }
    autoreleasepool(|_| {
        let key = unsafe { NSURLLocalizedTypeDescriptionKey };
        let found = sys::file(path).resourceValuesForKeys_error(&NSArray::from_slice(&[key])).ok()?;
        found.objectForKey(key)?.downcast::<NSString>().ok().map(|t| t.to_string())
    })
    .unwrap_or_default()
}
