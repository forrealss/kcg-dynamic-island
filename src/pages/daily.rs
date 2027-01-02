//! Tugas dan Catatan.
use crate::{
    Act, Field, FieldId, ScrollId,
    app::App,
    clock::{day_of, hm, local, near_date},
    core::{quick, tasks::{Group, SHOWN_DONE, Task, schedule}},
    lang::{f, t as tr},
    geom::{Rect, rect},
    gfx::Txt,
    pages::{NOTE, TASK},
    parts::{kit, tasks::TaskAlerts},
    theme::{DEEP_RED, RED},
    ui::Ui,
};

const ROW: f32 = 38.0;
const HEADING: f32 = 19.6;
/// Jarak antarbaris di daftar catatan.
const NOTE_STEP: f32 = 48.0;

/// Isi daftarnya: judul kelompok, atau sebuah tugas di kelompok itu.
enum Line<'a> {
    Heading(Group),
    Item(Group, &'a Task),
}
/// Semua yang belum selesai, lalu beberapa yang terakhir selesai. Selama ada baris yang sedang menutup, susunannya tetap.
fn lines(a: &App, now: i64) -> Vec<Line<'_>> {
    let all = a.part::<TaskAlerts>().and_then(TaskAlerts::frozen).unwrap_or(&a.tasks.items);
    let mut out = vec![];
    for (group, _) in Group::ALL {
        let most = if group == Group::Done { SHOWN_DONE } else { usize::MAX };
        for (i, t) in all.iter().filter(|t| t.group(now) == group).take(most).enumerate() {
            if i == 0 {
                out.push(Line::Heading(group));
            }
            out.push(Line::Item(group, t));
        }
    }
    out
}
/// Jarak di atas judul kelompok; yang pertama menempel ke tepi atas.
fn heading(first: bool) -> f32 {
    if first { HEADING } else { HEADING + 10.0 }
}
pub fn tasks_height(a: &App) -> f32 {
    let all = lines(a, local());
    let tall: f32 = all.iter().enumerate().map(|(i, l)| if matches!(l, Line::Heading(_)) { heading(i == 0) } else { ROW }).sum();
    if all.is_empty() { 236.0 } else { (50.0 + 6.0 + 42.0 + 26.0 + tall + 14.0).clamp(200.0, 340.0) }
}

pub fn tasks(a: &App, ui: &mut Ui, r: Rect) {
    let now = local();
    a.paint_entry(ui, TASK, FieldId::Task, &tr("Tambah tugas, misalnya: rapat besok jam 10"), Act::Part("tugas", "simpan", 0));
    let typed = a.field(FieldId::Task);
    if !typed.trim().is_empty() {
        let q = quick::task(typed, now);
        let mut text = schedule(q.start, q.due, q.all_day, now);
        if let Some(r) = q.repeat {
            text = format!("{text} ({})", r.text());
        }
        let (text, t) = if text.is_empty() { (tr(if a.editing.is_some() { "Tanpa jadwal. Enter untuk menyimpan." } else { "Tanpa jadwal. Enter untuk menambah." }), ui.dim(13.0)) } else { (f("Jadwal: {0}", &[&text]), ui.plain(13.0)) };
        ui.text(&text, rect(TASK.x + 13.0, TASK.bottom() + 4.0, TASK.w - 26.0, 18.0), t);
    }
    let list = rect(TASK.x, TASK.bottom() + 26.0, TASK.w, r.bottom() - TASK.bottom() - 26.0 - 14.0);
    let all = lines(a, now);
    if all.is_empty() {
        ui.empty(list, &tr("Tidak ada tugas"), &tr("Tulis jadwalnya dalam kalimat biasa, boleh berulang seperti setiap senin jam 8. KCG Notch mengingatkan saat waktunya tiba."), 16.0);
        return;
    }
    let alerts = a.part::<TaskAlerts>();
    ui.scroll(list, ScrollId::Tasks, |ui, r| {
        let mut y = r.y;
        for (i, l) in all.iter().enumerate() {
            match l {
                Line::Heading(group) => {
                    y += heading(i == 0);
                    let name = Group::ALL.iter().find(|g| g.0 == *group).map_or("", |g| g.1);
                    ui.text(&tr(name), rect(r.x + 13.0, y - HEADING, r.w, 16.6), ui.dim(12.5));
                }
                Line::Item(group, t) => {
                    // Dicoret dulu supaya terlihat apa yang selesai, lalu barisnya menutup.
                    let (share, size) = alerts.map_or((1.0, 1.0), |x| x.closing(a, t.id));
                    let closing = alerts.is_some_and(|x| x.is_closing(t.id));
                    let row = rect(r.x, y, r.w, ROW * size);
                    if row.h > 0.5 {
                        let alpha = ui.g.alpha.get();
                        ui.g.clip(row);
                        ui.g.alpha.set(alpha * share);
                        paint_task(a, ui, rect(r.x, y, r.w, ROW), t, *group, now, closing);
                        ui.g.alpha.set(alpha);
                        ui.g.unclip();
                    }
                    y += row.h;
                }
            }
        }
        y - r.y
    });
}

