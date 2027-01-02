#!/bin/sh
# Memasang KCGNotch untuk pengguna ini saja, tanpa sudo: program, ikon, dan pintasannya di ~/.local.
#   ./pasang.sh            memasang atau memperbarui
#   ./pasang.sh --hapus    menghapus programnya; data dan setelan tetap ada
set -eu
here=$(cd "$(dirname "$0")" && pwd)
share=${XDG_DATA_HOME:-$HOME/.local/share}
exe=$HOME/.local/opt/kcgnotch/kcgnotch
link=$HOME/.local/bin/kcgnotch
# Di desktop aplikasinya tetap dikenal sebagai "hanzdeck", nama lamanya, sama seperti di dalam programnya.
app=$share/applications/hanzdeck.desktop
icon=$share/icons/hicolor/256x256/apps/hanzdeck.png
auto=${XDG_CONFIG_HOME:-$HOME/.config}/autostart/hanzdeck.desktop
# Pemasangan dari sebelum berganti nama.
old=$HOME/.local/opt/hanzdeck/hanzdeck
oldlink=$HOME/.local/bin/hanzdeck

# Menutup program ini bila sedang berjalan, lalu membuangnya beserta foldernya.
buang() {
    [ -x "$1" ] || return 0
    "$1" --tutup || true
    rm -f "$1"
    rmdir "$(dirname "$1")" 2> /dev/null || true
}

if [ "${1:-}" = --hapus ]; then
    buang "$exe"
    buang "$old"
    rm -f "$app" "$icon" "$link" "$oldlink" "$auto"
    echo "KCGNotch sudah dihapus. Datanya masih ada di $share, di folder kcgnotch atau hanzdeck-rust."
    exit 0
fi

command -v curl > /dev/null || echo "Catatan: pasang curl supaya cuaca, lirik, dan Tanya AI bisa dipakai."
mkdir -p "$(dirname "$exe")" "$(dirname "$app")" "$(dirname "$icon")" "$(dirname "$link")"
[ -x "$exe" ] && { "$exe" --tutup || true; }
# Ditulis di sebelahnya dulu, lalu ditukar sekaligus.
cp "$here/kcgnotch" "$exe.baru"
chmod 755 "$exe.baru"
mv -f "$exe.baru" "$exe"
cp "$here/kcgnotch.png" "$icon"
ln -sf "$exe" "$link"
sed "s|@PROGRAM@|$exe|" "$here/kcgnotch.desktop" > "$app"
buang "$old"
rm -f "$oldlink"
if [ -f "$auto" ]; then sed -i "s|$old|$exe|; s|^Name=.*|Name=KCGNotch|" "$auto"; fi
command -v update-desktop-database > /dev/null && update-desktop-database "$(dirname "$app")" > /dev/null 2>&1 || true
echo "Selesai. Buka KCGNotch dari menu aplikasi, atau jalankan: $link"
