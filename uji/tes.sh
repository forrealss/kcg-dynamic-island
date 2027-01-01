#!/bin/bash
# Menjalankan semua tes di Linux dan macOS. Bila ada yang gagal, tiap tes diulang di prosesnya sendiri, lalu hasilnya ditulis
# sebagai anotasi: sebabnya terbaca tanpa membuka log lengkapnya, juga bila satu tes menghentikan seluruh programnya.
set -o pipefail
cargo test --locked 2>&1 | tee hasil.txt && exit 0
exe=$(sed -n 's/.*Running unittests .*(\(.*\)).*/\1/p' hasil.txt)
if [ -n "$exe" ]; then
  "$exe" --list 2> /dev/null | sed -n 's/: test$//p' | while read -r tes; do
    perl -e 'alarm shift; exec @ARGV' 60 "$exe" --exact "$tes" < /dev/null > satu.txt 2>&1 || { echo "== $tes: kode $?"; grep -A6 'panicked at' satu.txt; }
  done > sendiri.txt
fi
text=$(echo "BERSAMA-SAMA"; grep -E -A6 'panicked at|^error(\[|:)|FAILED$|signal|^test result' hasil.txt | head -c 20000; echo; echo "SENDIRI-SENDIRI"; head -c 30000 sendiri.txt)
text="${text//'%'/'%25'}"; text="${text//$'\r'/}"; text="${text//$'\n'/'%0A'}"
echo "::error title=Tes yang gagal::$text"
exit 1
