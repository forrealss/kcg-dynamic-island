#!/bin/sh
# Memasang HanzDeck untuk pengguna ini saja, tanpa sudo: program, ikon, dan pintasannya di ~/.local.
#   ./pasang.sh            memasang atau memperbarui
#   ./pasang.sh --hapus    menghapus programnya; data dan setelan tetap ada
set -eu
here=$(cd "$(dirname "$0")" && pwd)
folder=$HOME/.local/opt/hanzdeck
app=${XDG_DATA_HOME:-$HOME/.local/share}/applications/hanzdeck.desktop
icon=${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps/hanzdeck.png
link=$HOME/.local/bin/hanzdeck

if [ "${1:-}" = --hapus ]; then
    [ -x "$folder/hanzdeck" ] && { "$folder/hanzdeck" --tutup || true; }
    rm -f "$app" "$icon" "$link" "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/hanzdeck.desktop" "$folder/hanzdeck"
    rmdir "$folder" 2> /dev/null || true
    echo "HanzDeck sudah dihapus. Datanya masih ada di ${XDG_DATA_HOME:-$HOME/.local/share}/hanzdeck-rust."
    exit 0
fi

command -v curl > /dev/null || echo "Catatan: pasang curl supaya cuaca, lirik, dan Tanya AI bisa dipakai."
mkdir -p "$folder" "$(dirname "$app")" "$(dirname "$icon")" "$(dirname "$link")"
[ -x "$folder/hanzdeck" ] && { "$folder/hanzdeck" --tutup || true; }
# Ditulis di sebelahnya dulu, lalu ditukar sekaligus.
cp "$here/hanzdeck" "$folder/hanzdeck.baru"
chmod 755 "$folder/hanzdeck.baru"
mv -f "$folder/hanzdeck.baru" "$folder/hanzdeck"
cp "$here/hanzdeck.png" "$icon"
ln -sf "$folder/hanzdeck" "$link"
sed "s|@PROGRAM@|$folder/hanzdeck|" "$here/hanzdeck.desktop" > "$app"
command -v update-desktop-database > /dev/null && update-desktop-database "$(dirname "$app")" > /dev/null 2>&1 || true
echo "Selesai. Buka HanzDeck dari menu aplikasi, atau jalankan: $link"
