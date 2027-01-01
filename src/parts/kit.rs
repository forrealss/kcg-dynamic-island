//! Potongan tampilan yang dipakai beberapa halaman harian.
use crate::{
    Act,
    geom::{Rect, rect},
    gfx::Txt,
    theme::Color,
    ui::Ui,
};

/// Sakelar kecil di baris daftar, di tengah `r`.
pub fn switch(ui: &mut Ui, r: Rect, on: bool, act: Act) {
    let b = r.center(36.0, 20.0);
    ui.g.fill(b, 10.0, if on { ui.th.accent } else { ui.th.track });
    ui.g.dot(if on { b.right() - 10.0 } else { b.x + 10.0 }, b.cy(), 7.0, if on { ui.th.on_accent } else { ui.th.fg });
    ui.hit(r, act);
}

/// Pilihan bersegmen dengan ukuran sendiri.
pub fn chip(ui: &mut Ui, r: Rect, label: &str, chosen: bool, act: Act) {
    if chosen {
        ui.g.fill(r, 10.0, ui.th.soft);
    }
    if ui.over(r) {
        ui.g.fill(r, 10.0, ui.th.hover);
    }
    ui.text(label, r, if chosen { ui.strong(13.0) } else { ui.dim(13.0) }.center());
    ui.hit(r, act);
}

/// Tombol dengan lebar menurut teksnya dan jarak tepi `pad`; mengembalikan tepi kanannya.
pub fn soft(ui: &mut Ui, x: f32, y: f32, label: &str, pad: f32, act: Act) -> f32 {
    let r = rect(x, y, ui.g.snap(ui.g.width(label, ui.plain(13.0))) + 2.0 * pad, 31.0);
    ui.soft_button(r, label, act, true);
    r.right()
}
pub fn primary(ui: &mut Ui, x: f32, y: f32, label: &str, act: Act) -> f32 {
    let r = rect(x, y, ui.g.snap(ui.g.width(label, ui.strong(13.0))) + 32.0, 31.0);
    ui.primary_button(r, label, act);
    r.right()
}

/// Tombol ikon dengan petunjuknya.
pub fn icon(ui: &mut Ui, r: Rect, glyph: &str, size: f32, label: &str, act: Act, on: bool) {
    let fg = ui.th.fg;
    ui.icon_button(r, glyph, size, fg, label, act, on);
}
/// Tombol salin kecil yang berubah menjadi centang sesaat setelah berhasil.
pub fn copy(ui: &mut Ui, r: Rect, size: f32, c: Color, done: bool, act: Act, on: bool) {
    let (glyph, name) = if done { ("\u{E73E}", "Disalin") } else { ("\u{E8C8}", "Salin") };
    ui.icon_button(r, glyph, size, c, &crate::lang::t(name), act, on);
}

/// Teks bertumpuk mulai dari `y`; mengembalikan tepi bawahnya. Tinggi barisnya 1,33 kali ukuran hurufnya.
pub fn line(ui: &Ui, text: &str, x: f32, y: f32, w: f32, t: Txt) -> f32 {
    let h = ui.g.snap(t.size * 1.33);
    ui.text(text, rect(x, y, w, h), t);
    y + h
}

/// Foto halaman harian dalam tema gelap dan terang, juga keadaan yang tidak langsung terlihat.
#[cfg(test)]
pub fn photos(a: &mut crate::app::App, shot: &dyn Fn(&mut crate::app::App, &str)) {
    use crate::{Page, app::App, settings::*, theme::Theme};
    let both = |a: &mut App, page: Page, name: &str| {
        a.page = page;
        for (theme, end) in [(NotchTheme::Dark, ""), (NotchTheme::Light, "-terang")] {
            a.set.theme = theme;
            a.th = Theme::of(&a.set, false);
            shot(a, &format!("{name}{end}"));
        }
        a.set.theme = NotchTheme::Dark;
        a.th = Theme::of(&a.set, false);
    };
    let point = |a: &mut App, page: Page, name: &str, at: (f32, f32)| {
        a.page = page;
        a.aim(Some(at));
        shot(a, name);
        a.hurry();
        shot(a, name);
        a.aim(None);
    };
    point(a, Page::Control, "ubin-petunjuk", (420.0, 84.0));
    both(a, Page::Tasks, "tugas");
    point(a, Page::Tasks, "tugas-petunjuk", (646.0, 299.0));
    both(a, Page::Water, "air-cincin");
    point(a, Page::Water, "air-petunjuk", (480.0, 200.0));
    a.set.water_style = WaterStyle::Classic;
    both(a, Page::Water, "air-gelas");
    a.set.water_style = WaterStyle::Ring;

    use super::reminders::Reminding;
    both(a, Page::Reminders, "pengingat");
    a.set_field(crate::FieldId::Part("pengingat.baru"), "rapat evaluasi setiap senin dan kamis jam 9.30");
    both(a, Page::Reminders, "pengingat-ketik");
    a.set_field(crate::FieldId::Part("pengingat.baru"), "rapat evaluasi");
    point(a, Page::Reminders, "pengingat-petunjuk", (618.0, 196.0));
    a.set_field(crate::FieldId::Part("pengingat.baru"), "");
    let keep = std::mem::replace(&mut a.set.alert_volume, 0);
    a.with::<Reminding>(|r, a| r.alert(a, 1));
    both(a, Page::Reminders, "pengingat-bunyi");
    (a.alert, a.set.alert_volume) = (None, keep);
    a.with::<Reminding>(|r, _| r.empty());
    both(a, Page::Reminders, "pengingat-kosong");

    use super::money::Wallet;
    let entry = crate::FieldId::Part("uang.baru");
    a.set_field(entry, "makan malam 48.500 #kantor");
    both(a, Page::Money, "uang");
    a.set_field(entry, "");
    point(a, Page::Money, "uang-petunjuk", (520.0, 170.0));
    point(a, Page::Money, "uang-tunjuk", (200.0, 200.0));
    a.with::<Wallet>(|w, _| w.sample(false));
    both(a, Page::Money, "uang-sedikit");
    a.with::<Wallet>(|w, _| w.empty());
    both(a, Page::Money, "uang-kosong");

    use super::calendar::Calendar;
    a.with::<Calendar>(|c, a| c.sample(a));
    both(a, Page::Calendar, "kalender");
    point(a, Page::Calendar, "kalender-petunjuk", (110.0, 140.0));
    a.set.calendar_week_view = true;
    both(a, Page::Calendar, "kalender-pekan");
    a.set.calendar_week_view = false;

    both(a, Page::Today, "hariini");
    for (i, two) in [[WidgetKind::Water, WidgetKind::Moon], [WidgetKind::Tasks, WidgetKind::Battery], [WidgetKind::System, WidgetKind::Timer], [WidgetKind::WorldClock, WidgetKind::Date]].into_iter().enumerate() {
        a.set.today_widgets = two.to_vec();
        both(a, Page::Today, &format!("hariini-{}", i + 1));
    }
    a.set.today_widgets = Settings::default().today_widgets;
}
