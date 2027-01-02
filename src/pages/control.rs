//! Pusat Kontrol: modul yang bisa diurutkan, dan menu daya.
use crate::{
    Act, Daya,
    app::App,
    geom::{Rect, rect},
    parts::links::Links,
    gfx::Txt,
    lang::{f, t as tr},
    pages::volume_icon,
    settings::{ControlModule, ControlSize},
    theme::DEEP_RED,
    ui::Ui,
    win::{radio::Change, wording},
};

const GAP: f32 = 8.0;

/// Jumlah kolom, lebar ubin, dan jarak tepinya: enam kolom di notch, empat di panel samping.
fn grid(a: &App) -> (usize, f32, f32) {
    if a.wide > 600.0 { (6, 100.0, 30.0) } else { (4, (a.wide - 32.0 - 3.0 * GAP) / 4.0, 16.0) }
}

pub fn module_name(m: ControlModule) -> &'static str {
    use ControlModule::*;
    match m {
        Wifi => "Wi-Fi",
        Bluetooth => "Bluetooth",
        Hotspot => "Hotspot",
        Airplane => "Mode pesawat",
        Mute => "Senyap",
        Quiet => "Mode tenang",
        DarkMode => "Mode gelap",
        Lock => "Kunci",
        Capture => "Tangkap layar",
        Power => "Daya",
        Display => "Kecerahan layar",
        Sound => "Volume",
        Music => "Musik",
        Cast => "Cast",
        Project => "Proyeksi",
        NightLight => "Cahaya malam",
    }
}

fn units(m: ControlModule, columns: usize) -> usize {
    match m {
        ControlModule::Wifi | ControlModule::Bluetooth => 2,
        ControlModule::Display | ControlModule::Sound => if columns == 6 { 3 } else { columns },
        ControlModule::Music => 4,
        _ => 1,
    }
}
fn tall(a: &App) -> f32 {
    match a.set.control_size {
        ControlSize::Small => 54.0,
        ControlSize::Medium => 64.0,
        ControlSize::Large => 76.0,
    }
}

/// Pilihan pengguna, tanpa yang tidak ada artinya di sistem ini.
fn modules(a: &App) -> Vec<ControlModule> {
    a.set.control_modules.iter().copied().filter(|m| !wording::skips(module_name(*m))).collect()
}
/// Letak tiap modul: kolom, baris, dan lebarnya dalam satuan ubin. Yang tidak muat turun ke baris berikutnya.
fn flow(modules: &[ControlModule], columns: usize) -> (Vec<(ControlModule, usize, usize, usize)>, usize) {
    let (mut all, mut column, mut row) = (vec![], 0, 0);
    for (i, m) in modules.iter().enumerate() {
        let mut n = units(*m, columns);
        if column + n > columns {
            (column, row) = (0, row + 1);
        }
        // Di notch, musik mengalah satu ubin bila dengan begitu semua ubin kecil sesudahnya tetap sebaris.
        let small = modules[i + 1..].iter().take_while(|m| units(**m, columns) == 1).count();
        if *m == ControlModule::Music && columns == 6 && column + n + small == columns + 1 && small > 0 {
            n -= 1;
        }
        all.push((*m, column, row, n));
        column += n;
    }
    (all, row + 1)
}

/// Daftar yang sedang menggantikan ubinnya.
fn list(a: &App) -> Option<&Links> {
    a.part::<Links>().filter(|l| l.shown.is_some())
}

pub fn height(a: &App) -> f32 {
    if a.power_menu {
        return 190.0;
    }
    if let Some(tall) = list(a).and_then(|l| l.tall()) {
        return 50.0 + 4.0 + tall + 10.0;
    }
    let rows = flow(&modules(a), grid(a).0).1;
    50.0 + 4.0 + (rows as f32 * (tall(a) + GAP)).max(60.0) + 10.0
}

