//! Mengikuti pemutar musik apa pun yang terdaftar di kontrol media Windows.
use crate::{
    core::media::{Track, tone},
    gfx::Picture,
    news::{Link, News},
    theme::Color,
};
use std::{
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    time::Duration,
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::{
        Graphics::Imaging::*,
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
        UI::Shell::SHCreateMemStream,
    },
    core::*,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask {
    Toggle,
    Next,
    Previous,
    Seek(i64),
    Changed,
}

/// Sisi sampul yang disimpan; cukup tajam untuk layar 200 persen.
const COVER: u32 = 272;

pub fn start(link: Link) -> Sender<Ask> {
    let (to, from) = channel::<Ask>();
    let me = to.clone();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let Ok(manager) = Manager::RequestAsync().and_then(|a| a.join()) else { return };
        let poke = |to: &Sender<Ask>| {
            let to = to.clone();
            move || {
                let _ = to.send(Ask::Changed);
            }
        };
        let (a, b) = (poke(&me), poke(&me));
        let _ = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            a();
            Ok(())
        }));
        let _ = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            b();
            Ok(())
        }));
        let mut followed: Option<(Session, [i64; 3])> = None;
        let (mut shown, mut cover_of) = (None::<Track>, String::new());
        let mut wait = Duration::ZERO;
        loop {
            match from.recv_timeout(wait) {
                Ok(Ask::Changed) | Err(RecvTimeoutError::Timeout) => {}
                Ok(ask) => {
                    if let Some((s, _)) = &followed {
                        let _ = run(s, ask);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
            // Satu pergantian lagu memicu banyak peristiwa; cukup dibaca sekali setelah reda.
            std::thread::sleep(Duration::from_millis(60));
            while let Ok(ask) = from.try_recv() {
                if ask != Ask::Changed
                    && let Some((s, _)) = &followed
                {
                    let _ = run(s, ask);
                }
            }
            let now = pick(&manager, followed.as_ref().map(|f| &f.0));
            if now.as_ref() != followed.as_ref().map(|f| &f.0) {
                if let Some((old, t)) = followed.take() {
                    let _ = old.RemoveMediaPropertiesChanged(t[0]);
                    let _ = old.RemovePlaybackInfoChanged(t[1]);
                    let _ = old.RemoveTimelinePropertiesChanged(t[2]);
                }
                followed = now.and_then(|s| {
                    let (a, b, c) = (poke(&me), poke(&me), poke(&me));
                    let t = [
                        s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { a(); Ok(()) })).ok()?,
                        s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { b(); Ok(()) })).ok()?,
                        s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| { c(); Ok(()) })).ok()?,
                    ];
                    Some((s, t))
                });
            }
            let read = followed.as_ref().and_then(|f| read(&f.0).ok());
            let (track, thumb) = read.map_or((None, None), |(t, r)| (Some(t), r));
            // Sebagian pemutar baru mengisi datanya belakangan, jadi yang belum lengkap dibaca lagi.
            let whole = track.as_ref().is_some_and(|t| t.playing && t.length > 0 && !t.artist.is_empty());
            wait = if track.is_none() || whole { Duration::from_secs(3600) } else { Duration::from_millis(3500) };
            let key = track.as_ref().map(Track::key).unwrap_or_default();
            if track != shown {
                link.send(News::Media(track.clone()));
                shown = track;
            }
            if key != cover_of {
                let cover = thumb.and_then(|r| picture(&r).ok());
                // Sampulnya kadang menyusul setelah judulnya; coba lagi sebentar lagi.
                if cover.is_none() && !key.is_empty() && !cover_of.starts_with('?') {
                    cover_of = format!("?{key}");
                    wait = Duration::from_millis(900);
                } else {
                    cover_of = key;
                }
                link.send(News::Cover(cover));
            }
        }
    });
    to
}

fn run(s: &Session, ask: Ask) -> Result<bool> {
    match ask {
        Ask::Toggle => s.TryTogglePlayPauseAsync()?.join(),
        Ask::Next => s.TrySkipNextAsync()?.join(),
        Ask::Previous => s.TrySkipPreviousAsync()?.join(),
        Ask::Seek(ms) => s.TryChangePlaybackPositionAsync(ms * 10_000)?.join(),
        Ask::Changed => Ok(true),
    }
}

