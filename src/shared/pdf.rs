//! Dokumen contoh untuk menguji pembaca PDF tiap sistem.
#[cfg(test)]
pub mod tests {
    use crate::win::pdf::Pdf;

    /// Dokumen dua halaman buatan sendiri.
    pub fn sample() -> Vec<u8> {
        let page = "BT /F1 42 Tf 72 700 Td (Rencana proyek) Tj /F1 18 Tf 0 -50 Td (Halaman contoh untuk pratinjau.) Tj ET";
        let objects = [
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            "<</Type/Pages/Kids[3 0 R 3 0 R]/Count 2>>".into(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>".into(),
            format!("<</Length {}>>stream\n{page}\nendstream", page.len()),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
        ];
        let (mut out, mut at) = ("%PDF-1.4\n".to_owned(), vec![]);
        for (i, o) in objects.iter().enumerate() {
            at.push(out.len());
            out += &format!("{} 0 obj{o}endobj\n", i + 1);
        }
        let start = out.len();
        out += &format!("xref\n0 6\n0000000000 65535 f \n{}trailer<</Size 6/Root 1 0 R>>\nstartxref\n{start}\n%%EOF", at.iter().map(|a| format!("{a:010} 00000 n \n")).collect::<String>());
        out.into_bytes()
    }

    #[test]
    fn halaman_digambar() {
        let file = std::env::temp_dir().join(format!("kcgnotch-{}.pdf", std::process::id()));
        std::fs::write(&file, sample()).unwrap();
        let path = file.display().to_string();
        std::thread::spawn(move || {
            crate::win::com_shared();
            let pdf = Pdf::open(&path).unwrap();
            assert!(pdf.count() == 2 && (pdf.ratio(1) - 792.0 / 612.0).abs() < 0.01);
            let p = pdf.render(1, 300).unwrap();
            assert_eq!((p.w, p.h), (300, 388));
            assert!(p.pixels.chunks(4).any(|c| c[0] < 80) && p.pixels[..3] == [255; 3]);
        })
        .join()
        .unwrap();
        std::fs::remove_file(file).unwrap();
    }
}
