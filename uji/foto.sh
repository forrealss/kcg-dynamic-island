#!/bin/bash
# Menulis foto sebagai anotasi GitHub supaya bisa dilihat tanpa mengunduh apa pun: foto.sh <folder> <nama pekerjaan>
# Satu langkah paling banyak 10 anotasi, jadi fotonya disusun berjajar dulu.
cd "$1" || exit 0
ls *.png > /dev/null 2>&1 || exit 0
n=0
for kelompok in $(ls *.png | xargs -n 2 | tr ' ' ','); do
  montage ${kelompok//,/ } -tile 1x -geometry 1000x+0+4 -background '#202020' "lembar-$n.webp" 2> /dev/null
  mogrify -quality "${MUTU:-38}" "lembar-$n.webp"
  isi=$(base64 -w0 "lembar-$n.webp")
  if [ "${#isi}" -lt 64000 ]; then echo "::notice title=foto $2 ${kelompok}::$isi"; else echo "terlalu besar: $kelompok ${#isi}"; fi
  n=$((n + 1)); [ "$n" -ge 9 ] && break
done
exit 0
