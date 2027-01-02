//! Menyusun hasil pencarian menjadi satu yang terbaik, lalu kelompok menurut jenisnya.

/// Jenis hasil pencarian; urutannya juga urutan kelompoknya.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
    Answer,
    Command,
    App,
    Setting,
    Page,
    Folder,
    File,
    Web,
}

impl Kind {
    const ALL: [Kind; 8] = [Kind::Answer, Kind::Command, Kind::App, Kind::Setting, Kind::Page, Kind::Folder, Kind::File, Kind::Web];
    /// Banyak yang tampil sebelum kelompoknya dibuka.
    fn usual(self) -> usize {
        match self {
            Kind::App | Kind::File => 5,
            Kind::Setting | Kind::Page | Kind::Folder => 3,
            _ => MOST,
        }
    }
}

/// Paling banyak isi satu kelompok.
pub const MOST: usize = 20;

#[derive(Debug)]
pub struct Group<T> {
    /// None untuk hasil terbaik, yang berdiri sendiri di paling atas.
    pub kind: Option<Kind>,
    pub items: Vec<T>,
    /// Masih ada sebanyak ini yang belum ditampilkan.
    pub hidden: usize,
}

/// `open` kelompok yang diminta ditampilkan lebih banyak. `keep` hasil terbaik yang sudah dilihat pengguna, supaya tidak bertukar tempat
/// saat berkas menyusul.
pub fn build<T: Clone>(all: &[T], kind: impl Fn(&T) -> Kind, score: impl Fn(&T) -> i32, open: &[Kind], keep: Option<usize>) -> Vec<Group<T>> {
    // Yang skornya sama: yang lebih dulu datang yang menang.
    let best = keep.filter(|i| *i < all.len()).or_else(|| (0..all.len()).filter(|i| kind(&all[*i]) != Kind::Web).min_by_key(|i| -score(&all[*i])));
    let mut groups: Vec<Group<T>> = best.iter().map(|i| Group { kind: None, items: vec![all[*i].clone()], hidden: 0 }).collect();
    for k in Kind::ALL {
        let mut part: Vec<&T> = all.iter().enumerate().filter(|(i, x)| Some(*i) != best && kind(x) == k).map(|x| x.1).collect();
        if part.is_empty() {
            continue;
        }
        part.sort_by_key(|x| -score(x));
        part.truncate(MOST);
        let shown = part.len().min(if open.contains(&k) { MOST } else { k.usual() });
        groups.push(Group { kind: Some(k), hidden: part.len() - shown, items: part.into_iter().take(shown).cloned().collect() });
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    type Hit = (&'static str, Kind, i32);
    fn group(all: &[Hit], open: &[Kind], keep: Option<usize>) -> Vec<Group<Hit>> {
        build(all, |h| h.1, |h| h.2, open, keep)
    }

    #[test]
    fn yang_terbaik_paling_atas_dan_tidak_diulang() {
        let groups = group(&[("notes.txt", Kind::File, 900), ("web", Kind::Web, 0), ("Notes", Kind::App, 1000)], &[], None);
        assert_eq!(groups.iter().map(|g| g.kind).collect::<Vec<_>>(), [None, Some(Kind::File), Some(Kind::Web)]);
        assert_eq!(groups[0].items[0].0, "Notes");
    }

    #[test]
    fn web_tidak_pernah_menjadi_yang_terbaik() {
        assert_eq!(group(&[("web", Kind::Web, 0)], &[], None).iter().map(|g| g.kind).collect::<Vec<_>>(), [Some(Kind::Web)]);
    }

    #[test]
    fn berkas_yang_menyusul_tidak_menggeser_yang_teratas() {
        let all = [("Laporan App", Kind::App, 600), ("laporan", Kind::File, 960)];
        assert_eq!(group(&all, &[], Some(0))[0].items[0].0, "Laporan App");
        assert_eq!(group(&all, &[], None)[0].items[0].0, "laporan");
    }

    #[test]
    fn kelompok_panjang_dipendekkan_sampai_dibuka() {
        let files: Vec<Hit> = (0..30).map(|i| ("berkas", Kind::File, 500 - i)).collect();
        let of = |open: &[Kind]| group(&files, open, None).into_iter().find(|g| g.kind == Some(Kind::File)).map(|g| (g.items.len(), g.hidden)).unwrap();
        assert_eq!((of(&[]), of(&[Kind::File])), ((5, 15), (MOST, 0)));
    }
}