pub fn paint(a: &App, ui: &mut Ui, r: Rect) {
    if a.power_menu {
        return power(a, ui, r);
    }
    let (columns, unit, side) = grid(a);
    if let Some(l) = list(a) {
        return l.paint_list(a, ui, r, side);
    }
    if modules(a).is_empty() {
        return ui.text(&tr("Semua modul disembunyikan. Pilih yang ingin ditampilkan di Pengaturan, bagian Pusat Kontrol."), rect(side, r.y + 4.0, r.w - 2.0 * side, 60.0), ui.dim(13.0).wrap().top());
    }
    // Ubinnya memakai kepekatan pilihan pengguna.
    let soft = ui.th.soft;
    ui.th.soft = soft.fade(a.set.control_opacity as f32 / 100.0);
    let h = tall(a);
    for (m, column, row, n) in flow(&modules(a), columns).0 {
        let c = rect(side + column as f32 * (unit + GAP), r.y + 4.0 + row as f32 * (h + GAP), n as f32 * (unit + GAP) - GAP, h);
        module(a, ui, m, c);
    }
    ui.th.soft = soft;
}

/// Keterangan ubin saat ditunjuk.
fn about(m: ControlModule) -> &'static str {
    use ControlModule::*;
    match m {
        Hotspot => "Membagikan internet komputer ini",
        Airplane => "Mematikan Wi-Fi dan Bluetooth sekaligus",
        Quiet => "Mematikan peringatan dan suara dari KCG Notch",
        DarkMode => "Tema gelap untuk Windows dan aplikasi",
        Lock => "Mengunci Windows",
        Capture => "Pilih area, jendela, atau seluruh layar",
        Power => "Tidur, mulai ulang, atau matikan",
        Cast => "Menampilkan layar ini di perangkat lain",
        Project => "Memilih tampilan saat memakai monitor kedua",
        NightLight => "Night light: warna layar lebih hangat dan nyaman di mata",
        _ => "",
    }
}

/// Ukuran ikon, ukuran huruf, jarak di antaranya, dan lebar namanya untuk ubin sebesar pilihan pengguna.
fn face(a: &App) -> [f32; 4] {
    let (size, text, gap) = match a.set.control_size {
        ControlSize::Small => (18.0, 12.0, 5.0),
        ControlSize::Medium => (18.0, 12.0, 7.0),
        ControlSize::Large => (21.0, 13.0, 7.0),
    };
    [size, text, gap, grid(a).1 - 8.0]
}
/// Ubin yang mengubah radio ini.
pub fn turned_by(c: Change) -> ControlModule {
    match c {
        Change::Wifi(_) => ControlModule::Wifi,
        Change::Bluetooth(_) => ControlModule::Bluetooth,
        Change::Airplane { .. } => ControlModule::Airplane,
        Change::Hotspot(_) => ControlModule::Hotspot,
        Change::Night(_) => ControlModule::NightLight,
    }
}

fn module(a: &App, ui: &mut Ui, m: ControlModule, r: Rect) {
    use ControlModule::*;
    let flying = (a.wifi.is_some() || a.bluetooth.is_some()).then_some(a.wifi != Some(true) && a.bluetooth != Some(true));
    let missing = match m {
        Wifi => a.wifi.is_none(),
        Bluetooth => a.bluetooth.is_none(),
        Hotspot => a.hotspot.is_none(),
        Airplane => flying.is_none(),
        Mute => a.volume.is_none(),
        NightLight => a.night.is_none(),
        _ => false,
    };
    let about = if missing { "Tidak tersedia di perangkat ini sekarang" } else { about(m) };
    if !about.is_empty() {
        ui.tip(r, tr(about), false);
    }
    // Selama perangkatnya sedang diubah, ubinnya redup.
    let alpha = ui.g.alpha.get();
    if a.turning.contains(&m) {
        ui.g.alpha.set(alpha * 0.6);
    }
    let (name, none, face) = (&tr(module_name(m)), tr("Tidak tersambung"), face(a));
    let mut tile = |icon, on: Option<bool>, act| {
        let lit = (on == Some(true)).then_some(ui.th.accent);
        ui.tile(r, icon, name, lit, act, !missing, face);
    };
    match m {
        Wifi => wide(ui, r, "\u{E701}", name, a.wifi, if a.network.is_empty() { &none } else { &a.network }, Act::Wifi(a.wifi != Some(true)), "wifi"),
        Bluetooth => wide(ui, r, "\u{E702}", name, a.bluetooth, &tr("Aktif"), Act::Bluetooth(a.bluetooth != Some(true)), "bluetooth"),
        Hotspot => tile("\u{E88A}", a.hotspot, Act::Hotspot(a.hotspot != Some(true))),
        Airplane => tile("\u{E709}", flying, Act::Airplane(flying != Some(true))),
        Mute => tile("\u{E74F}", Some(a.muted), Act::Mute),
        Quiet => tile("\u{E708}", Some(a.set.quiet_mode), Act::Quiet(!a.set.quiet_mode)),
        DarkMode => tile("\u{E793}", Some(!a.light), Act::Light(!a.light)),
        Lock => tile("\u{E72E}", None, Act::Power(Daya::Lock)),
        Capture => tile("\u{E722}", None, Act::Part("tangkap", "pilih", 0)),
        Power => tile("\u{E7E8}", None, Act::PowerMenu(true)),
        Cast => tile("\u{EC15}", None, Act::WinKey(0x4B)),
        Project => tile("\u{EBC6}", None, Act::Part("daftar", "proyeksi-pilih", 0)),
        NightLight => tile("\u{F08C}", a.night, Act::Night(a.night != Some(true))),
        Display => slider(ui, r, "\u{E706}", a.brightness.map(|b| b as f32 / 100.0), Act::Brightness, Act::Open("ms-settings:display"), None),
        Sound => slider(ui, r, if a.muted { "\u{E74F}" } else { volume_icon(a.volume.unwrap_or(0.0)) }, a.volume, Act::Volume, Act::Part("daftar", "suara-pilih", 0), Some(a.muted)),
        Music => music(a, ui, r),
    }
    ui.g.alpha.set(alpha);
}

