#!/bin/bash
# Menjalankan semua tes. Bila ada yang gagal, yang gagal diulang di prosesnya sendiri dan sebabnya dikirim sebagai anotasi.
# Bila seluruh programnya berhenti mendadak, semuanya diulang satu per satu.
set -o pipefail
cargo test --locked 2>&1 | tee hasil.txt && exit 0
exe=$(sed -n 's/.*Running unittests .*(\(.*\)).*/\1/p' hasil.txt | tr '\\' /)
jaga() { if command -v timeout > /dev/null; then timeout 60 "$@"; else perl -e 'alarm shift; exec @ARGV' 60 "$@"; fi; }
{
  grep -E '^error|^test result|signal' hasil.txt
  grep -A4 '^error' hasil.txt | head -80
  gagal=$(sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' hasil.txt | tr -d '\r')
  if [ -n "$exe" ]; then
    [ -n "$gagal" ] || gagal=$("$exe" --list 2> /dev/null | sed -n 's/: test$//p' | tr -d '\r')
    for tes in $gagal; do
      jaga "$exe" --exact "$tes" < /dev/null > satu.txt 2>&1 && { echo "== $tes: lulus bila sendirian"; grep -A3 "^thread '$tes' panicked" hasil.txt; continue; }
      echo "== $tes: kode $?"
      grep -a -A6 'panicked at' satu.txt | cut -c1-600
    done
  fi
} > ringkas.txt
perl "$(dirname "$0")/kirim.pl" "Tes yang gagal" < ringkas.txt
exit 1
