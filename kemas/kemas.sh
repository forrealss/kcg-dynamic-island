#!/bin/bash
# Membangun dan mengemas: kemas.sh <linux-x64|linux-arm64|macos> <versi> <folder hasil>
# Hasilnya satu arsip untuk diunduh pengguna, dan satu berkas program polos untuk pembaruan otomatis.
set -euo pipefail
nama=$1; versi=$2; out=$3; mkdir -p "$out"; out=$(cd "$out" && pwd)
cd "$(dirname "$0")/.."
case $nama in
  linux-*)
    cargo build --release --locked
    isi=$(mktemp -d)/kcgnotch; mkdir -p "$isi"
    cp target/release/kcgnotch kemas/linux/pasang.sh kemas/linux/kcgnotch.desktop aset/kcgnotch.png THIRD-PARTY-NOTICES.txt "$isi/"
    chmod 755 "$isi/kcgnotch" "$isi/pasang.sh"
    tar -C "$(dirname "$isi")" -czf "$out/KcgNotch-Rust-$versi-$nama.tar.gz" kcgnotch
    cp target/release/kcgnotch "$out/kcgnotch-rust-$versi-$nama"
    ;;
  macos)
    export MACOSX_DEPLOYMENT_TARGET=11.0
    for t in aarch64-apple-darwin x86_64-apple-darwin; do
      rustup target add "$t"
      cargo build --release --locked --target "$t"
    done
    app=$(mktemp -d)/"KCG Notch.app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    lipo -create -output "$app/Contents/MacOS/kcgnotch" target/{aarch64,x86_64}-apple-darwin/release/kcgnotch
    sed "s/@VERSI@/$versi/" kemas/mac/Info.plist > "$app/Contents/Info.plist"
    cp THIRD-PARTY-NOTICES.txt "$app/Contents/Resources/"
    gambar=$(mktemp -d)/kcgnotch.iconset; mkdir -p "$gambar"
    for s in 16 32 128 256; do sips -z $s $s aset/kcgnotch.png --out "$gambar/icon_${s}x$s.png" > /dev/null; done
    cp "$gambar/icon_32x32.png" "$gambar/icon_16x16@2x.png"; cp "$gambar/icon_256x256.png" "$gambar/icon_128x128@2x.png"
    iconutil -c icns "$gambar" -o "$app/Contents/Resources/kcgnotch.icns"
    # Tanda tangan seadanya: tanpa itu, Mac dengan Apple Silicon menolak menjalankannya.
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    ditto -c -k --keepParent "$app" "$out/KcgNotch-Rust-$versi-macos.zip"
    cp "$app/Contents/MacOS/kcgnotch" "$out/kcgnotch-rust-$versi-macos-universal"
    ;;
  *) echo "tidak dikenal: $nama"; exit 2 ;;
esac
ls -l "$out"
