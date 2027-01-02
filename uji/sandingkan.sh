#!/bin/bash
# Memotret tampilan yang sama di versi C# dan versi Rust, di satu mesin Windows: uji/sandingkan.sh <versi C#> <saring nama foto> <folder foto>
# Hasilnya sepasang berkas tiap tampilan, <nama>-1-csharp.png dan <nama>-2-rust.png, beserta selisihnya.
set -u
export MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*'
versi=$1 saring=$2; mkdir -p "$3"; out=$(cd "$3" && pwd -W)
kerja=$(mktemp -d); kerja=$(cd "$kerja" && pwd -W); mkdir -p "$kerja/cs" "$kerja/rs"
command -v magick > /dev/null || { choco install -y --no-progress imagemagick.app > /dev/null; PATH="$PATH:$(ls -d /c/Program\ Files/ImageMagick* | head -1)"; export PATH; }

# Dibangun dari kodenya: program rilisnya berhenti di mesin GitHub, karena aplikasi bawaan Windows yang dicarinya di sana kurang dari tujuh.
git -c advice.detachedHead=false clone -q --depth 1 --branch "v$versi" https://github.com/forrealss/kcgnotch "$kerja/kode" || exit 1
sed -i -E 's/known\[([0-9])\]/known[\1 % known.Length]/g' "$kerja/kode/src/Lekuk.App/Docking/DockSamples.cs"
( cd "$kerja/kode" && dotnet build src/Lekuk.App -c Release --nologo -v quiet ) > "$kerja/bangun.txt" 2>&1 || { tail -15 "$kerja/bangun.txt"; exit 1; }
csharp=$(ls "$kerja"/kode/src/Lekuk.App/bin/Release/*/KcgNotch.exe | head -1)
echo '{"Language":"Indonesian","Clock":"Hours24"}' > "$kerja/cs/pengaturan.json"
LEKUK_DATA=$(cygpath -w "$kerja/cs") LEKUK_FOTO=$saring timeout 400 "$csharp" --snapshot "$(cygpath -w "$kerja/cs")"
echo "versi C#: kode $?, $(ls "$kerja"/cs/*.png 2> /dev/null | wc -l) foto"; [ -f "$kerja/cs/galat.txt" ] && head -c 1500 "$kerja/cs/galat.txt"

KCGNOTCH_BANDING=$kerja/rs KCGNOTCH_SARING=$saring cargo test --locked banding_desktop > "$kerja/rust.txt" 2>&1
echo "versi Rust: kode $?, $(ls "$kerja"/rs/*.bmp 2> /dev/null | wc -l) foto"; grep -A3 panicked "$kerja/rust.txt"
for foto in "$kerja"/cs/*.png; do
  nama=$(basename "$foto" .png); pasangan=$kerja/rs/$nama.bmp
  [ -f "$pasangan" ] || { echo "$nama: tidak ada di versi Rust"; continue; }
  cp "$foto" "$out/$nama-1-csharp.png"; magick "$pasangan" "$out/$nama-2-rust.png"
  # Bagian piksel yang berbeda lebih dari 8%, dan kotak tempatnya.
  beda=$(magick "$out/$nama-1-csharp.png" "$out/$nama-2-rust.png" -compose difference -composite -colorspace gray -threshold 8% -format '%[fx:mean*100] %@' info: 2>&1)
  echo "$nama: $(magick identify -format '%wx%h' "$out/$nama-1-csharp.png") dan $(magick identify -format '%wx%h' "$out/$nama-2-rust.png"), beda (persen, kotaknya) $beda"
done
