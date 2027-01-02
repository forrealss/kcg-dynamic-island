//! Pintasan keyboard yang berlaku di semua aplikasi, beserta perekamnya di Pengaturan.
use super::{Call, Part};
use crate::{
    Act, Page,
    app::{App, Hud},
    core::keycombo::{ALT, CTRL, Combo, SHIFT, WIN},
    geom::{Rect, rect},
    lang::{f, t},
    options::{Editor, Paper, Rows, SWITCH, TALL, recording, word},
    settings::{Hotkey, HotkeyAction, Settings},
    win::{shell, window},
};
use crate::win::keys::*;

pub fn name(action: HotkeyAction) -> &'static str {
    match action {
        HotkeyAction::PinNotch => "Sematkan notch",
        HotkeyAction::AskAi => "Tanya AI",
        HotkeyAction::Capture => "Tangkap layar",
        HotkeyAction::CaptureFull => "Tangkap seluruh layar",
        HotkeyAction::CaptureArea => "Tangkap area",
        HotkeyAction::Search => "Cari",
        HotkeyAction::ControlCenter => "Pusat Kontrol",
        HotkeyAction::Launcher => "Peluncur aplikasi",
        HotkeyAction::Shelf => "Rak dan clipboard",
        HotkeyAction::PowerMenu => "Menu daya",
        HotkeyAction::Prompter => "Mulai atau jeda prompter",
        HotkeyAction::ReadText => "Salin teks dari layar",
        HotkeyAction::Translate => "Terjemahan",
        HotkeyAction::Today => "Hari ini",
        HotkeyAction::LyricsLock => "Kunci atau buka lirik melayang",
        HotkeyAction::LockScreen => "Kunci Windows",
    }
}
/// Kombinasi yang berlaku; None bila belum diisi, tidak aman dipakai, atau dimatikan.
pub fn combo(k: &Hotkey) -> Option<Combo> {
    Combo::parse(&k.keys).filter(|c| k.enabled && c.usable())
}

/// Nama baris untuk tiap tindakan, menurut urutannya.
const LINES: [&str; 16] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15"];

#[derive(Default)]
pub struct Hotkeys {
    started: bool,
    applied: Vec<Hotkey>,
    /// Windows menolak karena kombinasinya sudah dipakai aplikasi lain.
    taken: Vec<HotkeyAction>,
    /// Yang sedang direkam, dan apakah kombinasi terakhirnya belum bisa dipakai.
    recording: Option<(HotkeyAction, bool)>,
}

