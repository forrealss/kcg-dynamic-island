#!/bin/bash
# Mengirim beberapa foto dalam satu lembar lewat anotasi:
#   foto.sh <folder> <nama lembar> <potongan dari tengah atas, misalnya 900x430, atau -> <kolom> <lebar tiap foto> <awal nama foto>...
sini=$(cd "$(dirname "$0")" && pwd)
cd "$1" || exit 0
nama=$2 potong=$3 kolom=$4 lebar=$5; shift 5
gambar() { if command -v magick > /dev/null; then magick "$@"; else convert "$@"; fi; }
jajar() { if command -v magick > /dev/null; then magick montage "$@"; else montage "$@"; fi; }
crop=(); [ "$potong" = - ] || crop=(-gravity north -crop "$potong+0+0" +repage)
rm -rf lembar; mkdir lembar; n=100
for awal in "$@"; do
  for f in "$awal"*.png; do
    [ -f "$f" ] && gambar "$f" "${crop[@]}" -resize "${lebar}x" "lembar/$n.png" && n=$((n + 1))
  done
done
[ "$n" -gt 100 ] || exit 0
jajar lembar/*.png -tile "${kolom}x" -geometry +4+4 -background '#303030' lembar.png
# Satu langkah memuat paling banyak 29 potong; seluruh pekerjaannya 50, jadi yang mengirim tiga lembar memperkecil BATAS-nya.
for mutu in 60 45 35 25 15 8; do
  gambar lembar.png -quality $mutu lembar.webp
  [ "$(wc -c < lembar.webp)" -lt "${BATAS:-55000}" ] && break
done
base64 < lembar.webp | tr -d '\n' | perl "$sini/kirim.pl" "foto $nama"