fn paint_task(a: &App, ui: &mut Ui, row: Rect, t: &Task, group: Group, now: i64, closing: bool) {
    let done = t.done.is_some();
    if !closing {
        ui.row(row, false, if done { Act::Part("tugas", "batal", 0) } else { Act::EditTask(t.id) });
        ui.check(rect(row.x + 6.0, row.cy() - 14.0, 28.0, 28.0), done, if done { Act::Done(t.id, false) } else { Act::Part("tugas", "tandai", t.id as i64) });
    } else {
        ui.g.dot(row.x + 20.0, row.cy(), 9.0, ui.th.accent);
        ui.g.text("\u{E73E}", rect(row.x + 6.0, row.cy() - 14.0, 28.0, 28.0), Txt { weight: 700, ..Txt::icon(10.0, ui.th.on_accent) });
    }
    let mut text = rect(row.x + 40.0, row.y, row.w - 50.0, ROW);
    if !closing && ui.over(row) {
        let b = rect(text.right() - 20.0, row.cy() - 13.0, 26.0, 26.0);
        kit::icon(ui, b, "\u{E74D}", 11.0, &tr("Hapus tugas"), Act::RemoveTask(t.id), true);
        text.cut_right(26.0);
    }
    if let Some(rule) = t.repeat.filter(|_| !done) {
        let b = text.cut_right(26.0).center(26.0, 26.0).moved(4.0, 0.0);
        if closing {
            ui.glyph("\u{E8EE}", b, 11.0, ui.th.fg);
        } else {
            kit::icon(ui, b, "\u{E8EE}", 11.0, &f("{0}. Klik untuk berhenti mengulang", &[&rule.text()]), Act::Part("tugas", "berhenti", t.id as i64), true);
        }
    }
    let when = if done { String::new() } else { t.schedule(now) };
    if !when.is_empty() {
        let w = ui.g.width(&when, ui.dim(13.0));
        let late = if ui.th.light { DEEP_RED } else { RED };
        ui.text(&when, text.cut_right(w), Txt { color: if group == Group::Overdue { late } else { ui.th.dim }, ..ui.dim(13.0) }.right());
    }
    text.cut_right(12.0);
    let style = if done || closing { ui.faint(14.0) } else if a.editing == Some(t.id) { ui.strong(14.0) } else { ui.plain(14.0) };
    ui.text(&t.title, text, style);
    if done || closing {
        let w = ui.g.width(&t.title, style).min(text.w);
        ui.g.line((text.x, text.cy() + 1.0), (text.x + w, text.cy() + 1.0), ui.th.faint, 1.0);
    }
}

pub fn notes(a: &App, ui: &mut Ui, r: Rect) {
    if a.notes.items.is_empty() {
        let y = ui.empty(rect(r.x, r.y + 6.0, r.w, r.h - 20.0), &tr("Belum ada catatan"), &tr("Catatan tersimpan di komputer ini dan bisa ditempel di desktop."), 45.3);
        return ui.primary_mid(r.cx(), y + 14.0, &tr("Buat catatan"), Act::NewNote);
    }
    let now = local();
    let when = |t: i64| if day_of(t) == day_of(now) { hm(t) } else { near_date(t, now) };
    ui.soft_button(rect(24.0, NOTE.y, 200.0, 31.3), &tr("Catatan baru"), Act::NewNote, true);
    let list = rect(24.0, NOTE.y + 39.3, 200.0, r.bottom() - NOTE.y - 63.3);
    ui.scroll(list, ScrollId::Notes, |ui, r| {
        for (i, n) in a.notes.items.iter().enumerate() {
            let row = rect(r.x, r.y + i as f32 * NOTE_STEP, r.w - 6.0, NOTE_STEP - 1.0);
            let chosen = n.id == a.note;
            ui.row(row, chosen, Act::OpenNote(n.id));
            let t = ui.plain(13.5);
            let title = if n.blank() { tr("Catatan baru") } else { n.title().to_owned() };
            ui.text(&title, rect(row.x + 10.0, row.y + 6.0, row.w - 20.0, 18.0), if chosen { t.bold() } else { t });
            ui.text(&when(n.updated), rect(row.x + 10.0, row.y + 24.0, row.w - 20.0, 16.0), ui.dim(12.0));
        }
        a.notes.items.len() as f32 * NOTE_STEP
    });
    let empty = Field::default();
    ui.field(NOTE, FieldId::Note, a.fields.get(&FieldId::Note).unwrap_or(&empty), &tr("Tulis catatan"), a.focus == Some(FieldId::Note), a.caret_on(), true);
    let foot = rect(NOTE.x, NOTE.bottom() + 6.0, NOTE.w, 30.0);
    if let Some(n) = a.notes.find(a.note) {
        ui.text(&f("Diubah: {0}", &[&when(n.updated)]), rect(foot.x + 4.0, foot.y, foot.w - 90.0, 16.6), ui.dim(12.5));
    }
    let tool = |n: f32| rect(foot.right() - n * 26.0, foot.y + 2.0, 26.0, 26.0);
    let fg = ui.th.fg;
    kit::copy(ui, tool(3.0), 11.0, fg, a.just_copied(), Act::CopyNote, true);
    let (icon, name) = if a.note_on_desk(a.note) { ("\u{E77A}", "Lepas dari desktop") } else { ("\u{E718}", "Tempel di desktop") };
    ui.icon_button(tool(2.0), icon, 11.0, fg, &tr(name), Act::Part("widget", "catatan", a.note as i64), true);
    ui.icon_button(tool(1.0), "\u{E74D}", 11.0, fg, &tr("Hapus catatan"), Act::RemoveNote, true);
}