impl Hotkeys {
    /// Mendaftarkan pintasannya. Selama merekam semuanya dilepas, supaya kombinasi yang sama bisa ditekan di Pengaturan.
    fn apply(&mut self, a: &App) {
        let wanted = if self.recording.is_some() { vec![] } else { a.set.hotkeys.clone() };
        if wanted == self.applied {
            return;
        }
        for old in &self.applied {
            window::free_key(a.hwnd(), old.action as i32);
        }
        self.applied = wanted;
        if self.recording.is_none() {
            self.taken = self.applied.iter().filter(|k| combo(k).is_some_and(|c| !window::bind_key(a.hwnd(), k.action as i32, c.held, c.key))).map(|k| k.action).collect();
        }
    }
    fn pressed(&mut self, a: &mut App, action: HotkeyAction, now: f64) {
        match action {
            HotkeyAction::PinNotch => a.act(Act::Pin),
            HotkeyAction::Capture | HotkeyAction::CaptureArea => a.order(("tangkap", "daerah", 0)),
            HotkeyAction::CaptureFull => a.order(("tangkap", "penuh", 0)),
            HotkeyAction::ReadText => a.order(("tangkap", "teks", 0)),
            HotkeyAction::Translate => toggle(a, Page::Translate, now),
            HotkeyAction::Today => toggle(a, Page::Today, now),
            HotkeyAction::AskAi => toggle(a, Page::Chat, now),
            HotkeyAction::ControlCenter => toggle(a, Page::Control, now),
            HotkeyAction::Shelf => toggle(a, Page::Shelf, now),
            HotkeyAction::PowerMenu => {
                toggle(a, Page::Control, now);
                if a.is_open(Page::Control) {
                    a.act(Act::PowerMenu(true));
                }
            }
            HotkeyAction::Search | HotkeyAction::Launcher => a.toggle_spotlight(),
            HotkeyAction::LockScreen => shell::lock(),
            HotkeyAction::Prompter => a.order(("prompter", "pintasan", 0)),
            HotkeyAction::LyricsLock => {
                if a.set.floating_lyrics {
                    a.order(("lirik", "ganti-kunci", 0));
                    let text = if a.set.floating_lyrics_locked { "Lirik dikunci" } else { "Kunci lirik dibuka" };
                    a.show_hud(Hud::text("\u{E72E}", t(text)), now);
                }
            }
        }
    }
    fn save(&mut self, a: &mut App, action: HotkeyAction, change: impl FnOnce(&mut Hotkey)) {
        a.change(|s| {
            if let Some(k) = s.hotkeys.iter_mut().find(|k| k.action == action) {
                change(k);
            }
        });
        self.apply(a);
        a.repaint_options();
    }
    fn stop(&mut self, a: &mut App) {
        self.recording = None;
        recording(false);
        self.apply(a);
        a.repaint_options();
    }
    /// Tombol yang ditekan selama merekam.
    fn record(&mut self, a: &mut App, key: u16, held: u32) {
        let Some((action, _)) = self.recording else { return };
        match VIRTUAL_KEY(key) {
            VK_CONTROL | VK_SHIFT | VK_MENU | VK_LCONTROL | VK_RCONTROL | VK_LSHIFT | VK_RSHIFT | VK_LMENU | VK_RMENU | VK_LWIN | VK_RWIN => {}
            VK_ESCAPE => self.stop(a),
            VK_BACK if held == 0 => {
                self.stop(a);
                self.save(a, action, |k| (k.keys, k.enabled) = (String::new(), false));
            }
            _ => {
                let combo = Combo { held, key };
                if !combo.usable() {
                    self.recording = Some((action, true));
                    return a.repaint_options();
                }
                self.stop(a);
                self.save(a, action, |k| (k.keys, k.enabled) = (combo.text(), true));
            }
        }
    }
    /// Tulisan di tombolnya.
    fn label(&self, k: &Hotkey) -> String {
        match self.recording {
            Some((action, bad)) if action == k.action => t(if bad { "Sertakan Ctrl, Alt, atau Win" } else { "Tekan kombinasinya" }),
            _ => Combo::parse(&k.keys).map_or_else(|| t("Belum diatur"), |c| c.shown()),
        }
    }
}

/// Menekan pintasan yang sama lagi menutup notch.
fn toggle(a: &mut App, page: Page, now: f64) {
    if a.is_open(page) && a.alert.is_none() { a.leave_notch() } else { a.open_page(page, now) }
}

impl App {
    /// Meneruskan tombol ke perekam pintasan; salah bila tidak sedang merekam.
    pub fn record_key(&mut self, key: u16) -> bool {
        if self.part::<Hotkeys>().is_none_or(|h| h.recording.is_none()) {
            return false;
        }
        let held = [(VK_MENU, ALT), (VK_CONTROL, CTRL), (VK_SHIFT, SHIFT), (VK_LWIN, WIN), (VK_RWIN, WIN)].into_iter().filter(|k| window::held(k.0)).fold(0, |all, k| all | k.1);
        self.with::<Hotkeys>(|h, a| h.record(a, key, held));
        true
    }
    /// Berhenti merekam, misalnya karena jendelanya ditinggalkan.
    pub fn stop_recording(&mut self) {
        if self.part::<Hotkeys>().is_some_and(|h| h.recording.is_some()) {
            self.with::<Hotkeys>(|h, a| h.stop(a));
        }
    }
}

