//! Mengambil alih tombol volume supaya indikator bawaan Windows tidak muncul.
//! Berjalan di thread sendiri agar mengetik tidak pernah menunggu tampilan KCG Notch.
use super::audio::Ask;
use std::sync::{
    Mutex,
    mpsc::{Sender, channel},
};
use windows::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

static TO: Mutex<Option<Sender<Ask>>> = Mutex::new(None);

pub struct VolumeKeys(u32);

impl VolumeKeys {
    pub fn take(audio: Sender<Ask>) -> VolumeKeys {
        if let Ok(mut to) = TO.lock() {
            *to = Some(audio);
        }
        let (ready, id) = channel();
        std::thread::spawn(move || unsafe {
            let hook = GetModuleHandleW(None).and_then(|m| SetWindowsHookExW(WH_KEYBOARD_LL, Some(pressed), Some(m.into()), 0));
            let _ = ready.send(GetCurrentThreadId());
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {}
            if let Ok(h) = hook {
                let _ = UnhookWindowsHookEx(h);
            }
        });
        VolumeKeys(id.recv().unwrap_or(0))
    }
}
impl Drop for VolumeKeys {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

extern "system" fn pressed(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = VIRTUAL_KEY(unsafe { (*(data.0 as *const KBDLLHOOKSTRUCT)).vkCode } as u16);
        let ask = match key {
            VK_VOLUME_MUTE => Some(Ask::Toggle),
            VK_VOLUME_UP => Some(Ask::Step(true)),
            VK_VOLUME_DOWN => Some(Ask::Step(false)),
            _ => None,
        };
        if let Some(ask) = ask {
            if let (WM_KEYDOWN | WM_SYSKEYDOWN, Ok(to)) = (message.0 as u32, TO.lock())
                && let Some(to) = &*to
            {
                let _ = to.send(ask);
            }
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}
