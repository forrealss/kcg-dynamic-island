//! Tombol volume di papan ketik, supaya indikatornya milik KCG Notch. Hanya bila desktopnya belum memakainya sendiri: GNOME, KDE, dan
//! kebanyakan desktop sudah, sedangkan pengelola jendela sederhana seperti i3 belum.
use super::{
    audio::Ask,
    keymap::Keymap,
    x11::{Server, on_wayland, side},
};
use crate::win::keys::*;
use std::{sync::mpsc::Sender, thread::spawn};
use x11rb::{
    COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT,
    connection::Connection as _,
    protocol::{Event, xproto::*},
};

/// Jendela yang dipakai untuk membangunkan thread-nya saat berhenti; None bila tombolnya tidak dipegang.
pub struct VolumeKeys(Option<u32>);
impl VolumeKeys {
    pub fn take(audio: Sender<Ask>) -> VolumeKeys {
        VolumeKeys(grab(audio))
    }
}
impl Drop for VolumeKeys {
    fn drop(&mut self) {
        if let Some((window, x)) = self.0.zip(side()) {
            let _ = x.conn.send_event(false, window, EventMask::NO_EVENT, ClientMessageEvent::new(32, window, x.atom("KCGNOTCH_PERINTAH"), [0u32; 5]));
            let _ = x.conn.flush();
        }
    }
}
fn grab(audio: Sender<Ask>) -> Option<u32> {
    if cfg!(test) || on_wayland() {
        return None;
    }
    let x = Server::open()?;
    let map = Keymap::read(&x);
    let codes: Vec<(u8, VIRTUAL_KEY)> = [VK_VOLUME_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE].iter().flat_map(|k| map.codes(*k).into_iter().map(|c| (c, *k))).collect();
    if codes.is_empty() {
        return None;
    }
    // Ditolak bila sudah dipegang program lain; yang telanjur didapat terlepas bersama sambungannya.
    for (code, _) in &codes {
        x.conn.grab_key(false, x.root, ModMask::ANY, *code, GrabMode::ASYNC, GrabMode::ASYNC).ok()?.check().ok()?;
    }
    let window = x.conn.generate_id().ok()?;
    x.conn.create_window(COPY_DEPTH_FROM_PARENT, window, x.root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, COPY_FROM_PARENT, &CreateWindowAux::new()).ok()?.check().ok()?;
    spawn(move || {
        while let Ok(e) = x.conn.wait_for_event() {
            let key = match e {
                Event::KeyPress(e) => codes.iter().find(|c| c.0 == e.detail).map(|c| c.1),
                Event::ClientMessage(_) => return,
                _ => None,
            };
            let ask = match key {
                Some(VK_VOLUME_MUTE) => Ask::Toggle,
                Some(k) => Ask::Step(k == VK_VOLUME_UP),
                None => continue,
            };
            if audio.send(ask).is_err() {
                return;
            }
        }
    });
    Some(window)
}
