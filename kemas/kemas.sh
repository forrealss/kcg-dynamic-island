#!/bin/bash
# Membangun dan mengemas: kemas.sh <linux-x64|linux-arm64|macos> <versi> <folder hasil>
# Hasilnya satu arsip untuk diunduh pengguna, dan satu berkas program polos untuk pembaruan otomatis.
set -euo pipefail
nama=$1; versi=$2; out=$3; mkdir -p "$out"; out=$(cd "$out" && pwd)
cd "$(dirname "$0")/.."
case $nama in
  linux-*)
    cargo build --release --locked
    isi=$(mktemp -d)/hanzdeck; mkdir -p "$isi"
    cp target/release/hanzdeck kemas/linux/pasang.sh kemas/linux/hanzdeck.desktop aset/hanzdeck.png THIRD-PARTY-NOTICES.txt "$isi/"
    chmod 755 "$isi/hanzdeck" "$isi/pasang.sh"
    tar -C "$(dirname "$isi")" -czf "$out/HanzDeck-Rust-$versi-$nama.tar.gz" hanzdeck
    cp target/release/hanzdeck "$out/hanzdeck-$versi-$nama"
    ;;
  macos)
    export MACOSX_DEPLOYMENT_TARGET=11.0
    for t in aarch64-apple-darwin x86_64-apple-darwin; do
      rustup target add "$t"
      cargo build --release --locked --target "$t"
    done
    app=$(mktemp -d)/HanzDeck.app; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    lipo -create -output "$app/Contents/MacOS/hanzdeck" target/{aarch64,x86_64}-apple-darwin/release/hanzdeck
    sed "s/@VERSI@/$versi/" kemas/mac/Info.plist > "$app/Contents/Info.plist"
    cp THIRD-PARTY-NOTICES.txt "$app/Contents/Resources/"
    gambar=$(mktemp -d)/hanzdeck.iconset; mkdir -p "$gambar"
    for s in 16 32 128 256; do sips -z $s $s aset/hanzdeck.png --out "$gambar/icon_${s}x$s.png" > /dev/null; done
    cp "$gambar/icon_32x32.png" "$gambar/icon_16x16@2x.png"; cp "$gambar/icon_256x256.png" "$gambar/icon_128x128@2x.png"
    iconutil -c icns "$gambar" -o "$app/Contents/Resources/hanzdeck.icns"
    # Tanda tangan seadanya: tanpa itu, Mac dengan Apple Silicon menolak menjalankannya.
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    ditto -c -k --keepParent "$app" "$out/HanzDeck-Rust-$versi-macos.zip"
    cp "$app/Contents/MacOS/hanzdeck" "$out/hanzdeck-$versi-macos-universal"
    ;;
  *) echo "tidak dikenal: $nama"; exit 2 ;;
esac
ls -l "$out"
