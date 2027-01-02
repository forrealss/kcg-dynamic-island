#!/bin/bash
# Menjalankan KCG Notch di GNOME Shell sungguhan di Wayland, tempat ia berjalan lewat XWayland, lalu memotretnya.
#   uji/gnome.sh <program> <folder foto>
# Butuh gnome-shell, xwayland, python3-gi, dan dbus. Tidak perlu layar atau kartu grafis.
set -u
exe=$(realpath "$1"); out=$(realpath -m "$2"); mkdir -p "$out"
here=$(cd "$(dirname "$0")" && pwd)
if [ -z "${DALAM_BUS:-}" ]; then
  export DALAM_BUS=1 HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d) LANG=C.UTF-8 TZ=Asia/Jakarta XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=GNOME LIBGL_ALWAYS_SOFTWARE=1
  unset DISPLAY WAYLAND_DISPLAY XDG_DATA_HOME XDG_CONFIG_HOME
  exec dbus-run-session -- bash "$0" "$exe" "$out"
fi
gagal=0
cek() { if eval "$2"; then echo "lulus: $1"; else echo "GAGAL: $1"; gagal=$((gagal + 1)); fi; }
gnome-shell --version
# Pemberitahuan GNOME muncul tepat di atas notch-nya, dan pojok layarnya membuka ikhtisar.
gsettings set org.gnome.desktop.notifications show-banners false
gsettings set org.gnome.desktop.interface enable-hot-corners false
gsettings set org.gnome.desktop.screensaver lock-enabled false
gnome-shell --headless --unsafe-mode --virtual-monitor 1440x900 > "$out/gnome.txt" 2>&1 & gnome=$!
for _ in $(seq 120); do ls "$XDG_RUNTIME_DIR"/.mutter-Xwaylandauth.* > /dev/null 2>&1 && break; sleep 0.5; done
export XAUTHORITY=$(ls "$XDG_RUNTIME_DIR"/.mutter-Xwaylandauth.* 2> /dev/null | head -1) DISPLAY=:0 WAYLAND_DISPLAY=wayland-0
cek "GNOME menyala" 'kill -0 $gnome && [ -n "$XAUTHORITY" ]'
sleep 5
data=$HOME/data
mulai() { "$exe" --data "$data" "$@" > "$out/keluaran.txt" 2>&1 & pid=$!; }
hidup() { kill -0 "$pid" 2> /dev/null; }
tutup() { "$exe" --tutup --data "$data"; kode=$?; wait "$pid" 2> /dev/null; }
layar() { timeout 90 python3 "$here/gnome.py" "$out" "$@"; }

mulai; sleep 4
layar siap foto:01-perkenalan
cek "programnya jalan di GNOME" hidup
tutup
mulai; sleep 5
# Bar GNOME setinggi 32 di atas; notch-nya menempel di bawahnya.
# Tinggi jendela notch-nya menurut XWayland; yang terbuka jauh lebih tinggi.
tinggi() { xwininfo -root -tree | sed -n 's/.*"KCG Notch": .* \([0-9]*\)x\([0-9]*\)+.*/\2/p' | sort -n | tail -1; }
layar foto:02-tertutup ke:720,44 tunggu:1.6 foto:03-terbuka
cek "terbuka saat ditunjuk" '[ "$(tinggi)" -gt 150 ]'
layar ke:500,54 klik tunggu:0.8 foto:04-halaman ke:564,54 klik tunggu:0.8 ketik:12x12 tunggu:1.2 foto:05-cari tombol:Escape tunggu:0.5 tombol:Escape ke:720,700 tunggu:1.5 foto:06-tertutup
cek "tertutup saat ditinggalkan" '[ "$(tinggi)" -lt 150 ]'
# Pintasan global hanya terdengar selama jendela XWayland yang dipakai, jadi kolom di notch ditunjuk lebih dulu. Shift menghangatkan
# keyboard tiruannya, yang tombol pertamanya selalu hilang.
spotlight() { xwininfo -root -tree | sed -n 's/^ *\(0x[0-9a-f]*\) "Spotlight".*/\1/p' | while read -r w; do xwininfo -id "$w" | grep -q IsViewable && echo "$w"; done | head -1; }
layar ke:720,44 tunggu:1.6 ke:564,54 klik tunggu:0.8 tombol:Shift_L tunggu:0.3 tombol:Control_L+Alt_L+f tunggu:1.5 foto:07-spotlight
cek "pintasan global membuka Spotlight" '[ -n "$(spotlight)" ]'
layar ketik:todo tombol:space ketik:beli tunggu:1 foto:08-spotlight-hasil tombol:Return tunggu:1
cek "ketikannya sampai ke Spotlight, dan menutup sesudahnya" 'grep -q "\"Beli\"" "$data/tugas.json" && [ -z "$(spotlight)" ]'
cek "masih jalan" hidup
xprop -root _NET_WORKAREA _NET_SUPPORTING_WM_CHECK 2> /dev/null
cat "$data/galat.txt" 2> /dev/null | head -20
tutup
cek "bisa ditutup dari luar" '[ "$kode" = 2 ]'
grep -iE 'error|critical|assert' "$out/gnome.txt" | grep -i 'xwayland\|kcgnotch\|window' | head -8
kill "$gnome" 2> /dev/null
echo "$gagal yang gagal"
exit "$gagal"