impl Part for Hotkeys {
    fn name(&self) -> &'static str {
        "pintasan"
    }
    fn act(&mut self, a: &mut App, what: &str, n: i64, now: f64) {
        let Some(action) = HotkeyAction::ALL.get(n as usize).copied() else { return };
        match what {
            "tekan" => self.pressed(a, action, now),
            "rekam" => {
                self.recording = Some((action, false));
                recording(true);
                self.apply(a);
                a.repaint_options();
            }
            "nyala" => self.save(a, action, |k| k.enabled = !k.enabled),
            "bawaan" => {
                a.change(|s| s.hotkeys = Hotkey::defaults());
                self.apply(a);
            }
            _ => {}
        }
    }
    fn settings_changed(&mut self, a: &mut App, _before: &Settings, _now: f64) {
        self.apply(a);
    }
    fn step(&mut self, a: &mut App, _now: f64) {
        if !std::mem::replace(&mut self.started, true) {
            self.apply(a);
        }
    }
    fn quit(&mut self, a: &mut App) {
        for old in self.applied.drain(..) {
            window::free_key(a.hwnd(), old.action as i32);
        }
    }

    fn sections(&self) -> &'static [&'static str] {
        &["Pintasan keyboard"]
    }
    fn rows(&self, a: &App, _section: &str, r: &mut Rows) {
        r.head("Pintasan keyboard");
        r.note("Berlaku di semua aplikasi. Klik kombinasinya lalu tekan tombol yang baru, atau Backspace untuk mengosongkan.");
        let keys = &a.set.hotkeys;
        for k in keys {
            let label = a.gfx().measure(&self.label(k), word(13.0, crate::theme::WHITE).bold(), 1000.0).0.round();
            let wide = (label + 28.0).max(170.0) + 12.0 + SWITCH.0;
            r.item(t(name(k.action)), Editor::Drawn { part: self.name(), what: LINES[k.action as usize], wide, tall: |_, _| SWITCH.1 });
            let twin = keys.iter().find(|o| (o.action as i32) < k.action as i32 && combo(k).is_some() && combo(o) == combo(k));
            if let Some(twin) = twin {
                r.warn(f("Kombinasi ini sudah dipakai untuk {0}.", &[&t(name(twin.action))]));
            } else if self.taken.contains(&k.action) {
                r.warn(t("Kombinasi ini sedang dipakai aplikasi lain, jadi belum berfungsi."));
            }
        }
        r.call("Semua pintasan", "Pulihkan bawaan", ("pintasan", "bawaan", 0));
    }
    fn drawn(&self, a: &App, p: &Paper, what: &str, r: Rect) -> Vec<(Rect, Call)> {
        let Some(k) = what.parse::<usize>().ok().and_then(|n| a.set.hotkeys.iter().find(|k| k.action as usize == n)) else { return vec![] };
        let (n, can) = (k.action as i64, !k.keys.is_empty());
        let (button, switch) = (rect(r.x, r.y + p.px.mid(r.h, TALL), r.w - 12.0 - SWITCH.0, TALL), rect(r.right() - SWITCH.0, r.y, SWITCH.0, SWITCH.1));
        let (record, turn) = (("pintasan", "rekam", n), ("pintasan", "nyala", n));
        p.button(button, &self.label(k), true, false, record);
        p.switch(switch, k.enabled, can, turn);
        let mut spots = vec![(button, record)];
        if can {
            spots.push((switch, turn));
        }
        spots
    }
}

#[cfg(test)]
mod tests {
    use super::{super::{spotlight::Spotlight, trial}, *};

    fn of(a: &App, action: HotkeyAction) -> Hotkey {
        a.set.hotkeys.iter().find(|k| k.action == action).unwrap().clone()
    }

