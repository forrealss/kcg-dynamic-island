use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Note {
    pub id: u64,
    pub text: String,
    /// Jam setempat, detik sejak 1970.
    pub updated: i64,
}

impl Note {
    /// Baris pertama yang berisi.
    pub fn title(&self) -> &str {
        self.text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Catatan baru")
    }
    pub fn blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    last: u64,
    /// Yang terakhir diubah lebih dulu.
    pub items: Vec<Note>,
}

impl Notes {
    pub fn find(&self, id: u64) -> Option<&Note> {
        self.items.iter().find(|n| n.id == id)
    }
    /// Catatan kosong yang sudah ada dipakai lagi daripada menumpuk.
    pub fn add(&mut self, now: i64) -> u64 {
        if let Some(n) = self.items.iter().find(|n| n.blank()) {
            return n.id;
        }
        self.last += 1;
        self.items.insert(0, Note { id: self.last, text: String::new(), updated: now });
        self.last
    }
    pub fn update(&mut self, id: u64, text: &str, now: i64) -> bool {
        let Some(i) = self.items.iter().position(|n| n.id == id && n.text != text) else { return false };
        let mut n = self.items.remove(i);
        (n.text, n.updated) = (text.to_owned(), now);
        self.items.insert(0, n);
        true
    }
    pub fn remove(&mut self, id: u64) -> Option<Note> {
        self.items.iter().position(|n| n.id == id).map(|i| self.items.remove(i))
    }
    pub fn restore(&mut self, note: Note) {
        let at = self.items.partition_point(|n| n.updated > note.updated);
        self.items.insert(at, note);
    }
    /// Catatan baru yang ditinggalkan tanpa isi tidak perlu disimpan.
    pub fn tidy(&mut self, pinned: impl Fn(u64) -> bool) {
        self.items.retain(|n| !n.blank() || pinned(n.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tambah_ubah_hapus_kembalikan() {
        let mut b = Notes::default();
        let a = b.add(1);
        assert_eq!(b.add(2), a, "catatan kosong dipakai lagi");
        b.update(a, "\n  Belanja \nsusu", 3);
        let c = b.add(4);
        b.update(c, "Kedua", 5);
        assert_eq!(b.items.iter().map(|n| n.title()).collect::<Vec<_>>(), ["Kedua", "Belanja"]);
        assert!(!b.update(c, "Kedua", 9), "isi yang sama tidak mengubah waktunya");
        let gone = b.remove(a).unwrap();
        b.restore(gone);
        assert_eq!(b.items[1].id, a);
        b.add(10);
        b.tidy(|_| false);
        assert_eq!(b.items.len(), 2);
    }
}
