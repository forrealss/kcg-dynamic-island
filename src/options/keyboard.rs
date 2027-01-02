//! Pengaturan dengan keyboard: Tab berpindah tempat, spasi atau Enter menekannya, dan panah mengganti pilihan, menggeser
//! nilai, atau mengurutkan barisnya.
use super::*;

impl Hit {
    pub(super) fn row(self) -> Option<usize> {
        match self {
            Hit::Switch(r) | Hit::Open(r) | Hit::Slide(r) | Hit::Button(r, _) | Hit::Accent(r, _) | Hit::Swatch(r, _) | Hit::Type(r) | Hit::Grip(r) => Some(r),
            _ => None,
        }
    }
}

impl Options {
    /// Urutan Tab: pencarian, bagian yang terbuka, isi halamannya, lalu tombol di bawahnya.
    fn stops(&self) -> Vec<Hit> {
        let first = |h: &Hit| match h {
            Hit::Section(i) => *i == self.section,
            Hit::Found(i) => *i == self.picked.unwrap_or(0),
            Hit::Away | Hit::Lid | Hit::Pick(..) | Hit::Row(_) | Hit::Bar(_) | Hit::ClearFind => false,
            _ => true,
        };
        self.hits.iter().map(|h| h.1).filter(first).collect()
    }
    /// Menandai tempat yang dituju, dan mencatat letaknya supaya bisa digulir ke sana. `from` nomor tempat pertama yang diperiksa.
    pub(super) fn ring(&mut self, p: &Paper, from: usize) {
        let Some((r, hit)) = self.hits[from..].iter().find(|h| Some(h.1) == self.at).copied() else { return };
        // Di daftar kiri yang ditandai seluruh tempat barisnya, termasuk sela di sekelilingnya.
        let r = if matches!(hit, Hit::Section(_) | Hit::Found(_)) { rect(r.x, r.y - 1.0, r.w + 9.0, r.h + 2.0) } else { r };
        // Kolom ketik dan contoh warna punya tandanya sendiri.
        let own = matches!(hit, Hit::Find | Hit::Type(_) | Hit::Swatch(..) | Hit::Call(("wallpaper", "palet", _)));
        if self.typing.is_none() && !self.quiet && !own {
            p.g.frame(r.inset(-1.0, -1.0), 10.0, p.look.mark, 2.0);
        }
        if hit.row().is_some() || matches!(hit, Hit::Call(_) | Hit::Section(_) | Hit::Found(_)) {
            self.at_rect = Some(r);
        }
    }
    /// Tempat terdekat di halamannya ke arah ini; `upright` berarti ke atas atau ke bawah.
    fn beside(&self, at: Hit, step: i32, upright: bool) -> Option<Hit> {
        let from = self.whole.iter().find(|h| h.1 == at)?.0;
        let far = |r: &Rect| {
            let (along, across) = if upright {
                (if step > 0 { r.y - from.bottom() } else { from.y - r.bottom() }, (r.cx() - from.cx()).abs())
            } else {
                (if step > 0 { r.x - from.right() } else { from.x - r.right() }, if r.y < from.bottom() && r.bottom() > from.y { 0.0 } else { f32::MAX })
            };
            (along > -1.0 && across < f32::MAX).then_some((along, across))
        };
        let stop = |h: &Hit| h.row().is_some() || matches!(h, Hit::Call(_));
        let all = self.whole.iter().filter(|h| stop(&h.1) && !(upright && matches!(h.1, Hit::Grip(_)) && !matches!(at, Hit::Grip(_))));
        // Kontrol di baris yang sama punya jarak tegak yang hampir sama, jadi yang paling sejajar yang dipilih.
        all.filter_map(|(r, h)| Some((far(r)?, *h))).min_by(|(a, _), (b, _)| (a.0 / 20.0).floor().total_cmp(&(b.0 / 20.0).floor()).then(a.1.total_cmp(&b.1))).map(|x| x.1)
    }
    /// Menggulir sampai tempat yang baru dituju terlihat.
    pub(super) fn follow(&mut self, view: Rect) {
        let Some(r) = self.at_rect.take().filter(|_| std::mem::take(&mut self.seek)) else { return };
        let to = if r.y < view.y + 8.0 { self.scroll - (view.y + 24.0 - r.y) } else if r.bottom() > view.bottom() - 8.0 { self.scroll + r.bottom() - view.bottom() + 24.0 } else { return };
        (self.scroll, self.dirty) = (to.clamp(0.0, self.most), true);
    }
}