fn music(a: &App, ui: &mut Ui, mut c: Rect) {
    ui.card(c);
    let side = c.h - 20.0;
    match &a.cover {
        Some((pic, _)) => {
            ui.g.picture(pic, rect(c.x + 10.0, c.y + 10.0, side, side), 8.0);
            c.cut_left(side + 22.0);
        }
        None => {
            ui.glyph("\u{E8D6}", rect(c.x + 16.0, c.y, 19.0, c.h), 19.0, ui.th.fg);
            c.cut_left(49.0);
        }
    }
    let Some(t) = &a.track else { return ui.text(&tr("Tidak ada lagu"), rect(c.x, c.y, c.w - 6.0, c.h), ui.strong(13.5)) };
    c.cut_right(8.0);
    let (icon, tip) = if t.playing { ("\u{E769}", "Jeda") } else { ("\u{E768}", "Putar") };
    for (icon, tip, act, on) in [("\u{E893}", "Lagu berikutnya", Act::Next, t.can_next), (icon, tip, Act::Toggle, true), ("\u{E892}", "Lagu sebelumnya", Act::Previous, t.can_previous)] {
        let b = c.cut_right(34.0).center(34.0, 30.0);
        ui.icon_button(b, icon, 15.0, ui.th.fg, &tr(tip), act, on);
    }
    let (w, both) = (c.w - 6.0, !t.artist.is_empty());
    let top = c.cy() - if both { 17.0 } else { 9.0 };
    ui.text(&t.title, rect(c.x, top, w, 18.0), ui.strong(13.5));
    if both {
        ui.text(&t.artist, rect(c.x, top + 18.0, w, 16.0), ui.dim(12.0));
    }
}

fn wide(ui: &mut Ui, r: Rect, icon: &str, name: &str, state: Option<bool>, detail: &str, act: Act, more: &'static str) {
    let (on, share) = (state == Some(true), if state.is_none() { 0.35 } else { 1.0 });
    let down = state.is_some() && ui.pressed.as_ref() == Some(&act) && ui.over(r);
    let share = if down { 0.7 } else { share };
    ui.g.fill(r, 10.0, if on { ui.th.accent } else { ui.th.soft }.fade(share));
    let plain = if on { ui.th.on_accent } else { ui.th.fg };
    let c = plain.fade(share);
    if state.is_some() {
        if ui.over(r) {
            ui.g.fill(r, 10.0, ui.th.hover);
        }
        ui.hit(r, act);
    }
    let size = if r.h > 70.0 { 22.0 } else { 19.0 };
    ui.glyph(icon, rect(r.x + 16.0, r.y, size, r.h), size, c);
    ui.icon_button(rect(r.right() - 38.0, r.cy() - 15.0, 34.0, 30.0), "\u{E76C}", 11.0, plain, &f("Pilih {0}", &[&name]), Act::Part("daftar", more, 0), true);
    let text = rect(r.x + size + 28.0, r.y, r.w - size - 66.0, r.h);
    ui.text(name, rect(text.x, r.cy() - 17.0, text.w, 18.0), Txt::new(13.5, c).bold());
    let status = match state {
        None => tr("Tidak tersedia"),
        Some(false) => tr("Mati"),
        _ => detail.to_owned(),
    };
    ui.text(&status, rect(text.x, r.cy() + 1.0, text.w, 16.0), Txt::new(12.0, c.fade(0.8)));
}

