#!/bin/bash
# Menjalankan KCG Notch sungguhan di layar tiruan, mencobanya dengan mouse dan keyboard tiruan, lalu memotret hasilnya.
#   uji/linux.sh <program> <folder foto>
# Butuh xvfb, openbox, picom, xdotool, imagemagick, dbus, dan python3. Data pengguna tidak disentuh: semuanya di folder sementara.
set -u
exe=$(realpath "$1"); out=$(realpath -m "$2"); mkdir -p "$out"
if [ -z "${DALAM_BUS:-}" ]; then
  export DALAM_BUS=1 HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d) DISPLAY=:77 LANG=id_ID.UTF-8 TZ=Asia/Jakarta
  unset WAYLAND_DISPLAY XDG_DATA_HOME XDG_CONFIG_HOME
  exec dbus-run-session -- bash "$0" "$exe" "$out"
fi
gagal=0
cek() { if eval "$2"; then echo "lulus: $1"; else echo "GAGAL: $1"; gagal=$((gagal + 1)); fi; }
foto() { import -window root "$out/$1.png"; }
ke() { xdotool mousemove "$1" "$2"; sleep "${3:-0.3}"; }
klik() { xdotool mousemove "$1" "$2"; sleep 0.15; xdotool click 1; sleep "${3:-0.6}"; }

Xvfb :77 -screen 0 1440x900x24 +extension Composite +extension RANDR +extension XTEST > /dev/null 2>&1 &
for _ in $(seq 50); do xdpyinfo > /dev/null 2>&1 && break; sleep 0.1; done
openbox > /dev/null 2>&1 & sleep 0.5
picom --backend xrender --no-fading-openclose > "$out/picom.txt" 2>&1 & sleep 1
hsetroot -add '#5a7ca8' -add '#2b3550' -gradient 0 > /dev/null 2>&1; sleep 0.5

data=$HOME/data
mulai() { "$exe" --data "$data" "$@" > "$out/keluaran.txt" 2>&1 & pid=$!; }
hidup() { kill -0 "$pid" 2> /dev/null; }
tutup() { "$exe" --tutup --data "$data"; kode=$?; wait "$pid" 2> /dev/null; }

# Pertama kali dibuka: perkenalan.
mulai; sleep 4
cek "programnya jalan" hidup
foto 01-perkenalan
tutup
cek "bisa ditutup dari luar" '[ "$kode" = 2 ] && ! hidup'
cek "setelannya tersimpan" '[ -s "$data/pengaturan.json" ]'

# Selanjutnya langsung ke notch-nya.
mulai; sleep 5
foto 02-tertutup
ke 720 6 1.6; foto 03-beranda
# Tinggi jendela notch-nya; yang terbuka jauh lebih tinggi.
tinggi() { for w in $(xdotool search --name '^KCG Notch$'); do xdotool getwindowgeometry --shell "$w"; done | sed -n 's/^HEIGHT=//p' | sort -n | tail -1; }
cek "terbuka saat ditunjuk" '[ "$(tinggi)" -gt 150 ]'
# Ikon halaman berjajar di baris atas panel, di layar 1440 mulai dari sekitar x = 430.
n=10
for x in 470 500 530 560 590 620 650 680 710 740 770; do
  klik "$x" 22 0.7; foto "$n-halaman"; n=$((n + 1))
done
ke 720 600 1.2; foto 30-tertutup-lagi
cek "tertutup saat ditinggalkan" '[ "$(tinggi)" -lt 150 ]'
# Pintasan global membuka Spotlight, dan ketikannya sampai ke kolomnya.
spotlight() { xdotool search --onlyvisible --name '^Spotlight$' 2> /dev/null | head -1; }
xdotool key ctrl+alt+f; sleep 1.5
cek "pintasan global membuka Spotlight" '[ -n "$(spotlight)" ]'; foto 31-spotlight
xdotool type --delay 60 '12*12'; sleep 1.5; foto 34-spotlight-hasil
# Salinan dari KCG Notch terbaca aplikasi lain, dan sebaliknya.
xdotool key Return; sleep 1
cek "hasil hitungannya tersalin" '[ "$(timeout 3 xclip -o -selection clipboard)" = 144 ]'
cek "Spotlight menutup setelah hasilnya dipakai" '[ -z "$(spotlight)" ]'
xdotool key ctrl+alt+f; sleep 1; xdotool type --delay 60 'todo beli beras'; sleep 0.8; xdotool key Return; sleep 1
cek "perintahnya tersimpan" 'grep -q "Beli beras" "$data/tugas.json"'
xdotool key ctrl+alt+f; sleep 1; xdotool key Down; sleep 1; xdotool key Down; sleep 0.5; foto 35-spotlight-aplikasi
cek "semua aplikasi terbuka" '[ -n "$(spotlight)" ]'
xdotool mousemove 200 700 mousedown 1; sleep 0.12; xdotool mouseup 1; sleep 0.8
cek "klik di luarnya menutup Spotlight" '[ -z "$(spotlight)" ]'
xdotool key ctrl+alt+f; sleep 1; xdotool key ctrl+alt+f; sleep 0.8
cek "pintasan yang sama menutupnya lagi" '[ -z "$(spotlight)" ]'
printf 'teks dari aplikasi lain' | xclip -i -selection clipboard > /dev/null 2>&1; sleep 1.5
ke 720 600 1; ke 720 6 1.6; klik 445 22 1; foto 32-salinan
ke 720 600 1
xdotool key ctrl+shift+3; sleep 3; foto 33-tangkapan
cek "tangkapan layarnya tersimpan" '[ -n "$(find "$HOME/Pictures" -name "*.png" -size +2k 2> /dev/null)" ]'
cek "masih jalan setelah semua halaman dibuka" hidup
cat "$data/galat.txt" 2> /dev/null | head -40

# Memori dan pemakaian prosesor selama didiamkan.
ticks() { awk '{print $14 + $15}' "/proc/$pid/stat"; }
if hidup; then
  a=$(ticks); sleep 10; b=$(ticks)
  awk -v t=$((b - a)) '/^VmRSS/ {printf "RAM %.0f MB, ", $2 / 1024} /^RssAnon/ {printf "milik sendiri %.0f MB, ", $2 / 1024} END {printf "CPU %.1f%% dari satu inti saat diam\n", t / 10}' "/proc/$pid/status"
fi
tutup

# Dock, bar atas, dan widget dinyalakan lewat berkas setelannya.
python3 - "$data/pengaturan.json" <<'PY'
import json, sys
p = sys.argv[1]; s = json.load(open(p))
for k in s:
    if k.lower().replace("_", "") in ("dockon", "baron", "widgetson", "stageon"): s[k] = True
json.dump(s, open(p, "w"))
PY
mulai; sleep 5
foto 40-desktop
cek "Dock dan bar tidak membuatnya berhenti" hidup
cek "jendela maksimal tidak menutupi bar" 'xprop -root _NET_WORKAREA | grep -vq "= 0, 0, 1440, 900"'
tutup

# Jendela Pengaturan, langsung di salah satu bagiannya.
mulai --buka Tampilan; sleep 5
foto 41-pengaturan
klik 360 180 0.5; xdotool type --delay 60 'dock'; sleep 1; foto 42-cari-pengaturan
cek "Pengaturan tidak membuatnya berhenti" hidup
cat "$data/galat.txt" 2> /dev/null | head -40
tutup
echo "$gagal yang gagal"
exit "$gagal"
