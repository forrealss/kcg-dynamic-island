//! Pintasan aplikasi yang disematkan di desktopnya.
pub use crate::shared::shortcuts::*;
use super::{
    apps,
    sys::{self, ns},
};
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_foundation::{NSArray, NSDictionary, NSString, NSURL, NSUserDefaults};
use std::path::Path;

/// Keterangan sebuah .app; berkas lain hanya dikenal namanya.
pub fn read(path: &str) -> Shortcut {
    let name = Path::new(path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let about = (!cfg!(test)).then(|| apps::bundle_of(path)).flatten().and_then(|p| apps::about(&p));
    match about {
        Some(a) => Shortcut { name: a.name, path: path.into(), id: a.target.trim_start_matches(apps::FOLDER).into(), target: a.path, arguments: String::new() },
        None => Shortcut { name, path: path.into(), ..Default::default() },
    }
}

type Record = NSDictionary<NSString, AnyObject>;
fn inner(d: &Record, key: &str) -> Option<Retained<Record>> {
    let found = d.objectForKey(&ns(key))?.downcast::<NSDictionary>().ok()?;
    // Isinya selalu diperiksa jenisnya sebelum dipakai.
    Some(unsafe { Retained::cast_unchecked(found) })
}
/// Aplikasi di Dock, dengan urutan yang sama.
pub fn pinned() -> Vec<Shortcut> {
    if cfg!(test) {
        return vec![];
    }
    let of = |item: Retained<AnyObject>| {
        let item: Retained<Record> = unsafe { Retained::cast_unchecked(item.downcast::<NSDictionary>().ok()?) };
        let tile = inner(&item, "tile-data")?;
        let address = inner(&tile, "file-data")?.objectForKey(&ns("_CFURLString"))?.downcast::<NSString>().ok()?;
        Some(read(&sys::path(&*NSURL::URLWithString(&address)?)?)).filter(|s| !s.id.is_empty())
    };
    autoreleasepool(|_| {
        let dock = NSUserDefaults::standardUserDefaults().persistentDomainForName(&ns("com.apple.dock"));
        let all = dock.and_then(|d| d.objectForKey(&ns("persistent-apps"))).and_then(|a| a.downcast::<NSArray>().ok());
        all.iter().flat_map(|a| a.iter()).filter_map(of).collect()
    })
}
