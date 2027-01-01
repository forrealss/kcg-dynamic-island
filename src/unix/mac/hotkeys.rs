//! Pintasan yang berlaku di semua aplikasi, lewat Carbon. Masih satu-satunya cara yang tidak butuh izin apa pun.
use super::{keymap, sys, view};
use crate::win::{keys::VIRTUAL_KEY, window::Input};
use std::{cell::RefCell, ffi::c_void, ptr::null_mut};

#[repr(C)]
struct Kind {
    class: u32,
    event: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Key {
    owner: u32,
    id: u32,
}
type Heard = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetEventDispatcherTarget() -> *mut c_void;
    fn InstallEventHandler(target: *mut c_void, heard: Heard, count: usize, kinds: *const Kind, data: *mut c_void, made: *mut *mut c_void) -> i32;
    fn RegisterEventHotKey(code: u32, held: u32, id: Key, target: *mut c_void, options: u32, made: *mut *mut c_void) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    fn GetEventParameter(event: *mut c_void, name: u32, kind: u32, actual: *mut u32, size: usize, filled: *mut usize, to: *mut c_void) -> i32;
}
const OWNER: u32 = u32::from_be_bytes(*b"Hanz");

thread_local! {
    /// Nomor pintasannya dan tanda dari Carbon; None sebelum pendengarnya dipasang.
    static BOUND: RefCell<Option<Vec<(i32, *mut c_void)>>> = const { RefCell::new(None) };
}

extern "C" fn heard(_next: *mut c_void, event: *mut c_void, _data: *mut c_void) -> i32 {
    let mut key = Key::default();
    let (name, kind) = (u32::from_be_bytes(*b"----"), u32::from_be_bytes(*b"hkid"));
    let ok = unsafe { GetEventParameter(event, name, kind, null_mut(), size_of::<Key>(), null_mut(), (&raw mut key).cast()) } == 0;
    if ok && key.owner == OWNER {
        view::hear(Input::Hotkey(key.id as i32));
    }
    0
}

/// Tombol pengubah menurut Carbon, dari angka Windows: 1 Alt, 2 Ctrl, 4 Shift, 8 tombol Windows.
fn modifiers(held: u32) -> u32 {
    // Saat direkam, Command juga terhitung sebagai Ctrl (lihat `keymap::flags`), jadi keduanya bersama berarti Command saja.
    let held = if held & 10 == 10 { held & !2 } else { held };
    [(1, 1 << 11), (2, 1 << 12), (4, 1 << 9), (8, 1 << 8)].iter().filter(|m| held & m.0 != 0).fold(0, |all, m| all | m.1)
}

/// Salah bila tombolnya tidak ada atau sudah dipakai.
pub fn bind(id: i32, held: u32, key: u16) -> bool {
    let (Some(_), Some(code)) = (sys::main(), keymap::code(VIRTUAL_KEY(key))) else { return false };
    BOUND.with_borrow_mut(|b| unsafe {
        let target = GetEventDispatcherTarget();
        if b.is_none() {
            // Golongan "keyb", kejadian 5: pintasannya ditekan.
            let kind = Kind { class: u32::from_be_bytes(*b"keyb"), event: 5 };
            if InstallEventHandler(target, heard, 1, &kind, null_mut(), null_mut()) != 0 {
                return false;
            }
        }
        let mut made = null_mut();
        let ok = RegisterEventHotKey(u32::from(code), modifiers(held), Key { owner: OWNER, id: id as u32 }, target, 0, &mut made) == 0 && !made.is_null();
        let all = b.get_or_insert_default();
        if ok {
            all.push((id, made));
        }
        ok
    })
}
pub fn free(id: i32) {
    BOUND.with_borrow_mut(|b| {
        if let Some(all) = b {
            for (_, key) in all.extract_if(.., |k| k.0 == id) {
                unsafe { UnregisterEventHotKey(key) };
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tombol_pengubah() {
        assert_eq!((modifiers(1 | 2), modifiers(4 | 8)), (0x1800, 0x300), "Option dan Control; Shift dan Command");
        assert_eq!(modifiers(2 | 4 | 8), 0x300, "Command yang direkam juga membawa Ctrl");
        assert!(!bind(1, 1, 0x41), "di tes tidak ada yang didaftarkan");
    }
}
