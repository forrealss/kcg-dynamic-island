#!/bin/bash
# Menjalankan HanzDeck sungguhan di layar tiruan, mencobanya dengan mouse dan keyboard tiruan, lalu memotret hasilnya.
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
convert -size 1440x900 gradient:'#5a7ca8-#2b3550' "$HOME/latar.png"
openbox > /dev/null 2>&1 & sleep 0.5
picom --backend xrender --no-fading-openclose > "$out/picom.txt" 2>&1 & sleep 1
display -window root "$HOME/latar.png"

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
# Ikon halaman berjajar di baris atas panel, di layar 1440 mulai dari sekitar x = 430.
n=10
for x in 470 500 530 560 590 620 650 680 710 740 770; do
  klik "$x" 22 0.7; foto "$n-halaman"; n=$((n + 1))
done
ke 720 600 1.2; foto 30-tertutup-lagi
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
echo "$gagal yang gagal"
exit "$gagal"
