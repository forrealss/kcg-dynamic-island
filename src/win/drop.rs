//! Menyeret berkas ke notch, dan dari notch ke aplikasi lain.
use super::clip;
use crate::news::{Link, News};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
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

/// Jendelanya menerima berkas selama nilai ini hidup.
pub struct Target(HWND);

impl Target {
    /// Dipanggil dari thread pemilik jendelanya.
    pub fn new(hwnd: HWND, link: Link, owner: &'static str) -> Option<Target> {
        unsafe {
            OleInitialize(None).ok()?;
            let target: IDropTarget = Receiver { link, owner, files: AtomicBool::new(false) }.into();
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
}

const FILES: FORMATETC = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };

impl Receiver {
    fn tell(&self, d: Dragged) {
        self.link.send(News::Part(self.owner, Box::new(d)));
    }
    /// Berkasnya hanya ditautkan; aslinya tidak pernah dipindahkan.
    fn answer(&self, effect: *mut DROPEFFECT) {
        if let Some(e) = unsafe { effect.as_mut() } {
            *e = if self.files.load(Relaxed) { *e & DROPEFFECT_LINK } else { DROPEFFECT_NONE };
        }
    }
}

impl IDropTarget_Impl for Receiver_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, _at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.files.store(data.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&FILES) }.is_ok()), Relaxed);
        if self.files.load(Relaxed) {
            self.tell(Dragged::Over);
        }
        self.answer(effect);
        Ok(())
    }
    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, _at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(effect);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if self.files.swap(false, Relaxed) {
            self.tell(Dragged::Left);
        }
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, _at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(effect);
        if self.files.swap(false, Relaxed)
            && let Some(data) = data.as_ref()
        {
            self.tell(Dragged::Dropped(files_of(data).unwrap_or_default()));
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
            let target: IDropTarget = Receiver { link, owner: "rak", files: AtomicBool::new(false) }.into();
            let (keys, at) = (MODIFIERKEYS_FLAGS(0), POINTL::default());
            let mut effect = DROPEFFECT_COPY | DROPEFFECT_LINK;
            target.DragEnter(&data, keys, at, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_LINK);
            target.DragLeave().unwrap();
            target.DragEnter(&data, keys, at, &mut effect).unwrap();
            effect = DROPEFFECT_COPY | DROPEFFECT_LINK;
            target.Drop(&data, keys, at, &mut effect).unwrap();
            drop(target.cast::<windows::core::IUnknown>());
        }
        let next = || match from.try_recv().unwrap() {
            News::Part("rak", d) => *d.downcast::<Dragged>().unwrap(),
            _ => panic!(),
        };
        assert!(matches!(next(), Dragged::Over) && matches!(next(), Dragged::Left) && matches!(next(), Dragged::Over));
        let Dragged::Dropped(all) = next() else { panic!() };
        assert_eq!(all.iter().map(|p| crate::core::shelf::name_of(p).to_owned()).collect::<Vec<_>>(), [file.file_name().unwrap().to_string_lossy()]);
        std::fs::remove_file(file).unwrap();
    }
}
