//! Menyeret berkas ke notch, dan dari notch ke aplikasi lain.
use super::clip;
use crate::news::{Link, News};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use windows::{
    Win32::{
        Foundation::{HWND, POINTL},
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL},
            Ole::*,
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{
            Input::KeyboardAndMouse::ReleaseCapture,
            Shell::{BHID_DataObject, HDROP, IShellItem, SHCreateItemFromParsingName, SHDoDragDrop},
        },
    },
    core::{HSTRING, Ref, Result, implement},
};

/// Kabar selama ada berkas yang diseret di atas jendelanya.
pub enum Dragged {
    Over,
    Left,
    Dropped(Vec<String>),
}

/// Kabar untuk jendela yang peduli letak mouse-nya, misalnya Dock: nomor jendelanya, lalu titiknya di layar.
pub enum Placed {
    At(isize, i32, i32),
    Left(isize),
    Files(isize, i32, i32, Vec<String>),
}

/// Jendelanya menerima berkas selama nilai ini hidup.
pub struct Target(HWND);

impl Target {
    /// Dipanggil dari thread pemilik jendelanya.
    pub fn new(hwnd: HWND, link: Link, owner: &'static str) -> Option<Target> {
        Target::with(hwnd, Receiver { link, owner, files: AtomicBool::new(false), placed: None })
    }
    /// Pemiliknya dikabari lewat `Placed`. `discards` benar selama yang ditunjuk adalah Tempat Sampah.
    pub fn placed(hwnd: HWND, link: Link, owner: &'static str, discards: Arc<AtomicBool>) -> Option<Target> {
        Target::with(hwnd, Receiver { link, owner, files: AtomicBool::new(false), placed: Some((hwnd.0 as isize, discards, Mutex::default())) })
    }
    fn with(hwnd: HWND, receiver: Receiver) -> Option<Target> {
        unsafe {
            OleInitialize(None).ok()?;
            let target: IDropTarget = receiver.into();
            RegisterDragDrop(hwnd, &target).ok()?;
        }
        Some(Target(hwnd))
    }
}
impl Drop for Target {
    fn drop(&mut self) {
        let _ = unsafe { RevokeDragDrop(self.0) };
    }
}

#[implement(IDropTarget)]
struct Receiver {
    link: Link,
    owner: &'static str,
    /// Yang sedang diseret memang berkas.
    files: AtomicBool,
    /// Nomor jendelanya, apakah Tempat Sampah yang ditunjuk, dan letak mouse yang terakhir dikabarkan.
    placed: Option<(isize, Arc<AtomicBool>, Mutex<(i32, i32)>)>,
}

const FILES: FORMATETC = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };

impl Receiver {
    fn tell(&self, d: Dragged) {
        self.link.send(News::Part(self.owner, Box::new(d)));
    }
    /// Berkasnya hanya ditautkan; aslinya tidak pernah dipindahkan. Saat dijatuhkan ke Tempat Sampah jawabannya kosong:
    /// "pindah" membuat Explorer ikut menghapus berkas yang sama.
    fn answer(&self, effect: *mut DROPEFFECT, dropped: bool) {
        let discards = self.placed.as_ref().is_some_and(|p| p.1.load(Relaxed));
        if let Some(e) = unsafe { effect.as_mut() } {
            *e = match (self.files.load(Relaxed), discards) {
                (false, _) => DROPEFFECT_NONE,
                (_, false) => *e & DROPEFFECT_LINK,
                _ if dropped => DROPEFFECT_NONE,
                _ => *e & DROPEFFECT_MOVE,
            };
        }
    }
    fn moved(&self, at: &POINTL, fresh: bool) {
        if let Some((window, _, last)) = self.placed.as_ref().filter(|_| self.files.load(Relaxed))
            && let Ok(mut last) = last.lock()
            && (std::mem::replace(&mut *last, (at.x, at.y)) != (at.x, at.y) || fresh)
        {
            self.link.send(News::Part(self.owner, Box::new(Placed::At(*window, at.x, at.y))));
        }
    }
}

