#!/bin/bash
# Menjalankan perintah ini, lalu mengirim keluarannya sebagai anotasi: lapor.sh <judul> <perintah>...
judul=$1; shift
"$@" 2>&1 | tee laporan.txt
kode=${PIPESTATUS[0]}
perl "$(dirname "$0")/kirim.pl" "$judul" < laporan.txt
exit "$kode"
