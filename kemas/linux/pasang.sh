#!/bin/sh
# Memasang KCG Notch untuk pengguna ini saja, tanpa sudo: program, ikon, dan pintasannya di ~/.local.
# Semuanya bernama kcgnotch-rust, jadi bisa dipasang berdampingan dengan versi C#.
#   ./pasang.sh            memasang atau memperbarui
#   ./pasang.sh --hapus    menghapus programnya; data dan setelan tetap ada
set -eu
here=$(cd "$(dirname "$0")" && pwd)
nama=kcgnotch-rust
share=${XDG_DATA_HOME:-$HOME/.local/share}
folder=$HOME/.local/opt/$nama
exe=$folder/$nama
app=$share/applications/$nama.desktop
icon=$share/icons/hicolor/256x256/apps/$nama.png
link=$HOME/.local/bin/$nama

if [ "${1:-}" = --hapus ]; then
    [ -x "$exe" ] && { "$exe" --tutup || true; }
    rm -f "$app" "$icon" "$link" "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/$nama.desktop" "$exe"
    rmdir "$folder" 2> /dev/null || true
    echo "KCG Notch sudah dihapus. Datanya masih ada di $share/$nama."
    exit 0
fi

command -v curl > /dev/null || echo "Catatan: pasang curl supaya cuaca, lirik, dan Tanya AI bisa dipakai."
mkdir -p "$folder" "$(dirname "$app")" "$(dirname "$icon")" "$(dirname "$link")"
[ -x "$exe" ] && { "$exe" --tutup || true; }
# Ditulis di sebelahnya dulu, lalu ditukar sekaligus.
cp "$here/kcgnotch" "$exe.baru"
chmod 755 "$exe.baru"
mv -f "$exe.baru" "$exe"
cp "$here/kcgnotch.png" "$icon"
ln -sf "$exe" "$link"
sed "s|@PROGRAM@|$exe|" "$here/kcgnotch.desktop" > "$app"
command -v update-desktop-database > /dev/null && update-desktop-database "$(dirname "$app")" > /dev/null 2>&1 || true
echo "Selesai. Buka KCG Notch dari menu aplikasi, atau jalankan: $link"