    #[test]
    fn merekam_kombinasi_baru() {
        trial("pintasan-rekam", |a| {
            let shelf = HotkeyAction::Shelf as i64;
            a.order(("pintasan", "rekam", shelf));
            a.with::<Hotkeys>(|h, a| {
                assert!(h.applied.is_empty(), "semua pintasan dilepas selama merekam");
                h.record(a, VK_CONTROL.0, CTRL);
                h.record(a, b'R' as u16, SHIFT);
                assert_eq!(h.recording, Some((HotkeyAction::Shelf, true)), "tanpa Ctrl, Alt, atau Win belum bisa dipakai");
                h.record(a, b'R' as u16, CTRL | SHIFT);
                assert!(h.recording.is_none() && !h.applied.is_empty());
            });
            assert_eq!(of(a, HotkeyAction::Shelf), Hotkey { action: HotkeyAction::Shelf, keys: "Ctrl+Shift+R".into(), enabled: true });
            a.order(("pintasan", "rekam", shelf));
            a.with::<Hotkeys>(|h, a| h.record(a, VK_ESCAPE.0, 0));
            assert_eq!(of(a, HotkeyAction::Shelf).keys, "Ctrl+Shift+R", "Esc membatalkan");
            a.order(("pintasan", "rekam", shelf));
            a.with::<Hotkeys>(|h, a| h.record(a, VK_BACK.0, 0));
            assert!(of(a, HotkeyAction::Shelf).keys.is_empty() && !of(a, HotkeyAction::Shelf).enabled);
            a.order(("pintasan", "bawaan", 0));
            assert_eq!(a.set.hotkeys, Hotkey::defaults());
        });
    }

    #[test]
    fn menekan_lagi_menutup_notch() {
        trial("pintasan-tekan", |a| {
            let press = |a: &mut App, action: HotkeyAction| a.order(("pintasan", "tekan", action as i64));
            for (action, page) in [(HotkeyAction::AskAi, Page::Chat), (HotkeyAction::Shelf, Page::Shelf), (HotkeyAction::Today, Page::Today), (HotkeyAction::Translate, Page::Translate)] {
                press(a, action);
                assert!(a.is_open(page), "{action:?}");
                press(a, action);
                assert!(!a.is_open(page), "{action:?}");
            }
            // Keduanya membuka Spotlight, di jendelanya sendiri.
            for action in [HotkeyAction::Search, HotkeyAction::Launcher] {
                press(a, action);
                assert!(a.part::<Spotlight>().unwrap().is_open() && !a.notch_open(), "{action:?}");
                press(a, action);
                assert!(!a.part::<Spotlight>().unwrap().is_open(), "{action:?}");
            }
            press(a, HotkeyAction::PowerMenu);
            assert!(a.is_open(Page::Control) && a.power_menu);
            press(a, HotkeyAction::LyricsLock);
            assert!(!a.set.floating_lyrics_locked, "tanpa lirik melayang tidak ada yang dikunci");
            a.change(|s| s.floating_lyrics = true);
            press(a, HotkeyAction::LyricsLock);
            assert!(a.set.floating_lyrics_locked);
        });
    }

    #[test]
    fn yang_kembar_diberi_tahu() {
        trial("pintasan-kembar", |a| {
            a.change(|s| s.hotkeys.iter_mut().filter(|k| k.action == HotkeyAction::Shelf).for_each(|k| (k.keys, k.enabled) = ("Ctrl+Alt+N".into(), true)));
            let mut r = Rows(vec![]);
            a.part::<Hotkeys>().unwrap().rows(a, "", &mut r);
            let warned: Vec<&String> = r.0.iter().filter_map(|x| if let crate::options::Row::Warn(text) = x { Some(text) } else { None }).collect();
            assert_eq!(warned, ["Kombinasi ini sudah dipakai untuk Sematkan notch."]);
        });
    }
}