/// `muted` untuk volume: di sebelah angkanya ada tombol senyap.
fn slider(ui: &mut Ui, r: Rect, icon: &str, value: Option<f32>, act: Act, click: Act, muted: Option<bool>) {
    ui.card(r);
    let button = |x: f32| rect(x, r.cy() - 15.0, 34.0, 30.0);
    ui.icon_button(button(r.x + 6.0), icon, 15.0, ui.th.fg, &tr(if muted.is_some() { "Pilih perangkat suara" } else { "Kecerahan layar" }), click, true);
    let mut right = r.right();
    if let Some(muted) = muted {
        ui.icon_button(button(right - 38.0), if muted { "\u{E995}" } else { "\u{E74F}" }, 15.0, ui.th.fg, &tr(if muted { "Bunyikan" } else { "Senyapkan" }), Act::Mute, true);
        right -= 30.0;
    }
    ui.slider(rect(r.x + 44.0, r.cy() - 11.0, right - 62.0 - r.x - 44.0, 22.0), value.unwrap_or(0.0), act, value.is_some());
    if let Some(v) = value {
        ui.text(&format!("{:.0}%", v * 100.0), rect(right - 54.0, r.y, 40.0, r.h), ui.plain(13.0).right().digits());
    }
}

fn power(a: &App, ui: &mut Ui, r: Rect) {
    let side = grid(a).2;
    let top = r.y + 4.0 + (r.h - 4.0 - 110.0) / 2.0;
    ui.icon_button(rect(side - 8.0, top, 34.0, 30.0), "\u{E72B}", 15.0, ui.th.fg, &tr("Kembali"), Act::PowerMenu(false), true);
    ui.text(&tr("Daya"), rect(side + 30.0, top, 200.0, 30.0), ui.strong(15.0));
    let wide = (r.w - 2.0 * side) / 5.0;
    for (i, (icon, name, what)) in
        [("\u{E72E}", "Kunci", Daya::Lock), ("\u{E708}", "Tidur", Daya::Sleep), ("\u{F3B1}", "Keluar akun", Daya::SignOut), ("\u{E777}", "Mulai ulang", Daya::Restart), ("\u{E7E8}", "Matikan", Daya::ShutDown)].into_iter().enumerate()
    {
        let armed = a.armed.is_some_and(|x| x.0 == what);
        let c = rect(side + i as f32 * wide, top + 42.0, wide - GAP, 68.0);
        ui.tile(c, icon, &tr(if armed { "Klik lagi" } else { name }), armed.then_some(DEEP_RED), Act::Power(what), true, face(a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn susunan_bawaan_mengisi_baris_penuh() {
        let (all, rows) = flow(ControlModule::ALL, 6);
        assert!(all.iter().all(|(_, c, _, n)| c + n <= 6));
        assert_eq!(rows, 4);
        assert_eq!(flow(&[ControlModule::Music, ControlModule::Sound], 6).0[1], (ControlModule::Sound, 0, 1, 3));
        // Tanpa cahaya malam, susunannya sama dengan versi C#; di panel samping musiknya selalu selebar panelnya.
        use ControlModule::{Cast, Music, NightLight, Project, Sound};
        let wide = |modules: &[ControlModule], columns| flow(modules, columns).0.iter().find(|m| m.0 == Music).map(|m| (m.1, m.2, m.3)).unwrap();
        assert_eq!([wide(&[Music, Cast, Project], 6), wide(&[Music, Cast, Project, NightLight], 6)], [(0, 0, 4), (0, 0, 3)]);
        assert_eq!([wide(&[Sound, Music, Cast, Project, NightLight], 6), wide(&[Music, NightLight], 4)], [(0, 1, 3), (0, 0, 4)]);
    }
}
