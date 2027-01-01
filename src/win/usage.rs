//! Pemakaian disk dan kecepatan internet. Hanya diukur selama ada tampilan yang memintanya.
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        NetworkManagement::IpHelper::{GetBestInterface, GetIfEntry2, MIB_IF_ROW2},
        Storage::FileSystem::GetDiskFreeSpaceExW,
    },
    core::HSTRING,
};

#[derive(Clone, Copy, Default, Debug)]
pub struct Usage {
    /// Terpakai dan seluruhnya pada disk Windows, dalam GB.
    pub disk: Option<(f64, f64)>,
    /// Unduh dan unggah dalam byte per detik.
    pub network: Option<(f64, f64)>,
}

#[derive(Default)]
struct State {
    wanted: Option<Instant>,
    running: bool,
    now: Usage,
}
static STATE: Mutex<State> = Mutex::new(State { wanted: None, running: false, now: Usage { disk: None, network: None } });

/// Pengukurannya berhenti sendiri bila tidak diminta lagi selama ini.
const KEPT: Duration = Duration::from_secs(3);

fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}
/// Dipanggil tampilan yang memperlihatkannya, setiap kali menggambar.
pub fn want() {
    let start = state(|s| {
        s.wanted = Some(Instant::now());
        !cfg!(test) && !std::mem::replace(&mut s.running, true)
    });
    if start {
        std::thread::spawn(measure);
    }
}
pub fn read() -> Usage {
    state(|s| s.now)
}

fn measure() {
    let (mut before, mut turn) = (None, 0u32);
    loop {
        // Ruang disk jarang berubah, jadi cukup dibaca semenit sekali.
        if turn.is_multiple_of(60) {
            let disk = disk();
            state(|s| s.now.disk = disk);
        }
        turn = turn.wrapping_add(1);
        let now = card().map(|(card, down, up)| (card, down, up, Instant::now()));
        let speed = now.zip(before).filter(|(n, b): &(Count, Count)| n.0 == b.0).map(|(n, b)| {
            let seconds = n.3.duration_since(b.3).as_secs_f64().max(0.2);
            (n.1.saturating_sub(b.1) as f64 / seconds, n.2.saturating_sub(b.2) as f64 / seconds)
        });
        before = now;
        let over = state(|s| {
            s.now.network = speed.or(s.now.network.filter(|_| now.is_some()));
            let over = s.wanted.is_none_or(|w| w.elapsed() > KEPT);
            if over {
                (s.running, s.now.network) = (false, None);
            }
            over
        });
        if over {
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Nomor kartu jaringannya, yang sudah diterima dan dikirim, dan kapan dibaca.
type Count = (u32, u64, u64, Instant);

/// Kartu jaringan yang dipakai ke internet; rutenya hanya ditanyakan ke Windows, tidak ada yang dikirim.
fn card() -> Option<(u32, u64, u64)> {
    let mut row = MIB_IF_ROW2::default();
    unsafe {
        (GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut row.InterfaceIndex) == 0).then_some(())?;
        GetIfEntry2(&mut row).ok().ok()?;
    }
    Some((row.InterfaceIndex, row.InOctets, row.OutOctets))
}
fn disk() -> Option<(f64, f64)> {
    let root = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let (mut all, mut free) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(format!("{root}\\")), None, Some(&mut all), Some(&mut free)) }.ok()?;
    Some((all.saturating_sub(free) as f64 / 1e9, all as f64 / 1e9))
}

#[cfg(test)]
pub fn sample() {
    state(|s| s.now = Usage { disk: Some((312.0, 512.0)), network: Some((2_400_000.0, 180_000.0)) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "membaca penghitung jaringan dan ruang disk komputer ini"]
    fn terbaca_di_komputer_ini() {
        let (used, all) = disk().unwrap();
        assert!(used > 0.0 && used < all);
        let first = card().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let again = card().unwrap();
        assert!(again.0 == first.0 && again.1 >= first.1 && again.2 >= first.2);
    }
}
