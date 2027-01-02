# KCG Notch

Notch di tengah atas layar yang terbuka menjadi panel saat ditunjuk, ditambah Spotlight, Dock, bar atas, widget, dan perkakas lain. Untuk **Windows 10/11**, dengan versi beta untuk **Linux** dan **macOS**.

Ini versi Rust dari KCG Notch, penulisan ulang [versi C#](https://github.com/forrealss/kcgnotch) supaya jauh lebih ringan: satu berkas `.exe` 5 MB yang tidak perlu dipasang, dengan RAM 30 sampai 40 MB saat hanya notch yang tampil, atau 70 sampai 80 MB sesudah Spotlight dipakai. Perbandingannya ada [di bawah](#dibanding-versi-c).

<p align="center">
  <img src="docs/gambar/demo.gif" width="720" alt="Notch tertutup menampilkan jam, lirik, dan baterai, lalu terbuka dan berpindah ke Beranda, Hari ini, Pusat Kontrol, Musik, Kalender, Salat, Cuaca, dan Sistem">
</p>

## Download

| Komputer | Unduhan |
|---|---|
| **Windows 10/11** (64-bit) | [KcgNotch-Rust-0.4.0-windows-x64.exe](https://github.com/forrealss/kcg-notch-rust/releases/download/v0.4.0/KcgNotch-Rust-0.4.0-windows-x64.exe) |
| **Linux** beta, Intel/AMD | [KcgNotch-Rust-0.4.0-linux-x64.tar.gz](https://github.com/forrealss/kcg-notch-rust/releases/download/beta-v0.4.0/KcgNotch-Rust-0.4.0-linux-x64.tar.gz) |
| **Linux** beta, ARM | [KcgNotch-Rust-0.4.0-linux-arm64.tar.gz](https://github.com/forrealss/kcg-notch-rust/releases/download/beta-v0.4.0/KcgNotch-Rust-0.4.0-linux-arm64.tar.gz) |
| **macOS 11** ke atas beta, Intel dan Apple Silicon | [KcgNotch-Rust-0.4.0-macos.zip](https://github.com/forrealss/kcg-notch-rust/releases/download/beta-v0.4.0/KcgNotch-Rust-0.4.0-macos.zip) |

Versi lain dan sidik SHA-256-nya ada di halaman [Releases](../../releases). Versi berikutnya ditawarkan dari dalam aplikasi.

## Dibanding versi C#

Tampilan, setelan, dan kelakuan kedua versi dibuat sama. Yang paling terasa bedanya ukuran dan RAM. Pilih versi Rust bila ingin yang ringan, dan versi C# bila butuh pembaca layar.

| | C# 1.8.0 | Rust 0.4.0 |
|---|---|---|
| Dibuat dengan | C#, .NET 10, dan WPF | Rust dan Direct2D |
| Unduhan untuk Windows | pemasang 64 MB | satu `.exe` 5 MB, tanpa dipasang |
| Setelah terpasang | 227 MB, 362 berkas | 5 MB, satu berkas |
| RAM, hanya notch | **158 MB** | **32 MB** |
| RAM, hanya notch, sesudah Spotlight dipakai | **233 MB** | **72 MB** |
| RAM, dengan Dock, bar atas, Stage Manager, dan tiga widget | **195 MB** | **66 MB** |
| Ketiga keadaan itu di Task Manager | 43, 81, dan 59 MB | 5, 19, dan 18 MB |
| Notch muncul setelah dibuka | 1,0 detik | 0,06 detik |
| CPU saat didiamkan | paling banyak 0,7% dari satu core | paling banyak 0,5% dari satu core |
| Sistem | Windows, dan beta untuk Linux | Windows, dan beta untuk Linux dan macOS |
| Halaman notch, jenis widget, dan bahasa | 22, 17, dan 5 | sama |

RAM, waktu buka, dan CPU diukur di mesin yang sama: Windows Server 2025 milik GitHub, tanpa kartu grafis, dengan [`uji/banding.ps1`](uji/banding.ps1). Angka RAM-nya termasuk pustaka Windows yang dipakai bersama aplikasi lain, sedangkan Task Manager hanya menghitung yang milik aplikasinya sendiri. Di laptopmu angkanya bisa berbeda.

**Hanya ada di versi C#:** nama tombol untuk pembaca layar, dan petunjuk tombol saat dipilih dengan keyboard.

**Hanya ada di versi Rust:** macOS (beta), cahaya malam di Pusat Kontrol, serta tanda mic, kamera, panggilan, dan layar yang dibagikan di bar atas.

**Pindah dari versi C#?** Keduanya bisa dipasang berdampingan, tetapi buka salah satu saja supaya notch-nya tidak bertumpuk. Datanya terpisah. Setelan bisa dibawa lewat kode atau berkas di **Pengaturan → Umum**; tugas, catatan, kunci API, kalender langganan, dan sambungan Claude Code perlu dimasukkan lagi, dan cadangan dari versi C# belum bisa dipulihkan di sini.

## Cara pakai

Di Linux dan macOS, lihat dulu [cara memasangnya](#linux-dan-macos-beta). Di Windows:

1. Taruh file `.exe`-nya di folder tetap, misalnya `Dokumen\KCG Notch`, lalu klik dua kali. Tidak ada yang perlu dipasang.
2. Programnya belum bertanda tangan digital, jadi SmartScreen bisa menampilkan *"Windows protected your PC"*: klik **More info → Run anyway**.
3. Saat pertama dibuka, ada perkenalan empat langkah untuk memilih bahasa, susunan, dan tampilannya, lalu tur singkat.
4. Notch muncul di **tengah atas layar utama**. Arahkan mouse ke sana untuk membukanya.

<p align="center"><img src="docs/gambar/perkenalan.png" width="640" alt="Langkah ketiga perkenalan: memilih tema, warna aksen, dan gaya notch, dengan contohnya di atas"></p>

| Ingin | Caranya |
|---|---|
| Notch tetap terbuka | Klik ikon pin di kanan atas |
| Pindah halaman | Klik ikon di baris atas |
| Membuka Pengaturan | Klik ikon roda gigi, atau klik kanan ikon KCG Notch di dekat jam |
| Jalan sendiri saat laptop menyala | **Pengaturan → Umum → Mulai saat masuk Windows** |
| Mengulang perkenalan atau turnya | **Pengaturan → Umum → Pengenalan** |
| Menutup aplikasi | Klik kanan ikon KCG Notch di dekat jam → **Tutup KCG Notch** |

Kalau file `.exe`-nya dipindah, matikan lalu nyalakan lagi **Mulai saat masuk Windows**.

## Linux dan macOS (beta)

Kodenya sama dengan versi Windows, dengan lapisan sistem sendiri. Setiap perubahan dijalankan dan diuji di mesin milik GitHub: Ubuntu, GNOME di Wayland, dan macOS 15. Tetapi versi ini **belum pernah dicoba di komputer sungguhan**, termasuk MacBook bertakik dan desktop KDE. Kalau ada yang aneh, tulis di [Issues](../../issues).

Unduhannya 5 sampai 8 MB. Di mesin uji, RAM-nya sekitar 30 MB di Linux dan 85 MB di macOS, yang sebagian besar pustaka bersama milik macOS.

### Linux

```sh
tar xzf KcgNotch-Rust-0.4.0-linux-x64.tar.gz
./kcgnotch/pasang.sh
```

Pemasangannya hanya untuk pengguna ini, tanpa `sudo`. Bukanya dari menu aplikasi, menghapusnya dengan `./kcgnotch/pasang.sh --hapus`.

KCG Notch memakai X11. Di Wayland ia berjalan lewat XWayland, jadi letak mouse, pintasan global, dan jendela aplikasi hanya terbaca selama jendela XWayland yang dipakai. Di GNOME, ikonnya di panel butuh ekstensi AppIndicator (sudah ada di Ubuntu).

Sebagian fitur memakai program yang biasanya sudah terpasang. Yang tidak ada hanya mematikan fiturnya sendiri:

| Untuk | Yang dipakai |
|---|---|
| Cuaca, lirik, Tanya AI, pembaruan | `curl` |
| Volume dan perangkat suara | PipeWire atau PulseAudio (`pactl`) |
| Wi-Fi, hotspot, Bluetooth | NetworkManager, BlueZ |
| Menyimpan kunci API | GNOME Keyring atau KWallet |
| Menyalin teks dari layar | `tesseract-ocr` |
| Ucapan | `speech-dispatcher` atau `espeak-ng` |
| Pratinjau PDF dan video | `poppler-utils`, `mpv` |
| Dialog memilih berkas | `zenity` atau `kdialog`, atau portal desktopnya |

### macOS

1. Buka berkas zip-nya, lalu pindahkan **KCG Notch** ke folder **Applications**.
2. Programnya belum ditandatangani Apple, jadi saat pertama dibuka macOS menolaknya. Buka **Pengaturan Sistem → Privasi & Keamanan**, lalu klik **Buka Juga**.
3. Ikonnya ada di bar menu. Klik kanan untuk membuka Pengaturan atau menutupnya.

Izin diminta hanya saat fiturnya dipakai: Perekaman Layar untuk tangkapan layar, Aksesibilitas untuk tempel langsung, Lokasi untuk nama jaringan Wi-Fi, serta Kamera dan Bluetooth.

### Yang berbeda dari versi Windows

| | Linux | macOS |
|---|---|---|
| Dock, bar atas, Stage Manager | ada; panel bawaan desktopnya tetap tampil | tidak ada, karena milik macOS tidak bisa diganti |
| Notifikasi aplikasi lain | yang datang sejak KCG Notch berjalan | tidak dibuka macOS untuk aplikasi lain |
| Pratinjau berkas dengan tombol spasi | hanya dari notch dan rak | hanya dari notch dan rak |
| Cast, ikon tersembunyi, dan menu aplikasi lain di bar atas | tidak ada | tidak ada |
| Mengganti indikator volume bawaan | hanya bila desktopnya belum punya | tidak bisa |
| Cahaya malam di Pusat Kontrol | Night Light milik GNOME, Cinnamon, atau KDE Plasma | Night Shift |
| Tanda mic, kamera, dan panggilan di bar atas | belum ada | belum ada |
| Mata di notch terpejam saat kata sandi diketik | tidak, karena jenis kolom di aplikasi lain tidak terbaca | ada |

## Isinya

**Notch tertutup.** Kedua sisi dan tengahnya bisa diisi jam, tanggal, baterai, CPU, RAM, suhu, GPU, air minum, atau jumlah tugas. Di tengah juga tampil lirik atau judul lagu, timer, dan waktu salat yang sudah dekat.

<p align="center"><img src="docs/gambar/notch.png" width="640" alt="Notch tertutup dengan jam, sampul lagu, baris lirik, dan persen baterai"></p>

**Mata di notch.** Selama tengahnya kosong, di sana bisa tampil sepasang mata yang melirik kursor, berkedip, dan terpejam saat kamu mengetik kata sandi. Bawaannya mati, sama seperti di versi C#. Nyalakan di **Pengaturan → Bilah tertutup → Mata**.

<p align="center"><img src="docs/gambar/mata.png" width="720" alt="Tiga notch: mata bersinar yang melirik ke kiri, mata terpejam, dan mata gaya klasik"></p>

### Halaman

| | |
|---|---|
| **Beranda**<br><img src="docs/gambar/beranda.png" alt="Beranda: jam besar, tanggal, dan lagu yang diputar"> | **Hari ini**: acara, tugas, notifikasi, dan dua widget pilihan<br><img src="docs/gambar/hari-ini.png" alt="Hari ini: cuaca, jadwal salat, acara pekan ini, dan notifikasi terbaru"> |
| **Pusat Kontrol**, dengan daftar Wi-Fi, Bluetooth, suara, dan proyeksi<br><img src="docs/gambar/pusat-kontrol.png" alt="Pusat Kontrol: Wi-Fi, Bluetooth, mode gelap, kecerahan, volume, dan lainnya"> | **Cari** aplikasi, berkas, hitungan, kurs mata uang, dan setelan<br><img src="docs/gambar/cari.png" alt="Hasil pencarian aplikasi, halaman, berkas, dan web"> |
| **Musik** dengan lirik yang menyala mengikuti lagu, dari [LRCLIB](https://lrclib.net)<br><img src="docs/gambar/musik.png" alt="Halaman Musik: sampul, lirik karaoke, tombol putar, dan posisi lagu"> | **Waktu**: timer, Pomodoro, stopwatch<br><img src="docs/gambar/waktu.png" alt="Pomodoro dengan kotak-kotak yang terisi tiap menit"> |
| **Tugas** dari kalimat biasa, misalnya `rapat besok jam 10`<br><img src="docs/gambar/tugas.png" alt="Daftar tugas yang dikelompokkan menurut harinya"> | **Catatan**, yang bisa ditempel di desktop<br><img src="docs/gambar/catatan.png" alt="Daftar catatan di kiri dan isinya di kanan"> |
| **Kalender** dengan hari libur, langganan, dan impor `.ics`<br><img src="docs/gambar/kalender.png" alt="Kalender sebulan dengan acara hari yang dipilih"> | **Rak**: berkas sementara dan riwayat yang disalin<br><img src="docs/gambar/rak.png" alt="Teks dan gambar yang pernah disalin, serta berkas di rak"> |
| **Tanya AI** dan **Terjemahan**, dengan kunci API-mu sendiri<br><img src="docs/gambar/tanya-ai.png" alt="Jawaban AI dengan potongan kode dan daftar"> | **Salat** dengan jadwal metode Kemenag dan pengingat<br><img src="docs/gambar/salat.png" alt="Jadwal salat hari ini dengan lintasan matahari"> |
| **Cuaca** dari [Open-Meteo](https://open-meteo.com)<br><img src="docs/gambar/cuaca.png" alt="Cuaca sekarang, per jam, dan sepekan"> | **Air minum**<br><img src="docs/gambar/air-minum.png" alt="Target minum harian dan grafik sepekan"> |
| **Pengingat** berulang dari kalimat biasa<br><img src="docs/gambar/pengingat.png" alt="Daftar pengingat berulang"> | **Keuangan**, dengan ekspor CSV<br><img src="docs/gambar/keuangan.png" alt="Pemasukan dan pengeluaran bulan ini"> |
| **Sistem**: beban, suhu, GPU, dan kipas<br><img src="docs/gambar/sistem.png" alt="Beban dan suhu CPU, GPU, RAM, serta baterai"> | **Gaya kaca** dengan jadwal salat bergaya cincin<br><img src="docs/gambar/kaca.png" alt="Notch dengan latar kaca buram dan hitung mundur salat"> |

Ada juga **Notifikasi** Windows, **Ngoding** (status Claude Code, termasuk saat ia menunggu izin), **Prompter** naskah berjalan, dan **Kamera warna** yang menyebut nama warna di depan kamera.

### Spotlight

Kolom cari di tengah layar, dibuka dengan `Alt+Spasi` (di Linux `Ctrl+Alt+F`, di macOS `Option+Spasi`) atau tombol Mulai di Dock dan bar atas. Di Pengaturan, tombol Windows bisa dipilih untuk membukanya juga.

<p align="center"><img src="docs/gambar/spotlight.png" width="640" alt="Spotlight dengan hasil aplikasi, halaman, folder, dan berkas, serta rincian hasil yang terpilih di kanan"></p>

| Ketik | Yang terjadi dengan Enter |
|---|---|
| `vis cod` | membuka Visual Studio Code; nama berkas dan folder juga ikut dicari |
| `25*48`, `15% dari 80rb`, `100 usd` | hasil hitungan atau kursnya disalin |
| `bluetooth` | halamannya di pengaturan sistem terbuka |
| `tugas belanja besok jam 10`, `ingatkan minum obat setiap 2 jam` | tugas atau pengingatnya disimpan |
| `timer 10 menit`, `catat ide baru` | timernya berjalan, catatannya disimpan |
| `github.com` | situsnya terbuka |

Panah kanan melengkapi namanya, dan `Ctrl+Enter` menunjukkan berkasnya di File Explorer. Panah bawah selagi kolomnya kosong menampilkan semua aplikasi, dengan yang disematkan di baris teratas.

### Di desktop

Semuanya mati sampai dinyalakan di Pengaturan.

| | |
|---|---|
| **Dock** seperti macOS: pembesaran, grup, pratinjau jendela, dan paket ikon<br><img src="docs/gambar/dock.png" alt="Dock dengan ikon aplikasi, folder, dan deretan status"> | **Widget**: 17 jenis dalam beberapa ukuran dan warna<br><img src="docs/gambar/widget.png" alt="Widget catatan, tugas, tanggal, jam, dan musik"> |
| **Wallpaper** gradasi, abstrak, foto, atau pola; yang asli selalu bisa dipulihkan<br><img src="docs/gambar/wallpaper.png" alt="Pembuat wallpaper dengan pratinjau dan pilihan palet"> | **Layar siaga** saat laptop didiamkan<br><img src="docs/gambar/layar-siaga.png" alt="Jam besar, cuaca, dan jadwal salat di layar hitam"> |
| **Lirik melayang**, juga sepenuh layar<br><img src="docs/gambar/lirik.png" alt="Lirik melayang dengan latar warna lagu"> | **Stage Manager**: jendela lain berjajar di tepi layar<br><img src="docs/gambar/stage-manager.png" width="220" alt="Pratinjau jendela yang berjajar di tepi kiri layar"> |

Ada juga **bar atas** dengan nama dan menu aplikasi, ikon sistem, serta jam.

**Tanda mic, kamera, dan panggilan.** Selama ada aplikasi yang memakai mic atau kamera, tandanya hijau di bar atas, jadi ketahuan bila ada yang diam-diam mendengarkan. Aplikasinya dikenali sendiri, misalnya Discord, WhatsApp, Zoom, Teams, dan rapat di browser.

<p align="center"><img src="docs/gambar/bar-panggilan.png" width="720" alt="Bar atas dengan kotak merah untuk berhenti membagikan layar, telepon hijau untuk mengakhiri panggilan, lalu tanda kamera dan mic"></p>

| Tanda | Bila diklik |
|---|---|
| Kotak merah | berhenti membagikan layar |
| Telepon hijau, dengan ikon aplikasinya | panggilannya diakhiri |
| Mic hijau | mic dimatikan di Windows, jadi tidak ada aplikasi yang mendengar; tandanya menjadi merah dan tercoret |
| Kamera hijau | melihat aplikasi mana yang memakainya |

Menghentikannya berarti menekan tombol milik aplikasinya sendiri. Bila tombolnya tidak dikenal, misalnya karena bahasanya lain, aplikasinya bisa ditutup dari menu klik kanan tandanya. Bar yang bersembunyi ikut muncul sebentar setiap kali ada tanda baru. Semuanya bisa dimatikan di **Pengaturan → Bar atas**.

Lainnya: tangkapan layar (daerah, layar penuh, atau menyalin teksnya), pratinjau berkas dengan tombol spasi, indikator volume dan kecerahan, serta pintasan keyboard yang bisa direkam ulang.

### Pengaturan

Susunan, nama, dan perilakunya mengikuti versi C#. Tampilannya tersedia dalam bahasa Indonesia, Inggris, Melayu, Rusia, dan Spanyol, mengikuti bahasa Windows atau dipilih sendiri. Semuanya juga bisa dijalankan dengan keyboard: Tab, spasi, dan tombol panah.

Susunannya bisa dibagikan lewat berkas, atau lewat kode yang ditempel di obrolan. Kodenya bisa dipakai bolak-balik dengan versi C#, dan tidak memuat data pribadi.

<p align="center"><img src="docs/gambar/pengaturan.png" width="720" alt="Jendela Pengaturan, bagian Tampilan, dengan pratinjau notch"></p>

Semua gambar memakai data dan ikon contoh.

## Data dan privasi

- Tugas, catatan, dan pengaturan disimpan di `%LOCALAPPDATA%\KCG Notch Rust`, terpisah dari versi C#. Di Linux di `~/.local/share/kcgnotch-rust`, dan di macOS di `~/Library/Application Support/KCG Notch Rust`. Folder lain bisa dipilih dengan `--data <folder>`.
- Jadwal salat dihitung di komputer, tanpa internet.
- Kunci API dan alamat langganan kalender disimpan di Credential Manager Windows, Keychain macOS, atau keyring Linux, tidak di berkas pengaturan.
- Datanya dicadangkan sekali sehari ke satu berkas ZIP, dan 14 yang terakhir disimpan. Kunci API dan alamat langganan kalender tidak ikut. Memulihkan dan mengganti foldernya ada di **Pengaturan → Umum**.
- Tanda mic dan kamera hanya tahu aplikasi mana yang memakainya; suara dan gambarnya tidak pernah dibaca. Selama ada panggilan, yang dibaca dari aplikasi panggilan itu hanya nama tombolnya, dan tidak ada yang dikirim ke mana pun.
- Pembaruan hanya dipasang bila kamu menekan **Perbarui**, dan hanya bila sidik SHA-256 berkasnya sama dengan yang tercatat di GitHub.
- Yang dikirim ke internet:

| Fitur | Yang dikirim |
|---|---|
| Cuaca | nama kota yang dicari dan koordinatnya, ke Open-Meteo |
| Lirik | judul, artis, album, dan durasi lagu, ke LRCLIB; bisa dimatikan |
| Konversi mata uang | permintaan kurs harian ke exchangerate-api.com; angkanya tidak ikut dikirim |
| Cari di web | yang diketik, ke Google, hanya bila baris "di web" yang dipilih |
| Kalender | permintaan ke alamat langganan yang kamu tambahkan, tiap 30 menit |
| Tanya AI dan Terjemahan | pertanyaan atau teksnya, ke penyedia AI yang kamu pilih dengan kuncimu sendiri |
| Pembaruan | permintaan daftar rilis ke GitHub sekali sehari, tanpa data kamu; bisa dimatikan |

## Membangun sendiri

Butuh [Rust](https://rustup.rs) dan Visual Studio Build Tools (C++ dan Windows SDK). Klik dua kali `jalankan.cmd`, atau:

```powershell
cargo build --release
```

Hasilnya `target\release\kcgnotch.exe`. Di Linux dan macOS perintahnya sama dan cukup dengan Rust; di Linux dibutuhkan juga penaut bawaan (`build-essential`), dan di macOS Xcode Command Line Tools.

| Bagian | Isi |
|---|---|
| `src/app.rs` | keadaan aplikasi, lingkaran utama, penggambaran notch, perintah |
| `src/pages/` | tampilan tiap halaman |
| `src/options/` | jendela Pengaturan |
| `src/parts/` | fitur yang berdiri sendiri: halaman tambahan, Spotlight, Dock, bar, widget, lirik, dan lainnya |
| `src/core/` | logika tanpa tampilan: salat, cuaca, lirik, tugas, timer, catatan |
| `src/win/` | hubungan ke Windows: jendela, suara, kecerahan, musik, jaringan, tray |
| `src/unix/` | hubungan ke Linux (`linux/`) dan macOS (`mac/`), dengan nama fungsi yang sama seperti `src/win/` |
| `src/gfx/`, `src/ui.rs` | mesin gambar dan blok bangun tampilan |

Tampilannya dilukis Direct2D perangkat lunak di Windows, dan [tiny-skia](https://github.com/linebender/tiny-skia) di Linux dan macOS. Kartu grafis sengaja tidak dipakai, karena drivernya saja memakan puluhan MB di setiap proses yang membukanya.

### Tes

```powershell
cargo test
```

| Tes tambahan | Perintah |
|---|---|
| Open-Meteo dan LRCLIB sungguhan | `cargo test online -- --ignored` |
| Volume, kecerahan, dan mulai saat masuk Windows; diubah sekejap lalu dikembalikan | `cargo test laptop -- --ignored` |
| Memotret semua halaman dengan data contoh | isi `KCGNOTCH_FOTO` dengan folder tujuan, lalu `cargo test foto` |

Di GitHub Actions, semua tes dijalankan di Windows, Linux, dan macOS. Programnya juga dibuka sungguhan di ketiganya, dicoba dengan mouse dan keyboard tiruan, lalu dipotret (`uji/windows.ps1`, `uji/linux.sh`, dan `uji/mac.sh`). Setiap rilis dicoba sekali lagi sebagai pembaruan dari rilis sebelumnya.

Jadwal salatnya diuji terhadap 20 jadwal resmi Kemenag: selisihnya paling banyak satu menit, atau dua menit untuk waktu terbit di dataran tinggi.

### Merilis

Naikkan `version` di `Cargo.toml` dan tautan di bagian [Download](#download), lalu push tag-nya. GitHub Actions menjalankan tes, membangun, dan menerbitkannya.

```powershell
git tag v0.4.0
git push origin v0.4.0
```

Versi Linux dan macOS diterbitkan tersendiri sebagai prarilis, dengan tag `beta-v0.4.0`. Isi pesan commit yang ditandai menjadi daftar perubahan di catatan rilisnya.

## Asal-usul

Rancangan, ikon, dan data ujinya berasal dari [versi C#](https://github.com/forrealss/kcgnotch), yang dulu bernama HanzDeck, oleh hanzhighmekaniq. Salinan lama kode C#-nya ada di branch [`csharp`](../../tree/csharp). Lisensi pustaka Rust yang dipakai ada di [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
