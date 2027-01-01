//! Memutar berkas suara, misalnya azan milik pengguna.
use std::time::Instant;
use windows::{
    Foundation::Uri,
    Media::{
        Core::MediaSource,
        Playback::{MediaPlaybackState, MediaPlayer},
    },
    core::{HSTRING, Result},
};

pub struct Sound {
    player: MediaPlayer,
    start: Instant,
    /// Batas lama dalam detik; dua detik terakhirnya dikecilkan supaya tidak terpotong tiba-tiba.
    most: Option<f64>,
    volume: f64,
}

impl Sound {
    pub fn play(path: &str, volume: f64, most: Option<f64>) -> Option<Sound> {
        let open = || -> Result<MediaPlayer> {
            let p = MediaPlayer::new()?;
            // Tidak ikut tampil sebagai lagu di kontrol media Windows.
            p.CommandManager()?.SetIsEnabled(false)?;
            p.SetVolume(volume)?;
            p.SetSource(&MediaSource::CreateFromUri(&Uri::CreateUri(&HSTRING::from(format!("file:///{}", path.replace('\\', "/"))))?)?)?;
            p.Play()?;
            Ok(p)
        };
        Some(Sound { player: open().ok()?, start: Instant::now(), most, volume })
    }
    /// Sudah selesai; juga mengecilkan suaranya menjelang batasnya.
    pub fn over(&self) -> bool {
        let played = self.start.elapsed().as_secs_f64();
        let session = self.player.PlaybackSession();
        let state = session.as_ref().ok().and_then(|s| s.PlaybackState().ok());
        let ended = session.and_then(|s| Ok((s.Position()?.duration, s.NaturalDuration()?.duration))).is_ok_and(|(p, d): (i64, i64)| d > 0 && p >= d);
        if let Some(left) = self.most.map(|m| m - played) {
            if left <= 0.0 {
                return true;
            }
            if left < 2.0 {
                let _ = self.player.SetVolume(self.volume * left / 2.0);
            }
        }
        ended || played > 3.0 && matches!(state, Some(MediaPlaybackState::None | MediaPlaybackState::Paused))
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = self.player.Pause();
        let _ = self.player.Close();
    }
}
