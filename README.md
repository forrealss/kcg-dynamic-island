# HanzDeck versi Rust

Notch kecil di tengah atas layar **Windows 10/11**: jam, baterai, dan lagu yang sedang diputar, yang terbuka menjadi panel saat ditunjuk. Ini penulisan ulang [HanzDeck](https://github.com/hanzhighmekaniq/Lekuk) (C# + WPF) dengan Rust supaya jauh lebih ringan: satu berkas `.exe` sekitar 1 MB, dengan RAM sekitar 31–48 MB (54 MB selama jendela Pengaturan terbuka).

<p align="center">
  <img src="docs/gambar/demo.gif" width="720" alt="Notch tertutup menampilkan jam, lirik, dan baterai, lalu terbuka dan berpindah ke Beranda, Pusat Kontrol, Musik, Tugas, Salat, dan Cuaca">
</p>

> Branch `hanzdeck-rust` berisi aplikasi yang terpisah dari kcgdesk. Kode kcgdesk ada di branch [`main`](../../tree/main).

## Download

Rilis terbaru: **0.1.0**. Isi halaman ini mengikuti kode 0.2.0 di branch ini, yang belum dirilis; untuk mencobanya, lihat [Membangun sendiri](#membangun-sendiri).

| Untuk | File |
|---|---|
| Windows 10/11, 64-bit | [`HanzDeck-Rust-0.1.0-windows-x64.exe`](../../releases/download/hanzdeck-rust-v0.1.0/HanzDeck-Rust-0.1.0-windows-x64.exe) |

Versi Linux dan macOS belum ada.

## Cara pakai

1. Taruh file `.exe`-nya di folder tetap, misalnya `Dokumen\HanzDeck`, lalu klik dua kali. Tidak ada yang perlu dipasang.
2. Programnya belum bertanda tangan digital, jadi SmartScreen bisa menampilkan *"Windows protected your PC"*: klik **More info → Run anyway**.
3. Notch muncul di **tengah atas layar utama**. Arahkan mouse ke sana untuk membukanya.

| Ingin | Caranya |
|---|---|
| Notch tetap terbuka | Klik ikon pin di kanan atas |
| Pindah halaman | Klik ikon di baris atas |
| Membuka Pengaturan | Klik ikon roda gigi, atau klik kanan ikon HanzDeck di dekat jam |
| Jalan sendiri saat laptop menyala | Roda gigi → **Mulai saat masuk Windows** |
| Menutup aplikasi | Klik kanan ikon HanzDeck di dekat jam → **Keluar** |

Kalau file `.exe`-nya dipindah, matikan lalu nyalakan lagi **Mulai saat masuk Windows**.

## Isinya

**Notch tertutup.** Dua sisinya bisa diisi jam, tanggal, baterai, CPU, RAM, atau jumlah tugas. Tengahnya menampilkan lirik atau judul lagu, timer, dan waktu salat yang sudah dekat.

<p align="center"><img src="docs/gambar/notch.png" width="640" alt="Notch tertutup dengan jam, sampul lagu, baris lirik, dan persen baterai"></p>

| | |
|---|---|
| **Beranda**<br><img src="docs/gambar/beranda.png" alt="Beranda: jam besar, tanggal, lagu yang diputar, dan ringkasan hari ini"> | **Pusat Kontrol**<br><img src="docs/gambar/pusat-kontrol.png" alt="Pusat Kontrol: Wi-Fi, Bluetooth, mode gelap, senyap, kecerahan, volume, dan menu daya"> |
| **Musik** dengan lirik dari [LRCLIB](https://lrclib.net)<br><img src="docs/gambar/musik.png" alt="Halaman Musik: sampul, lirik yang mengikuti lagu, tombol putar, dan posisi lagu"> | **Waktu**: timer, Pomodoro, stopwatch<br><img src="docs/gambar/waktu.png" alt="Pomodoro dengan satu kotak untuk tiap menit"> |
| **Tugas** dari kalimat biasa, misalnya `rapat besok jam 10` atau `buang sampah setiap senin`<br><img src="docs/gambar/tugas.png" alt="Daftar tugas yang dikelompokkan menurut harinya"> | **Catatan**<br><img src="docs/gambar/catatan.png" alt="Daftar catatan di kiri dan isinya di kanan"> |
| **Salat** dengan jadwal metode Kemenag dan pengingat<br><img src="docs/gambar/salat.png" alt="Jadwal salat hari ini dengan lintasan matahari"> | **Cuaca** dari [Open-Meteo](https://open-meteo.com)<br><img src="docs/gambar/cuaca.png" alt="Cuaca sekarang, per jam, dan tujuh hari"> |
| **Sistem**<br><img src="docs/gambar/sistem.png" alt="Beban CPU, RAM, dan baterai"> | **Gaya kaca** dengan jadwal salat bergaya cincin<br><img src="docs/gambar/kaca.png" alt="Notch dengan latar kaca buram dan hitung mundur salat dalam cincin"> |

### Pengaturan

Susunan, nama, dan perilakunya mengikuti HanzDeck versi C#: tema dan warna, gaya klasik, melayang, atau kaca buram, isi tiap sisi notch, mata yang berkedip, urutan halaman dan modul Pusat Kontrol, indikator, peringatan, Pomodoro, sembilan metode jadwal salat, jadwal ibadah kustom, dan lainnya. Ada pencarian, susunan siap pakai, ekspor dan impor, serta tombol urungkan. Berkas setelannya memakai format yang sama dengan versi C#.

<p align="center"><img src="docs/gambar/pengaturan.png" width="720" alt="Jendela Pengaturan, bagian Tampilan, dengan pratinjau notch"></p>

Semua gambar memakai data contoh.

### Yang belum ada

Dibanding HanzDeck 1.6.0, versi ini belum punya Dock, bar atas, Menu Mulai, Stage Manager, widget, wallpaper, pencarian, Tanya AI, status AI coding, kalender, air minum, rak dan riwayat salinan, pengingat berulang, notifikasi Windows, keuangan, prompter, kamera warna, lirik melayang, pintasan keyboard, cadangan data, bahasa selain Indonesia, dan pembaruan otomatis. Setelan untuk fitur itu belum ditampilkan di Pengaturan.

## Data dan privasi

- Tugas, catatan, dan pengaturan disimpan di `%LOCALAPPDATA%\HanzDeck Rust`, terpisah dari versi C#. Folder lain bisa dipilih dengan `hanzdeck.exe --data <folder>`.
- Jadwal salat dihitung di komputer, tanpa internet.
- Yang dikirim ke internet hanya nama kota yang dicari dan koordinatnya (Open-Meteo), serta judul, artis, album, dan durasi lagu untuk mencari lirik (LRCLIB). Pencarian lirik bisa dimatikan di Pengaturan.

## Membangun sendiri

Butuh [Rust](https://rustup.rs) dan Visual Studio Build Tools (C++ dan Windows SDK). Klik dua kali `jalankan.cmd`, atau:

```powershell
cargo build --release
```

Hasilnya `target\release\hanzdeck.exe`.

| Bagian | Isi |
|---|---|
| `src/app.rs` | keadaan aplikasi, lingkaran utama, penggambaran notch, perintah |
| `src/pages/` | tampilan tiap halaman |
| `src/options/` | jendela Pengaturan |
| `src/core/` | logika tanpa tampilan: salat, cuaca, lirik, tugas, timer, catatan |
| `src/win/` | hubungan ke Windows: jendela, suara, kecerahan, musik, jaringan, tray |
| `src/gfx.rs`, `src/ui.rs` | Direct2D dan blok bangun tampilan |

Tampilannya dilukis Direct2D perangkat lunak. Kartu grafis sengaja tidak dipakai, karena drivernya saja memakan puluhan MB di setiap proses yang membukanya.

### Tes

```powershell
cargo test
```

| Tes tambahan | Perintah |
|---|---|
| Open-Meteo dan LRCLIB sungguhan | `cargo test online -- --ignored` |
| Volume, kecerahan, dan mulai saat masuk Windows; diubah sekejap lalu dikembalikan | `cargo test laptop -- --ignored` |
| Memotret semua halaman dengan data contoh | isi `HANZDECK_FOTO` dengan folder tujuan, lalu `cargo test foto` |

Jadwal salatnya diuji terhadap 20 jadwal resmi Kemenag: selisihnya paling banyak satu menit, atau dua menit untuk waktu terbit di dataran tinggi.

### Merilis

Naikkan `version` di `Cargo.toml` dan tautan di bagian [Download](#download), lalu push tag-nya. GitHub Actions menjalankan tes, membangun, dan menerbitkannya.

```powershell
git tag hanzdeck-rust-v0.1.1
git push origin hanzdeck-rust-v0.1.1
```

## Asal-usul

Rancangan, ikon, dan data ujinya berasal dari [HanzDeck](https://github.com/hanzhighmekaniq/Lekuk) oleh hanzhighmekaniq. Lisensi pustaka Rust yang dipakai ada di [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