impl IDropTarget_Impl for Receiver_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.files.store(data.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&FILES) }.is_ok()), Relaxed);
        if self.files.load(Relaxed) && self.placed.is_none() {
            self.tell(Dragged::Over);
        }
        self.moved(at, true);
        self.answer(effect, false);
        Ok(())
    }
    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.moved(at, false);
        self.answer(effect, false);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if self.files.swap(false, Relaxed) {
            match &self.placed {
                Some(p) => self.link.send(News::Part(self.owner, Box::new(Placed::Left(p.0)))),
                None => self.tell(Dragged::Left),
            }
        }
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(effect, true);
        if self.files.swap(false, Relaxed)
            && let Some(data) = data.as_ref()
        {
            let files = files_of(data).unwrap_or_default();
            match &self.placed {
                Some(p) => self.link.send(News::Part(self.owner, Box::new(Placed::Files(p.0, at.x, at.y, files)))),
                None => self.tell(Dragged::Dropped(files)),
            }
        }
        Ok(())
    }
}

fn files_of(data: &IDataObject) -> Result<Vec<String>> {
    unsafe {
        let mut medium = data.GetData(&FILES)?;
        let all = clip::paths(HDROP(medium.u.hGlobal.0));
        ReleaseStgMedium(&mut medium);
        Ok(all)
    }
}

/// Menyeret satu berkas ke aplikasi lain. Baru kembali setelah tombol mouse-nya dilepas.
pub fn drag_out(hwnd: HWND, path: &str) -> Result<()> {
    unsafe {
        let _ = ReleaseCapture();
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        SHDoDragDrop(Some(hwnd), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use windows::core::Interface;

    /// Objek data dari berkas sungguhan di folder sementara, tanpa menyentuh mouse atau papan klip pengguna.
    #[test]
    fn berkas_yang_dijatuhkan_dikabarkan() {
        let (to, from) = channel();
        let link = Link::new(to, HWND::default());
        let window = crate::win::window::Window::new().unwrap();
        assert!(Target::new(window.hwnd, link.clone(), "rak").is_some(), "jendela notch bisa menerima seretan");
        let file = std::env::temp_dir().join(format!("hanzdeck-seret-{}.txt", std::process::id()));
        std::fs::write(&file, "isi").unwrap();
        unsafe {
            OleInitialize(None).unwrap();
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(file.as_path()), None).unwrap();
            let data: IDataObject = item.BindToHandler(None, &BHID_DataObject).unwrap();
            let target: IDropTarget = Receiver { link: link.clone(), owner: "rak", files: AtomicBool::new(false), placed: None }.into();
            let (keys, at) = (MODIFIERKEYS_FLAGS(0), POINTL::default());
            let mut effect = DROPEFFECT_COPY | DROPEFFECT_LINK;
            target.DragEnter(&data, keys, at, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_LINK);
            target.DragLeave().unwrap();
            target.DragEnter(&data, keys, at, &mut effect).unwrap();
            effect = DROPEFFECT_COPY | DROPEFFECT_LINK;
            target.Drop(&data, keys, at, &mut effect).unwrap();
            drop(target.cast::<windows::core::IUnknown>());

            // Di atas Tempat Sampah tandanya "pindah", tetapi sumbernya tidak boleh ikut menghapus.
            let bin = Arc::new(AtomicBool::new(false));
            let target: IDropTarget = Receiver { link, owner: "dock", files: AtomicBool::new(false), placed: Some((7, bin.clone(), Mutex::default())) }.into();
            let all = DROPEFFECT_COPY | DROPEFFECT_LINK | DROPEFFECT_MOVE;
            effect = all;
            target.DragEnter(&data, keys, POINTL { x: 3, y: 4 }, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_LINK);
            bin.store(true, Relaxed);
            effect = all;
            target.DragOver(keys, POINTL { x: 3, y: 4 }, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_MOVE);
            effect = all;
            target.Drop(&data, keys, POINTL { x: 5, y: 6 }, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_NONE);
        }
        let next = || match from.try_recv().unwrap() {
            News::Part("rak", d) => *d.downcast::<Dragged>().unwrap(),
            _ => panic!(),
        };
        assert!(matches!(next(), Dragged::Over) && matches!(next(), Dragged::Left) && matches!(next(), Dragged::Over));
        let Dragged::Dropped(all) = next() else { panic!() };
        assert_eq!(all.iter().map(|p| crate::core::shelf::name_of(p).to_owned()).collect::<Vec<_>>(), [file.file_name().unwrap().to_string_lossy()]);
        let next = || match from.try_recv().unwrap() {
            News::Part("dock", d) => *d.downcast::<Placed>().unwrap(),
            _ => panic!(),
        };
        // Mouse yang diam tidak dikabarkan berulang.
        assert!(matches!(next(), Placed::At(7, 3, 4)));
        assert!(matches!(next(), Placed::Files(7, 5, 6, f) if f.len() == 1));
        std::fs::remove_file(file).unwrap();
    }
}