/// Tetap pada pemutar yang sama selama bisa. Kalau tidak, menjeda lagu lalu menekan putar bisa mengenai aplikasi lain.
fn pick(manager: &Manager, now: Option<&Session>) -> Option<Session> {
    let all: Vec<Session> = manager.GetSessions().ok()?.into_iter().collect();
    let plays = |s: &&Session| s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).is_ok_and(|p| p == Status::Playing);
    let name = now.and_then(|s| s.SourceAppUserModelId().ok());
    let same = |s: &&Session| name.is_some() && s.SourceAppUserModelId().ok() == name;
    all.iter()
        .find(|s| plays(s) && same(s))
        .or_else(|| all.iter().find(plays))
        .or_else(|| all.iter().find(same))
        .cloned()
        .or_else(|| manager.GetCurrentSession().ok())
}

fn read(s: &Session) -> Result<(Track, Option<IRandomAccessStreamReference>)> {
    let (play, line, info) = (s.GetPlaybackInfo()?, s.GetTimelineProperties()?, s.TryGetMediaPropertiesAsync()?.join()?);
    let clean = |h: Result<HSTRING>| h.map(|h| h.to_string_lossy().trim().to_owned()).unwrap_or_default();
    let title = clean(info.Title());
    if title.is_empty() {
        return Err(Error::empty());
    }
    let artist = clean(info.Artist());
    let (start, end) = (line.StartTime()?.duration, line.EndTime()?.duration);
    let (length, position) = ((end - start) / 10_000, (line.Position()?.duration - start) / 10_000);
    let can = play.Controls()?;
    // Waktu Windows dihitung sejak 1601 dalam satuan 100 nanodetik.
    let updated = line.LastUpdatedTime()?.universal_time / 10_000 - 11_644_473_600_000;
    let now = crate::clock::unix_ms();
    Ok((
        Track {
            app: clean(s.SourceAppUserModelId()),
            artist: if artist.is_empty() { clean(info.AlbumArtist()) } else { artist },
            album: clean(info.AlbumTitle()),
            title,
            playing: play.PlaybackStatus()? == Status::Playing,
            can_seek: can.IsPlaybackPositionEnabled()? && length > 0,
            can_next: can.IsNextEnabled()?,
            can_previous: can.IsPreviousEnabled()?,
            length,
            position,
            // Sebagian pemutar tidak pernah mengisi waktu pembaruannya.
            at: if updated > now - 24 * 3_600_000 && updated <= now + 1000 { updated } else { now },
            rate: play.PlaybackRate().and_then(|r| r.Value()).ok().filter(|r| *r > 0.0).unwrap_or(1.0),
        },
        info.Thumbnail().ok(),
    ))
}

fn picture(from: &IRandomAccessStreamReference) -> Result<(Picture, Color)> {
    let stream = from.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size == 0 || size > 20_000_000 {
        return Err(Error::empty());
    }
    let reader = DataReader::CreateDataReader(&stream)?;
    reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    let (w, h, pixels) = decode(&bytes, COVER)?;
    let color = tone(&pixels);
    Ok((Picture { w, h, pixels, id: crate::clock::unix_ms() as u64 }, color))
}

/// Membaca gambar dan langsung mengecilkannya, supaya sampul besar tidak menetap di memori.
pub fn decode(bytes: &[u8], most: u32) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = SHCreateMemStream(Some(bytes)).ok_or_else(Error::empty)?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 {
            return Err(Error::empty());
        }
        let k = (most as f64 / w.min(h) as f64).min(1.0);
        let (w, h) = (((w as f64 * k).round() as u32).clamp(1, most * 4), ((h as f64 * k).round() as u32).clamp(1, most * 4));
        let small = wic.CreateBitmapScaler()?;
        small.Initialize(&frame, w, h, WICBitmapInterpolationModeFant)?;
        let plain = wic.CreateFormatConverter()?;
        plain.Initialize(&small, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut pixels = vec![0; (w * h * 4) as usize];
        plain.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        Ok((w, h, pixels))
    }
}
