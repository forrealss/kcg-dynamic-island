#!/bin/bash
# Menjalankan perintah ini, lalu menulis keluarannya sebagai anotasi: lapor.sh <judul> <perintah>...
judul=$1; shift
"$@" 2>&1 | tee laporan.txt
kode=${PIPESTATUS[0]}
text=$(head -c 30000 laporan.txt)
text="${text//'%'/'%25'}"; text="${text//$'\r'/}"; text="${text//$'\n'/'%0A'}"
echo "::$([ "$kode" = 0 ] && echo notice || echo error) title=$judul::$text"
exit "$kode"
