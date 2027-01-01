//! Pusat Kontrol: sakelar perangkat, penggeser, musik, dan menu daya.
use crate::{
    Act, Daya,
    app::App,
    geom::{Rect, rect},
    gfx::Txt,
    pages::volume_icon,
    theme::DEEP_RED,
    ui::Ui,
};

const UNIT: f32 = 100.0;
const TALL: f32 = 64.0;
const GAP: f32 = 8.0;
const SIDE: f32 = 30.0;

pub fn height(a: &App) -> f32 {
    if a.power_menu {
        return 190.0;
    }
    let rows = if a.track.is_some() { 4.0 } else { 3.0 };
    54.0 + rows * (TALL + GAP) + 6.0
}

fn cell(r: Rect, column: usize, row: usize, units: usize) -> Rect {
    rect(SIDE + column as f32 * (UNIT + GAP), r.y + 4.0 + row as f32 * (TALL + GAP), units as f32 * (UNIT + GAP) - GAP, TALL)
}

pub fn paint(a: &App, ui: &mut Ui, r: Rect) {
    if a.power_menu {
        return power(a, ui, r);
    }
    let wifi = if a.network.is_empty() { "Tidak tersambung" } else { &a.network };
    wide(ui, cell(r, 0, 0, 2), "\u{E701}", "Wi-Fi", a.wifi, wifi, Act::Wifi(a.wifi != Some(true)));
    wide(ui, cell(r, 2, 0, 2), "\u{E702}", "Bluetooth", a.bluetooth, "Aktif", Act::Bluetooth(a.bluetooth != Some(true)));
    let on = ui.th.accent;
    ui.tile(cell(r, 4, 0, 1), "\u{E793}", "Mode gelap", (!a.light).then_some(on), Act::Light(!a.light), true);
    ui.tile(cell(r, 5, 0, 1), "\u{E74F}", "Senyap", a.muted.then_some(on), Act::Mute, a.volume.is_some());

    ui.tile(cell(r, 0, 1, 1), "\u{E722}", "Tangkap layar", None, Act::Open("ms-screenclip:"), true);
    ui.tile(cell(r, 1, 1, 1), "\u{EC15}", "Cast", None, Act::WinKey(0x4B), true);
    ui.tile(cell(r, 2, 1, 1), "\u{EBC6}", "Proyeksi", None, Act::WinKey(0x50), true);
    ui.tile(cell(r, 3, 1, 1), "\u{E713}", "Windows", None, Act::Open("ms-settings:"), true);
    ui.tile(cell(r, 4, 1, 1), "\u{E72E}", "Kunci", None, Act::Power(Daya::Lock), true);
    ui.tile(cell(r, 5, 1, 1), "\u{E7E8}", "Daya", None, Act::PowerMenu(true), true);

    slider(ui, cell(r, 0, 2, 3), "\u{E706}", a.brightness.map(|b| b as f32 / 100.0), Act::Brightness, Act::Open("ms-settings:display"));
    let v = a.volume;
    slider(ui, cell(r, 3, 2, 3), if a.muted { "\u{E74F}" } else { volume_icon(v.unwrap_or(0.0)) }, v, Act::Volume, Act::Mute);

    if let Some(t) = &a.track {
        let mut c = cell(r, 0, 3, 6);
        ui.card(c);
        let cover = c.cut_left(64.0).center(44.0, 44.0);
        match &a.cover {
            Some((pic, _)) => ui.g.picture(pic, cover, 8.0),
            None => ui.glyph("\u{E8D6}", cover, 19.0, ui.th.fg),
        }
        c.cut_right(8.0);
        for (icon, act, on) in [("\u{E893}", Act::Next, t.can_next), (if t.playing { "\u{E769}" } else { "\u{E768}" }, Act::Toggle, true), ("\u{E892}", Act::Previous, t.can_previous)] {
            let b = c.cut_right(34.0).center(34.0, 30.0);
            ui.icon_button(b, icon, 15.0, ui.th.fg, act, on);
        }
        ui.text(&t.title, rect(c.x, c.cy() - 19.0, c.w - 8.0, 20.0), ui.strong(13.5));
        ui.text(&t.artist, rect(c.x, c.cy() + 1.0, c.w - 8.0, 17.0), ui.dim(12.0));
    }
}

fn wide(ui: &mut Ui, r: Rect, icon: &str, name: &str, state: Option<bool>, detail: &str, act: Act) {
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
    let text = rect(r.x + 50.0, r.y, r.w - 60.0, r.h);
    ui.text(name, rect(text.x, r.cy() - 19.0, text.w, 20.0), Txt::new(13.5, c).bold());
    let status = match state {
        None => "Tidak tersedia",
        Some(false) => "Mati",
        _ => detail,
    };
    ui.text(status, rect(text.x, r.cy() + 1.0, text.w, 17.0), Txt::new(12.0, c.fade(0.8)));
}

fn slider(ui: &mut Ui, mut r: Rect, icon: &str, value: Option<f32>, act: Act, click: Act) {
    ui.card(r);
    r.cut_left(6.0);
    let b = r.cut_left(38.0).center(34.0, 30.0);
    ui.icon_button(b, icon, 15.0, ui.th.fg, click, value.is_some());
    let number = r.cut_right(58.0);
    ui.slider(r.center(r.w, 30.0), value.unwrap_or(0.0), act, value.is_some());
    if let Some(v) = value {
        ui.text(&format!("{:.0}%", v * 100.0), rect(number.x, number.y, 44.0, number.h), ui.plain(13.0).right());
    }
}

fn power(a: &App, ui: &mut Ui, r: Rect) {
    ui.icon_button(rect(22.0, r.y + 4.0, 34.0, 30.0), "\u{E72B}", 15.0, ui.th.fg, Act::PowerMenu(false), true);
    ui.text("Daya", rect(60.0, r.y + 4.0, 200.0, 30.0), ui.strong(15.0));
    let wide = (r.w - 2.0 * SIDE + GAP) / 5.0;
    for (i, (icon, name, what)) in
        [("\u{E72E}", "Kunci", Daya::Lock), ("\u{E708}", "Tidur", Daya::Sleep), ("\u{F3B1}", "Keluar akun", Daya::SignOut), ("\u{E777}", "Mulai ulang", Daya::Restart), ("\u{E7E8}", "Matikan", Daya::ShutDown)].into_iter().enumerate()
    {
        let armed = a.armed.is_some_and(|x| x.0 == what);
        let c = rect(SIDE + i as f32 * wide, r.y + 46.0, wide - GAP, 68.0);
        ui.tile(c, icon, if armed { "Klik lagi" } else { name }, armed.then_some(DEEP_RED), Act::Power(what), true);
    }
}
