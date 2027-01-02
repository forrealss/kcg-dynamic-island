# Menguji pembaruan otomatis di Windows dengan rilis sungguhan: program versi lama diminta memperbarui dirinya lewat Pengaturan.
#   uji/perbarui.ps1 <folder foto> [versi lama yang sudah dirilis]
# Tanpa versi lama, yang diuji program dari kode ini yang dibangun dengan nomor 0.0.1. Hanya untuk mesin GitHub.
param([string]$Foto, [string]$Versi)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/layar.ps1"
$Foto = (New-Item -ItemType Directory -Force $Foto).FullName
$kerja = Join-Path ([IO.Path]::GetTempPath()) "kcgnotch-perbarui-$PID"
New-Item -ItemType Directory "$kerja/app", "$kerja/data" | Out-Null
$exe = Join-Path (Resolve-Path "$kerja/app") 'KcgNotch.exe'
$repo = if ($env:GITHUB_REPOSITORY) { $env:GITHUB_REPOSITORY } else { 'forrealss/kcg-notch-rust' }
if ($Versi) {
    Invoke-WebRequest "https://github.com/$repo/releases/download/v$Versi/KcgNotch-Rust-$Versi-windows-x64.exe" -OutFile $exe
} else {
    $Versi = '0.0.1'
    Set-Content Cargo.toml ([regex]::new('(?m)^version = ".*"').Replace((Get-Content Cargo.toml -Raw), "version = `"$Versi`"", 1)) -NoNewline
    cargo build --release
    if ($LASTEXITCODE) { exit 1 }
    Copy-Item target/release/kcgnotch.exe $exe
}
# Selama berkasnya sedang ditukar, yang lama dianggap masih ada.
$sidik = { try { (Get-FileHash $exe).Hash.ToLower() } catch { $lama } }
$lama = & $sidik
"versi lama: $Versi, sidik $lama"
@{ Greeting = $false; Language = 'Indonesian' } | ConvertTo-Json | Set-Content "$kerja/data/pengaturan.json" -Encoding utf8NoBOM
(New-Object -ComObject Shell.Application).MinimizeAll()
$p = Start-Process $exe -ArgumentList '--data', "$kerja/data", '--buka', 'Tentang' -PassThru
$atur = { Get-Jendela $p.Id 'Pengaturan KCG Notch' }
if (-not (Wait-Sampai $atur 15)) { 'GAGAL: Pengaturan tidak terbuka'; Save-Layar "$Foto/1.png"; exit 1 }
Start-Sleep 3
# Tombol yang sama: pertama "Cek pembaruan", lalu menjadi "Perbarui". Bila GitHub sedang tidak menjawab, dicoba lagi.
$ganti = $false
foreach ($kali in 1..5) {
    $w = & $atur
    if ($w) { [Layar]::KlikDi($w.Alamat, 890, 99) }
    $ganti = Wait-Sampai { (& $sidik) -ne $lama } 25 500
    Save-Layar "$Foto/$kali.png"
    if ($ganti) { break }
}
if (-not $ganti) { 'GAGAL: programnya tidak berganti'; exit 1 }
$baru = & $sidik
"sidik yang baru: $baru, $((Get-Item $exe).VersionInfo.ProductVersion)"
# Yang terpasang harus persis berkas rilis terbaru.
$rilis = gh api "repos/$repo/releases/latest" --jq '.tag_name + " " + .assets[0].digest'
"rilis terbaru: $rilis"
if ($rilis -notmatch "sha256:$baru$") { 'GAGAL: bukan berkas rilis terbaru'; exit 1 }
$jalan = { Get-Process KcgNotch -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe -and $_.Id -ne $p.Id } }
if (-not (Wait-Sampai $jalan 20)) { 'GAGAL: versi barunya tidak berjalan sendiri'; exit 1 }
Start-Sleep 5; Save-Layar "$Foto/9.png"
$tutup = Start-Process $exe -ArgumentList '--tutup', '--data', "$kerja/data" -Wait -PassThru
if ($tutup.ExitCode -ne 2) { "GAGAL: versi barunya tidak menjawab ($($tutup.ExitCode))"; exit 1 }
if (Test-Path "$kerja/data/galat.txt") { Get-Content "$kerja/data/galat.txt" | Select-Object -First 30; 'GAGAL: ada galat yang dicatat'; exit 1 }
"berkas di foldernya: $((Get-ChildItem "$kerja/app").Name -join ', ')"
'lulus: versi barunya terpasang, cocok dengan yang dirilis, dan berjalan sendiri'
