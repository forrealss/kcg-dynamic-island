#!/bin/bash
# Menguji pembaruan otomatis dengan rilis sungguhan: program bernomor 0.0.1 dibangun, lalu diminta memperbarui dirinya lewat Pengaturan.
#   uji/perbarui.sh
# Butuh xvfb, openbox, xdotool, dan dbus. Hanya dijalankan bila pesan commit-nya memuat [perbarui].
set -u
if [ -z "${DALAM_BUS:-}" ]; then
  sed -i '0,/^version = ".*"/s//version = "0.0.1"/' Cargo.toml
  cargo build --release || exit 1
  export DALAM_BUS=1 PROGRAM=$PWD/target/release/hanzdeck CARGO_HOME=${CARGO_HOME:-$HOME/.cargo}
  export HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d) DISPLAY=:78 LANG=C.UTF-8
  exec dbus-run-session -- bash "$0"
fi
Xvfb :78 -screen 0 1440x900x24 > /dev/null 2>&1 &
for _ in $(seq 50); do xdpyinfo > /dev/null 2>&1 && break; sleep 0.1; done
openbox > /dev/null 2>&1 & sleep 0.5
mkdir "$HOME/app"; exe=$HOME/app/hanzdeck; cp "$PROGRAM" "$exe"; lama=$(sha256sum < "$exe")
"$exe" --data "$HOME/data" > /dev/null 2>&1 & sleep 3; "$exe" --tutup --data "$HOME/data"
"$exe" --data "$HOME/data" --buka Tentang > /dev/null 2>&1 & sleep 5
window=$(xdotool search --name 'settings|Pengaturan' | tail -1)
tekan() { xdotool mousemove --window "$window" 860 99; sleep 0.3; xdotool click 1; }
mkdir -p foto
tekan; sleep 15; import -window root foto/1.png
tekan
for _ in $(seq 120); do [ "$(sha256sum < "$exe")" != "$lama" ] && break; sleep 1; done
sleep 6; import -window root foto/2.png
ls -l "$HOME/app"
if [ "$(sha256sum < "$exe")" = "$lama" ]; then echo "GAGAL: programnya tidak berganti"; exit 1; fi
echo "sidik yang baru: $(sha256sum < "$exe")"
"$exe" --tutup --data "$HOME/data"; kode=$?
[ "$kode" = 2 ] && echo "lulus: versi barunya berjalan sendiri sesudah mengganti yang lama" || { echo "GAGAL: versi barunya tidak berjalan ($kode)"; exit 1; }