impl App {
    /// Salah bila tombolnya bukan untuk ini, misalnya selama mengetik.
    pub(super) fn focus_key(&mut self, k: VIRTUAL_KEY, now: f64) -> bool {
        let Some(o) = &self.options else { return false };
        if k == VK_TAB {
            self.focus_step(keys::held(VK_SHIFT), now);
            return true;
        }
        let (Some(at), None) = (o.at, o.typing) else { return false };
        match k {
            VK_SPACE | VK_RETURN => match at {
                Hit::Open(_) if o.menu.is_some() => self.run_option(Hit::Away, now),
                Hit::Slide(_) | Hit::Grip(_) | Hit::Section(_) | Hit::Find | Hit::Type(_) => {}
                _ => self.run_option(at, now),
            },
            VK_UP | VK_LEFT => self.focus_arrow(at, -1, k == VK_UP, now),
            VK_DOWN | VK_RIGHT => self.focus_arrow(at, 1, k == VK_DOWN, now),
            VK_PRIOR => self.focus_arrow(at, -10, true, now),
            VK_NEXT => self.focus_arrow(at, 10, true, now),
            VK_HOME => self.focus_arrow(at, -10_000, false, now),
            VK_END => self.focus_arrow(at, 10_000, false, now),
            _ => return false,
        }
        true
    }

    fn focus_step(&mut self, back: bool, now: f64) {
        let Some(o) = &mut self.options else { return };
        let typed = o.typing.map(|t| if let Typing::Row(r) = t { Hit::Type(r) } else { Hit::Find });
        let before = typed.or(o.at);
        self.commit();
        let Some(o) = &mut self.options else { return };
        (o.typing, o.menu) = (None, None);
        let all = o.stops();
        // Yang tadi dituju bisa sudah hilang, misalnya barisnya dihapus; lanjutkan dari baris di tempatnya.
        let from = before.and_then(|b| all.iter().position(|h| *h == b).or_else(|| all.iter().position(|h| h.row().is_some() && h.row() >= b.row()).map(|i| i.saturating_sub(1))));
        let n = all.len();
        let Some(next) = all.get(match from {
            Some(i) => (i + if back { n - 1 } else { 1 }) % n,
            None => if back { n.saturating_sub(1) } else { 0 },
        }) else { return };
        (o.at, o.seek, o.quiet, o.dirty) = (Some(*next), true, false, true);
        if matches!(next, Hit::Type(_) | Hit::Find) {
            self.type_in(Some(*next), (0.0, 0.0), now);
            self.edit_option(Field::all, now);
        }
    }

