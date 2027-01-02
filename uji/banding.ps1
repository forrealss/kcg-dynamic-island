# Membandingkan versi Rust dengan versi C# di mesin yang sama, untuk tabel di README: ukuran, waktu sampai tampil, RAM, dan CPU saat diam.
#   uji/banding.ps1 <program Rust> <versi C#>
param([string]$Rust, [string]$Versi)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$kerja = Join-Path ([IO.Path]::GetTempPath()) "banding-$PID"
New-Item -ItemType Directory $kerja | Out-Null
# Versi C# hanya ada sebagai pemasang, jadi dipasang dulu tanpa tampilan. Jangan dijalankan di komputer sendiri.
$pemasang = "$kerja\pemasang.exe"
Invoke-WebRequest "https://github.com/forrealss/kcgnotch/releases/download/v$Versi/KcgNotch-$Versi-setup.exe" -OutFile $pemasang
Start-Process $pemasang -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/DIR=$kerja\csharp" -Wait
Get-Process KcgNotch -ErrorAction SilentlyContinue | Stop-Process -Force
$csharp = (Resolve-Path "$kerja\csharp\KcgNotch.exe").Path
$Rust = (Resolve-Path $Rust).Path

. "$PSScriptRoot/layar.ps1"

$satu = @{ Greeting = $false }
$semua = @{
    Greeting = $false; DockOn = $true; BarOn = $true; StageOn = $true; WidgetsOn = $true
    Widgets = @(@{ Id = 'a'; Kind = 'Clock'; Size = 'Wide'; X = 60; Y = 160 }, @{ Id = 'b'; Kind = 'Calendar'; Size = 'Large'; X = 60; Y = 340 }, @{ Id = 'c'; Kind = 'Tasks'; Size = 'Large'; X = 460; Y = 160 })
}

# Folder datanya sendiri, dan "--mulai" supaya jendela perkenalan tidak ikut terukur.
function Buka([string]$exe, [string]$data, [hashtable]$setelan) {
    New-Item -ItemType Directory -Force $data | Out-Null
    $setelan | ConvertTo-Json -Depth 5 | Set-Content "$data\pengaturan.json" -Encoding utf8NoBOM
    $env:LEKUK_DATA = $data
    $argumen = if ($exe -eq $Rust) { @('--mulai', '--data', $data) } else { @('--mulai') }
    $jam = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process $exe -ArgumentList $argumen -PassThru
    while ([Layar]::Milik($p.Id).Count -eq 0 -and $jam.Elapsed.TotalSeconds -lt 60 -and -not $p.HasExited) { Start-Sleep -Milliseconds 10 }
    [pscustomobject]@{ Proses = $p; Tampil = $jam.ElapsedMilliseconds }
}
function Tutup($p) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; $p.WaitForExit(5000) | Out-Null; Start-Sleep 1 }
function Angka([double]$n, [string]$bentuk = '0.0') { $n.ToString($bentuk, [cultureinfo]'id-ID') }
function Ram($p) {
    $p.Refresh()
    "RAM $(Angka ($p.WorkingSet64 / 1MB)) MB, milik sendiri $(Angka ((Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($p.Id)").WorkingSetPrivate / 1MB)) MB"
}
# Alt+Spasi, mencari, lalu melihat semua aplikasi, dan ditutup lagi. Tombolnya sama di kedua versi.
function Pakai-Spotlight($p) {
    $banyak = [Layar]::Milik($p.Id).Count
    [Layar]::Tekan(@(0x12, 0x20))
    $ada = Wait-Sampai { [Layar]::Milik($p.Id).Count -gt $banyak }
    Start-Sleep 1; [Layar]::Ketik('note'); Start-Sleep 3
    foreach ($tombol in 0x1B, 0x28, 0x1B, 0x1B) { [Layar]::Tekan($tombol); Start-Sleep 3 }
    "terbuka $ada, tertutup lagi $([Layar]::Milik($p.Id).Count -eq $banyak)"
}

"mesin: $((Get-CimInstance Win32_OperatingSystem).Caption), $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim()), kartu grafis $((Get-CimInstance Win32_VideoController).Name -join ' + ')"
"unduhan: C# $(Angka ((Get-Item $pemasang).Length / 1MB)) MB, Rust $(Angka ((Get-Item $Rust).Length / 1MB)) MB"
"setelah terpasang: C# $(Angka ((Get-ChildItem "$kerja\csharp" -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)) MB dalam $((Get-ChildItem "$kerja\csharp" -Recurse -File).Count) berkas, Rust satu berkas"
foreach ($sisi in @(@('C#', $csharp), @('Rust', $Rust))) {
    $nama, $exe = $sisi
    $waktu = foreach ($i in 1..5) { $b = Buka $exe "$kerja\data-mulai-$($nama[0])" $satu; $b.Tampil; Start-Sleep 2; Tutup $b.Proses }
    "${nama}: jendelanya muncul setelah $(($waktu | Sort-Object)[2]) ms (nilai tengah dari $($waktu -join ', '))"
    foreach ($keadaan in @(@('hanya notch', $satu), @('semua fitur desktop dan tiga widget', $semua))) {
        $b = Buka $exe "$kerja\data-$($nama[0])-$($keadaan[1].Count)" $keadaan[1]
        $p = $b.Proses
        Start-Sleep 40
        $p.Refresh(); $awal = $p.TotalProcessorTime
        Start-Sleep 20
        $p.Refresh(); $cpu = ($p.TotalProcessorTime - $awal).TotalSeconds / 20 * 100
        "${nama}, $($keadaan[0]): $(Ram $p), CPU $(Angka $cpu '0.00')% dari satu core, $([Layar]::Milik($p.Id).Count) jendela, hidup $(-not $p.HasExited)"
        $dipakai = Pakai-Spotlight $p
        Start-Sleep 15
        "${nama}, $($keadaan[0]), sesudah Spotlight dipakai: $(Ram $p), $dipakai, hidup $(-not $p.HasExited)"
        Tutup $p
    }
}
