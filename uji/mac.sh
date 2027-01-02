#!/bin/bash
# Menjalankan KCG Notch sungguhan di mesin macOS, mencobanya dengan mouse tiruan, lalu memotret layarnya.
#   uji/mac.sh <program> <folder foto>
# Data pengguna tidak disentuh: semuanya di folder sementara.
set -u
exe=$(cd "$(dirname "$1")" && pwd)/$(basename "$1"); mkdir -p "$2"; out=$(cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
gagal=0
cek() { if eval "$2"; then echo "lulus: $1"; else echo "GAGAL: $1"; gagal=$((gagal + 1)); fi; }
foto() { screencapture -x "$out/$1.png"; }
temp=$(mktemp -d); data=$temp/data
swiftc -O "$here/mouse.swift" -o "$temp/mouse" || exit 1
ke() { "$temp/mouse" ke "$1" "$2"; sleep "${3:-0.3}"; }
klik() { "$temp/mouse" klik "$1" "$2"; sleep "${3:-0.6}"; }
layar=$(osascript -l JavaScript -e 'ObjC.import("AppKit"); const s = $.NSScreen.mainScreen; [s.frame.size.width, s.frame.size.height, s.backingScaleFactor].join(" ")')
read -r lebar tinggi skala <<< "$layar"
echo "layar ${lebar}x${tinggi}, skala ${skala}, macOS $(sw_vers -productVersion), $(uname -m)"
tengah=$((lebar / 2))
"$temp/mouse" latar; sleep 2

mulai() { "$exe" --data "$data" "$@" > "$out/keluaran.txt" 2>&1 & pid=$!; }
hidup() { kill -0 "$pid" 2> /dev/null; }
tutup() { "$exe" --tutup --data "$data"; kode=$?; wait "$pid" 2> /dev/null; }

mulai; sleep 5
cek "programnya jalan" hidup
foto 01-perkenalan
tutup
cek "bisa ditutup dari luar" '[ "$kode" = 2 ] && ! hidup'
cek "setelannya tersimpan" '[ -s "$data/pengaturan.json" ]'

mulai; sleep 5
foto 02-tertutup
bar=$(osascript -l JavaScript -e 'ObjC.import("AppKit"); const s = $.NSScreen.mainScreen; Math.round(s.frame.size.height - s.visibleFrame.origin.y - s.visibleFrame.size.height)')
ke "$tengah" $((bar + 8)) 1.8; foto 03-beranda
n=10
for geser in -250 -220 -190 -160 -130 -100 -70 -40 -10 20 50; do
  klik $((tengah + geser)) $((bar + 20)) 0.8; foto "$n-halaman"; n=$((n + 1))
done
ke "$tengah" $((tinggi - 200)) 1.5; foto 30-tertutup-lagi
# Pintasan global membuka Spotlight, dan ketikannya sampai ke kolomnya.
"$temp/mouse" spasi; sleep 1.5; foto 31-spotlight; "$temp/mouse" ketik '12*12'; sleep 1.5; foto 33-spotlight-hasil
# Salinan dari KCG Notch terbaca aplikasi lain, dan sebaliknya.
"$temp/mouse" enter; sleep 1
cek "hasil hitungannya tersalin" '[ "$(pbpaste)" = 144 ]'
"$temp/mouse" spasi; sleep 1; "$temp/mouse" ketik 'todo beli beras'; sleep 1; "$temp/mouse" enter; sleep 1
cek "perintahnya tersimpan" 'grep -q "Beli beras" "$data/tugas.json"'
"$temp/mouse" spasi; sleep 1; "$temp/mouse" bawah; sleep 2.5; "$temp/mouse" bawah; sleep 0.5; foto 34-spotlight-aplikasi
# Dua kali Esc menutupnya: kembali ke kolomnya, lalu tutup. Yang diketik sesudahnya tidak lagi sampai ke sana.
"$temp/mouse" esc; sleep 0.5; "$temp/mouse" esc; sleep 0.8; foto 35-spotlight-tertutup
printf 'teks dari aplikasi lain' | pbcopy; sleep 1.5
ke "$tengah" $((tinggi - 200)) 1; ke "$tengah" $((bar + 8)) 1.6; klik $((tengah - 275)) $((bar + 20)) 1; foto 32-salinan
ke "$tengah" $((tinggi - 200)) 1
cek "masih jalan setelah semua halaman dibuka" hidup
cat "$data/galat.txt" 2> /dev/null | head -40

if hidup; then
  a=$(ps -o cputime= -p "$pid"); sleep 10; b=$(ps -o cputime= -p "$pid")
  echo "RAM $(($(ps -o rss= -p "$pid") / 1024)) MB, waktu prosesor $a lalu $b sesudah 10 detik diam"
  footprint "$pid" 2> /dev/null | grep -m1 -i footprint
fi
tutup

# Jendela Pengaturan, langsung di salah satu bagiannya.
mulai --buka Tampilan; sleep 5
foto 41-pengaturan
klik $((tengah - 340)) $((bar + 130)) 0.5; "$temp/mouse" ketik 'salat'; sleep 1; foto 42-cari-pengaturan
cek "Pengaturan tidak membuatnya berhenti" hidup
cat "$data/galat.txt" 2> /dev/null | head -40
tutup
echo "$gagal yang gagal"
exit "$gagal"