    /// `upright` untuk panah ke atas dan ke bawah, yang pada penggeser berlawanan arah dengan urutan daftar.
    fn focus_arrow(&mut self, at: Hit, step: i32, upright: bool, now: f64) {
        let rows = self.option_rows();
        let to = |now: usize, count: usize| (now as i32).saturating_add(step).clamp(0, count as i32 - 1) as usize;
        let item = |row: usize| rows.get(row).and_then(|r| if let Row::Item(i) = r { Some(i) } else { None });
        let go = |a: &mut App, hit: Hit| {
            if let Some(o) = &mut a.options {
                (o.at, o.seek, o.quiet, o.dirty) = (Some(hit), true, false, true);
            }
        };
        match at {
            Hit::Section(i) => {
                let all: Vec<usize> = (0..SECTIONS.len()).filter(|i| sections::filled(self, SECTIONS[*i].title)).collect();
                let Some(here) = all.iter().position(|x| *x == i) else { return };
                let next = Hit::Section(all[to(here, all.len())]);
                self.run_option(next, now);
                go(self, next);
            }
            Hit::Found(i) => {
                let count = self.options.as_ref().and_then(|o| o.found.as_ref()).map_or(0, Vec::len);
                if count > 0 {
                    let next = Hit::Found(to(i, count));
                    self.run_option(next, now);
                    go(self, next);
                }
            }
            Hit::Open(row) => {
                let Some(Editor::Choice { options, now: chosen }) = item(row).map(|i| &i.editor) else { return };
                let next = chosen.map_or(0, |c| to(c, options.len()));
                let menu = self.options.as_mut().and_then(|o| o.menu.take());
                if !options.is_empty() && *chosen != Some(next) {
                    self.run_option(Hit::Pick(row, next), now);
                }
                // Menu yang terbuka tetap terbuka, dan yang terpilih tetap terlihat.
                if let (Some(o), Some(menu)) = (&mut self.options, menu) {
                    o.menu = Some(Menu { settled: false, ..menu });
                }
            }
            Hit::Slide(row) => {
                let Some(Editor::Range { min, max, stride: by, value, set, .. }) = item(row).map(|i| &i.editor) else { return };
                // Page Up dan Page Down di penggeser dua langkah, bukan satu layar.
                let step = if upright { -step } else { step };
                let step = if step.abs() == 10 { step / 5 } else { step };
                let (next, set) = (value.saturating_add(step.saturating_mul(*by)).clamp(*min, *max), set.clone());
                if next != *value {
                    self.change(|s| set(s, next));
                }
            }
            Hit::Grip(row) => {
                let Some((list, Some(from))) = item(row).and_then(|i| i.grip) else { return };
                let count = rows.iter().filter(|r| matches!(r, Row::Item(Item { grip: Some((l, Some(_))), .. }) if *l == list)).count();
                let next = to(from, count);
                if next != from {
                    self.move_row(list, from, next);
                    go(self, Hit::Grip((row + next).saturating_sub(from)));
                }
            }
            Hit::Accent(row, n) => {
                let next = Hit::Accent(row, to(n, crate::settings::ACCENTS.len()));
                self.run_option(next, now);
                go(self, next);
            }
            Hit::Swatch(row, n) => {
                let next = Hit::Swatch(row, to(n, BACK.len()));
                self.run_option(next, now);
                go(self, next);
            }
            _ => {
                let Some(o) = &mut self.options else { return };
                match step.abs() {
                    1 => match o.beside(at, step, upright) {
                        Some(next) => go(self, next),
                        None if upright => o.roll(Bar::Page, o.scroll + STEP * step as f32),
                        None => {}
                    },
                    10 => o.roll(Bar::Page, o.scroll + (o.room.1 - o.room.0) * step.signum() as f32),
                    _ => o.roll(Bar::Page, if step < 0 { 0.0 } else { f32::MAX }),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Page;

    fn key(a: &mut App, k: VIRTUAL_KEY) {
        a.options_input(Pane::Key(k.0));
        let section = a.options.as_ref().unwrap().section;
        let scroll = a.options.as_ref().unwrap().scroll;
        a.option_photo_at(section, scroll).unwrap();
    }
    fn at(a: &App) -> Hit {
        a.options.as_ref().unwrap().at.unwrap()
    }
    fn label(a: &App, hit: Hit) -> String {
        match a.option_rows().into_iter().nth(hit.row().unwrap()) {
            Some(Row::Item(i)) => i.label,
            _ => String::new(),
        }
    }
    fn go_to(a: &mut App, want: impl Fn(&App, Hit) -> bool) {
        for _ in 0..200 {
            key(a, VK_TAB);
            if want(a, at(a)) {
                return;
            }
        }
        panic!("tidak pernah sampai ke tempat itu");
    }

    #[test]
    fn semuanya_bisa_dicapai_dan_diubah_tanpa_mouse() {
        let mut a = App::trial("atur-keyboard");
        a.open_options(Some("Umum"));
        let section = a.options.as_ref().unwrap().section;
        a.option_photo(section).unwrap();
        key(&mut a, VK_TAB);
        assert!(at(&a) == Hit::Find && a.options.as_ref().unwrap().typing == Some(Typing::Find));
        key(&mut a, VK_TAB);
        assert_eq!(at(&a), Hit::Section(section));

        // Spasi membalik sakelar.
        go_to(&mut a, |a, h| matches!(h, Hit::Switch(_)) && label(a, h) == "Sapaan saat KCG Notch dimulai");
        let before = a.set.greeting;
        key(&mut a, VK_SPACE);
        assert_eq!(a.set.greeting, !before);

        // Panah mengganti pilihan, juga selagi menunya terbuka.
        go_to(&mut a, |a, h| matches!(h, Hit::Open(_)) && label(a, h) == "Format jam");
        let before = a.set.clone();
        key(&mut a, VK_DOWN);
        assert_ne!(a.set, before);
        key(&mut a, VK_UP);
        assert_eq!(a.set, before);
        key(&mut a, VK_RETURN);
        assert!(a.options.as_ref().unwrap().menu.is_some());
        key(&mut a, VK_RETURN);
        if let Some(to) = std::env::var_os("KCGNOTCH_FOTO") {
            let s = a.option_photo(section).unwrap();
            std::fs::write(std::path::PathBuf::from(to).join("atur-keyboard.bmp"), crate::app::bmp(&s)).unwrap();
        }
        key(&mut a, VK_RETURN);
        key(&mut a, VK_DOWN);
        assert!(a.options.as_ref().unwrap().menu.is_some() && a.set != before);
        key(&mut a, VK_RETURN);
        assert!(a.options.as_ref().unwrap().menu.is_none());

        // Panah pindah ke kontrol terdekat bila yang dituju tidak memakainya sendiri.
        go_to(&mut a, |a, h| matches!(h, Hit::Switch(_)) && label(a, h) == "Sapaan saat KCG Notch dimulai");
        key(&mut a, VK_DOWN);
        assert_eq!(label(&a, at(&a)), "Sematkan terbuka saat KCG Notch dimulai");
        key(&mut a, VK_UP);
        assert_eq!(label(&a, at(&a)), "Sapaan saat KCG Notch dimulai");
        key(&mut a, VK_END);
        assert_eq!(a.options.as_ref().unwrap().scroll, a.options.as_ref().unwrap().most);
        key(&mut a, VK_HOME);

        // Sampai ke bawah halaman: tempat yang dituju digulir sampai terlihat, lalu kembali lagi ke atas.
        go_to(&mut a, |_, h| h == Hit::Reset);
        assert!(a.options.as_ref().unwrap().scroll > 0.0);
        key(&mut a, VK_TAB);
        assert_eq!(at(&a), Hit::Find);
        let _ = std::fs::remove_dir_all(a.folder());
    }

    #[test]
    fn panah_mengurutkan_baris_dan_menggeser_nilai() {
        let mut a = App::trial("atur-urutan");
        a.open_options(Some("Halaman"));
        let section = a.options.as_ref().unwrap().section;
        a.option_photo(section).unwrap();
        let first = a.set.pages[0];
        go_to(&mut a, |_, h| matches!(h, Hit::Grip(_)));
        key(&mut a, VK_DOWN);
        key(&mut a, VK_DOWN);
        assert_eq!(a.set.pages[2], first);
        key(&mut a, VK_END);
        assert_eq!(a.set.pages.last(), Some(&first));
        key(&mut a, VK_HOME);
        assert!(a.set.pages[0] == first && matches!(at(&a), Hit::Grip(_)));
        assert!(a.set.pages.contains(&Page::Home));

        a.open_options(Some("Tampilan"));
        let section = a.options.as_ref().unwrap().section;
        a.option_photo(section).unwrap();
        go_to(&mut a, |a, h| matches!(h, Hit::Slide(_)) && label(a, h) == "Tinggi saat tertutup");
        let before = a.set.closed_height;
        key(&mut a, VK_RIGHT);
        key(&mut a, VK_UP);
        assert_eq!(a.set.closed_height, before + 2);
        key(&mut a, VK_HOME);
        assert_eq!(a.set.closed_height, 28);
        let _ = std::fs::remove_dir_all(a.folder());
    }
}
