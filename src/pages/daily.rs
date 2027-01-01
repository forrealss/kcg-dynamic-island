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
    theme::{DEEP_RED, RED},
    ui::Ui,
};

const ROW: f32 = 36.0;
const HEADING: f32 = 24.0;

fn list_height(a: &App) -> f32 {
    let now = local();
    let groups = Group::ALL.iter().filter(|g| shown(a).any(|t| t.group(now) == g.0)).count();
    shown(a).count() as f32 * ROW + groups as f32 * HEADING
}
/// Semua yang belum selesai dan beberapa yang terakhir selesai.
fn shown(a: &App) -> impl Iterator<Item = &Task> {
    a.tasks.open().chain(a.tasks.items.iter().filter(|t| t.done.is_some()).take(SHOWN_DONE))
}
pub fn tasks_height(a: &App) -> f32 {
    if a.tasks.items.is_empty() { 236.0 } else { (50.0 + 6.0 + 42.0 + 26.0 + list_height(a) + 14.0).clamp(200.0, 340.0) }
}

pub fn tasks(a: &App, ui: &mut Ui, r: Rect) {
    let (now, empty) = (local(), Field::default());
    let typed = a.fields.get(&FieldId::Task).unwrap_or(&empty);
    ui.field(TASK, FieldId::Task, typed, "Tambah tugas, misalnya: rapat besok jam 10", a.focus == Some(FieldId::Task), a.caret_on(), false);
    if !typed.text.trim().is_empty() {
        let q = quick::task(&typed.text, now);
        let mut text = schedule(q.start, q.due, q.all_day, now);
        if let Some(r) = q.repeat {
            text = format!("{text} ({})", r.text());
        }
        let (text, t) = if text.is_empty() { (tr(if a.editing.is_some() { "Tanpa jadwal. Enter untuk menyimpan." } else { "Tanpa jadwal. Enter untuk menambah." }), ui.dim(13.0)) } else { (f("Jadwal: {0}", &[&text]), ui.plain(13.0)) };
        ui.text(&text, rect(TASK.x + 13.0, TASK.bottom() + 4.0, TASK.w - 26.0, 20.0), t);
    }
    let list = rect(TASK.x, TASK.bottom() + 26.0, TASK.w, r.bottom() - TASK.bottom() - 26.0 - 8.0);
    if a.tasks.items.is_empty() {
        ui.empty(list, "Tidak ada tugas", "Tulis jadwalnya dalam kalimat biasa, boleh berulang seperti setiap senin jam 8. HanzDeck mengingatkan saat waktunya tiba.", 12.0);
        return;
    }
    ui.scroll(list, ScrollId::Tasks, |ui, r| {
        let mut y = r.y;
        for (group, name) in Group::ALL {
            let mut first = true;
            for t in shown(a).filter(|t| t.group(now) == group) {
                if std::mem::take(&mut first) {
                    ui.text(name, rect(r.x + 13.0, y, r.w, 20.0), ui.dim(12.5));
                    y += HEADING;
                }
                let (row, done) = (rect(r.x, y, r.w - 6.0, ROW), t.done.is_some());
                let over = ui.over(row);
                if !done {
                    ui.row(row, a.editing == Some(t.id), Act::EditTask(t.id));
                }
                ui.check(rect(row.x + 6.0, row.cy() - 14.0, 28.0, 28.0), done, Act::Done(t.id, !done));
                let mut text = rect(row.x + 40.0, row.y, row.w - 50.0, ROW);
                if over {
                    let b = text.cut_right(30.0).center(30.0, 28.0);
                    ui.icon_button(b, "\u{E74D}", 14.0, ui.th.fg, Act::RemoveTask(t.id), true);
                }
                let when = if done { String::new() } else { t.schedule(now) };
                if !when.is_empty() {
                    let w = ui.g.width(&when, ui.plain(13.0));
                    let late = if ui.th.light { DEEP_RED } else { RED };
                    ui.text(&when, text.cut_right(w + 2.0), Txt { color: if group == Group::Overdue { late } else { ui.th.dim }, ..ui.plain(13.0) });
                    text.cut_right(12.0);
                }
                if t.repeat.is_some() {
                    let b = text.cut_right(28.0).center(26.0, 26.0);
                    ui.icon_button(b, "\u{E8EE}", 11.0, ui.th.fg, Act::Part("tugas", "berhenti", t.id as i64), true);
                }
                let style = if done { ui.faint(14.0) } else { ui.plain(14.0) };
                ui.text(&t.title, text, style);
                if done {
                    let w = ui.g.width(&t.title, style).min(text.w);
                    ui.g.line((text.x, text.cy() + 1.0), (text.x + w, text.cy() + 1.0), ui.th.faint, 1.0);
                }
                y += ROW;
            }
        }
        y - r.y + 8.0
    });
}

pub fn notes(a: &App, ui: &mut Ui, r: Rect) {
    if a.notes.items.is_empty() {
        let y = ui.empty(r, "Belum ada catatan", "Catatan tersimpan di komputer ini saja.", 46.0);
        return ui.primary_button(rect(r.cx() - 65.0, y + 14.0, 130.0, 32.0), "Buat catatan", Act::NewNote);
    }
    let now = local();
    let when = |t: i64| if day_of(t) == day_of(now) { hm(t) } else { near_date(t, now) };
    ui.soft_button(rect(24.0, NOTE.y, 200.0, 32.0), "Catatan baru", Act::NewNote, true);
    let list = rect(24.0, NOTE.y + 40.0, 204.0, r.bottom() - NOTE.y - 54.0);
    ui.scroll(list, ScrollId::Notes, |ui, r| {
        for (i, n) in a.notes.items.iter().enumerate() {
            let row = rect(r.x, r.y + i as f32 * 50.0, 198.0, 49.0);
            let chosen = n.id == a.note;
            ui.row(row, chosen, Act::OpenNote(n.id));
            let t = ui.plain(13.5);
            ui.text(n.title(), rect(row.x + 10.0, row.y + 6.0, row.w - 20.0, 19.0), if chosen { t.bold() } else { t });
            ui.text(&when(n.updated), rect(row.x + 10.0, row.y + 25.0, row.w - 20.0, 17.0), ui.dim(12.0));
        }
        a.notes.items.len() as f32 * 50.0
    });
    let empty = Field::default();
    ui.field(NOTE, FieldId::Note, a.fields.get(&FieldId::Note).unwrap_or(&empty), "Tulis catatan", a.focus == Some(FieldId::Note), a.caret_on(), true);
    let foot = rect(NOTE.x, NOTE.bottom() + 6.0, NOTE.w, 30.0);
    if let Some(n) = a.notes.find(a.note) {
        ui.text(&format!("Diubah: {}", when(n.updated)), rect(foot.x + 4.0, foot.y, 220.0, 30.0), ui.dim(12.5));
    }
    ui.icon_button(rect(foot.right() - 34.0, foot.y, 34.0, 30.0), "\u{E74D}", 15.0, ui.th.fg, Act::RemoveNote, true);
    ui.icon_button(rect(foot.right() - 68.0, foot.y, 34.0, 30.0), "\u{E8C8}", 15.0, ui.th.fg, Act::CopyNote, true);
}
