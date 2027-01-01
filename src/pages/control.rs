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

/// Letak tiap modul: kolom, baris, dan lebarnya dalam satuan ubin. Yang tidak muat turun ke baris berikutnya.
fn flow(modules: &[ControlModule], columns: usize) -> (Vec<(ControlModule, usize, usize, usize)>, usize) {
    let (mut all, mut column, mut row) = (vec![], 0, 0);
    for m in modules {
        let n = units(*m, columns);
        if column + n > columns {
            (column, row) = (0, row + 1);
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
    let rows = flow(&a.set.control_modules, grid(a).0).1;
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
    if a.set.control_modules.is_empty() {
        return ui.text(&tr("Semua modul disembunyikan. Pilih yang ingin ditampilkan di Pengaturan, bagian Pusat Kontrol."), rect(side, r.y + 4.0, r.w - 2.0 * side, 40.0), ui.plain(13.0).wrap().top());
    }
    // Ubinnya memakai kepekatan pilihan pengguna.
    let soft = ui.th.soft;
    ui.th.soft = soft.fade(a.set.control_opacity as f32 / 100.0);
    let h = tall(a);
    for (m, column, row, n) in flow(&a.set.control_modules, columns).0 {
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
        Quiet => "Mematikan peringatan dan suara dari HanzDeck",
        DarkMode => "Tema gelap untuk Windows dan aplikasi",
        Lock => "Mengunci Windows",
        Capture => "Pilih area, jendela, atau seluruh layar",
        Power => "Tidur, mulai ulang, atau matikan",
        Cast => "Menampilkan layar ini di perangkat lain",
        Project => "Memilih tampilan saat memakai monitor kedua",
        _ => "",
    }
}

fn module(a: &App, ui: &mut Ui, m: ControlModule, r: Rect) {
    use ControlModule::*;
    let missing = match m {
        Wifi => a.wifi.is_none(),
        Bluetooth => a.bluetooth.is_none(),
        Hotspot => a.hotspot.is_none(),
        Airplane => a.wifi.is_none() && a.bluetooth.is_none(),
        Mute => a.volume.is_none(),
        _ => false,
    };
    let about = if missing { "Tidak tersedia di perangkat ini sekarang" } else { about(m) };
    if !about.is_empty() {
        ui.tip(r, tr(about), false);
    }
    let (name, none) = (&tr(module_name(m)), tr("Tidak tersambung"));
    let on = ui.th.accent;
    match m {
        Wifi => wide(ui, r, "\u{E701}", name, a.wifi, if a.network.is_empty() { &none } else { &a.network }, Act::Wifi(a.wifi != Some(true)), "wifi"),
        Bluetooth => wide(ui, r, "\u{E702}", name, a.bluetooth, &tr("Aktif"), Act::Bluetooth(a.bluetooth != Some(true)), "bluetooth"),
        Hotspot => ui.tile(r, "\u{E88A}", name, (a.hotspot == Some(true)).then_some(on), Act::Hotspot(a.hotspot != Some(true)), a.hotspot.is_some()),
        Airplane => {
            let none = a.wifi.is_none() && a.bluetooth.is_none();
            let flying = !none && a.wifi != Some(true) && a.bluetooth != Some(true);
            ui.tile(r, "\u{E709}", name, flying.then_some(on), Act::Airplane(!flying), !none);
        }
        Mute => ui.tile(r, "\u{E74F}", name, a.muted.then_some(on), Act::Mute, a.volume.is_some()),
        Quiet => ui.tile(r, "\u{E708}", name, a.set.quiet_mode.then_some(on), Act::Quiet(!a.set.quiet_mode), true),
        DarkMode => ui.tile(r, "\u{E793}", name, (!a.light).then_some(on), Act::Light(!a.light), true),
        Lock => ui.tile(r, "\u{E72E}", name, None, Act::Power(Daya::Lock), true),
        Capture => ui.tile(r, "\u{E722}", name, None, Act::Part("tangkap", "pilih", 0), true),
        Power => ui.tile(r, "\u{E7E8}", name, None, Act::PowerMenu(true), true),
        Cast => ui.tile(r, "\u{EC15}", name, None, Act::WinKey(0x4B), true),
        Project => ui.tile(r, "\u{EBC6}", name, None, Act::Part("daftar", "proyeksi-pilih", 0), true),
        Display => slider(ui, r, "\u{E706}", a.brightness.map(|b| b as f32 / 100.0), Act::Brightness, Act::Open("ms-settings:display"), None),
        Sound => slider(ui, r, if a.muted { "\u{E74F}" } else { volume_icon(a.volume.unwrap_or(0.0)) }, a.volume, Act::Volume, Act::Part("daftar", "suara-pilih", 0), Some(a.muted)),
        Music => music(a, ui, r),
    }
}

fn music(a: &App, ui: &mut Ui, mut c: Rect) {
    ui.card(c);
    let side = c.h - 20.0;
    let cover = c.cut_left(side + 20.0).center(side, side);
    match &a.cover {
        Some((pic, _)) => ui.g.picture(pic, cover, 8.0),
        None => ui.glyph("\u{E8D6}", cover, 19.0, ui.th.fg),
    }
    let Some(t) = &a.track else { return ui.text(&tr("Tidak ada lagu"), c, ui.strong(13.5)) };
    c.cut_right(8.0);
    let (icon, tip) = if t.playing { ("\u{E769}", "Jeda") } else { ("\u{E768}", "Putar") };
    for (icon, tip, act, on) in [("\u{E893}", "Lagu berikutnya", Act::Next, t.can_next), (icon, tip, Act::Toggle, true), ("\u{E892}", "Lagu sebelumnya", Act::Previous, t.can_previous)] {
        let b = c.cut_right(34.0).center(34.0, 30.0);
        ui.icon_button(b, icon, 15.0, ui.th.fg, &tr(tip), act, on);
    }
    ui.text(&t.title, rect(c.x, c.cy() - 19.0, c.w - 8.0, 20.0), ui.strong(13.5));
    ui.text(&t.artist, rect(c.x, c.cy() + 1.0, c.w - 8.0, 17.0), ui.dim(12.0));
}

fn wide(ui: &mut Ui, r: Rect, icon: &str, name: &str, state: Option<bool>, detail: &str, act: Act, more: &'static str) {
    let on = state == Some(true);
    ui.g.fill(r, 10.0, if on { ui.th.accent } else { ui.th.soft.fade(if state.is_none() { 0.5 } else { 1.0 }) });
    let c = if on { ui.th.on_accent } else { ui.th.fg }.fade(if state.is_none() { 0.5 } else { 1.0 });
    if state.is_some() {
        if ui.over(r) {
            ui.g.fill(r, 10.0, ui.th.hover);
        }
        ui.hit(r, act);
    }
    ui.glyph(icon, rect(r.x + 14.0, r.y, 24.0, r.h), 19.0, c);
    ui.icon_button(rect(r.right() - 38.0, r.cy() - 17.0, 34.0, 34.0), "\u{E76C}", 11.0, c, &f("Pilih {0}", &[&name]), Act::Part("daftar", more, 0), true);
    let text = rect(r.x + 50.0, r.y, r.w - 88.0, r.h);
    ui.text(name, rect(text.x, r.cy() - 19.0, text.w, 20.0), Txt::new(13.5, c).bold());
    let status = match state {
        None => tr("Tidak tersedia"),
        Some(false) => tr("Mati"),
        _ => detail.to_owned(),
    };
    ui.text(&status, rect(text.x, r.cy() + 1.0, text.w, 17.0), Txt::new(12.0, c.fade(0.8)));
}

/// `muted` untuk volume: di sebelah angkanya ada tombol senyap.
fn slider(ui: &mut Ui, mut r: Rect, icon: &str, value: Option<f32>, act: Act, click: Act, muted: Option<bool>) {
    ui.card(r);
    r.cut_left(6.0);
    let b = r.cut_left(38.0).center(34.0, 30.0);
    ui.icon_button(b, icon, 15.0, ui.th.fg, &tr(if muted.is_some() { "Pilih perangkat suara" } else { "Kecerahan layar" }), click, value.is_some() || muted.is_some());
    if let Some(muted) = muted {
        let b = r.cut_right(38.0).center(34.0, 30.0);
        ui.icon_button(rect(b.x - 4.0, b.y, b.w, b.h), if muted { "\u{E995}" } else { "\u{E74F}" }, 15.0, ui.th.fg, &tr(if muted { "Bunyikan" } else { "Senyapkan" }), Act::Mute, value.is_some());
    }
    let number = r.cut_right(58.0);
    ui.slider(r.center(r.w, 30.0), value.unwrap_or(0.0), act, value.is_some());
    if let Some(v) = value {
        ui.text(&format!("{:.0}%", v * 100.0), rect(number.x, number.y, 44.0, number.h), ui.plain(13.0).right());
    }
}

fn power(a: &App, ui: &mut Ui, r: Rect) {
    ui.icon_button(rect(22.0, r.y + 4.0, 34.0, 30.0), "\u{E72B}", 15.0, ui.th.fg, &tr("Kembali"), Act::PowerMenu(false), true);
    ui.text(&tr("Daya"), rect(60.0, r.y + 4.0, 200.0, 30.0), ui.strong(15.0));
    let side = grid(a).2;
    let wide = (r.w - 2.0 * side + GAP) / 5.0;
    for (i, (icon, name, what)) in
        [("\u{E72E}", "Kunci", Daya::Lock), ("\u{E708}", "Tidur", Daya::Sleep), ("\u{F3B1}", "Keluar akun", Daya::SignOut), ("\u{E777}", "Mulai ulang", Daya::Restart), ("\u{E7E8}", "Matikan", Daya::ShutDown)].into_iter().enumerate()
    {
        let armed = a.armed.is_some_and(|x| x.0 == what);
        let c = rect(side + i as f32 * wide, r.y + 46.0, wide - GAP, 68.0);
        ui.tile(c, icon, &tr(if armed { "Klik lagi" } else { name }), armed.then_some(DEEP_RED), Act::Power(what), true);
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
    }
}
