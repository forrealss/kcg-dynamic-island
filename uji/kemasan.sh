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
    tar -C "$temp" -xzf KCGNotch-*-"$nama".tar.gz
    # Pemasangan dari sebelum aplikasinya berganti nama ikut diganti, bukan berdampingan.
    lama=$temp/.local/opt/hanzdeck/hanzdeck; mulai=$temp/.config/autostart/hanzdeck.desktop
    mkdir -p "$(dirname "$lama")" "$temp/.local/bin" "$(dirname "$mulai")"
    cp "$temp/kcgnotch/kcgnotch" "$lama"; ln -s "$lama" "$temp/.local/bin/hanzdeck"
    printf '[Desktop Entry]\nName=HanzDeck\nExec="%s" --mulai\n' "$lama" > "$mulai"
    "$temp/kcgnotch/pasang.sh"
    [ ! -e "$(dirname "$lama")" ]; [ ! -L "$temp/.local/bin/hanzdeck" ]
    grep -qxF "Exec=\"$temp/.local/opt/kcgnotch/kcgnotch\" --mulai" "$mulai"
    exe=$temp/.local/bin/kcgnotch
    cmp "$exe" kcgnotch-*-"$nama"
    echo "pustaka yang dibutuhkan:"; ldd "$exe"
    xvfb-run -a "$exe" --data "$data" &
    ;;
  macos)
    ditto -x -k KCGNotch-*-macos.zip "$temp"
    codesign --verify --strict "$temp/KCGNotch.app"
    exe=$temp/KCGNotch.app/Contents/MacOS/kcgnotch
    cmp "$exe" kcgnotch-*-macos-universal
    lipo -archs "$exe"
    open -n "$temp/KCGNotch.app" --args --data "$data"
    ;;
esac
sleep 10
kode=0; "$exe" --tutup --data "$data" || kode=$?
[ "$kode" = 2 ] || { echo "programnya tidak berjalan (kode $kode)"; exit 1; }
[ -s "$data/pengaturan.json" ]
case $nama in linux-*) "$temp/kcgnotch/pasang.sh" --hapus; [ ! -e "$exe" ] ;; esac
echo "kemasan $nama bisa dipakai"
