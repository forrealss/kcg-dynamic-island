#!/bin/bash
# Mencoba arsip yang akan diunduh pengguna: dibongkar, dipasang, dijalankan sebentar, lalu ditutup dari luar.
#   uji/kemasan.sh <linux-x64|linux-arm64|macos> <folder hasil kemas.sh>
set -eu
nama=$1; cd "$2"
temp=$(mktemp -d); data=$temp/data
case $nama in
  linux-*)
    export HOME=$temp
    unset XDG_DATA_HOME XDG_CONFIG_HOME
    tar -C "$temp" -xzf KcgNotch-Rust-*-"$nama".tar.gz
    "$temp/kcgnotch/pasang.sh"
    exe=$temp/.local/bin/kcgnotch-rust
    cmp "$exe" kcgnotch-rust-*-"$nama"
    echo "pustaka yang dibutuhkan:"; ldd "$exe"
    xvfb-run -a "$exe" --data "$data" &
    ;;
  macos)
    ditto -x -k KcgNotch-Rust-*-macos.zip "$temp"
    codesign --verify --strict "$temp/KCG Notch.app"
    exe="$temp/KCG Notch.app/Contents/MacOS/kcgnotch"
    cmp "$exe" kcgnotch-rust-*-macos-universal
    lipo -archs "$exe"
    open -n "$temp/KCG Notch.app" --args --data "$data"
    ;;
esac
sleep 10
kode=0; "$exe" --tutup --data "$data" || kode=$?
[ "$kode" = 2 ] || { echo "programnya tidak berjalan (kode $kode)"; exit 1; }
[ -s "$data/pengaturan.json" ]
case $nama in linux-*) "$temp/kcgnotch/pasang.sh" --hapus; [ ! -e "$exe" ] ;; esac
echo "kemasan $nama bisa dipakai"
