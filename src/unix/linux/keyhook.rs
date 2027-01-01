//! Tombol volume di papan ketik, supaya indikatornya milik HanzDeck.
use super::audio::Ask;
use std::sync::mpsc::Sender;

pub struct VolumeKeys;
impl VolumeKeys {
    pub fn take(_audio: Sender<Ask>) -> VolumeKeys {
        VolumeKeys
    }
}
