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

Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Layar
{
    delegate bool Tiap(IntPtr jendela, IntPtr nilai);
    struct Kotak { public int Kiri, Atas, Kanan, Bawah; }
    [DllImport("user32.dll")] static extern bool EnumWindows(Tiap tiap, IntPtr nilai);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr jendela, out uint proses);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr jendela);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr jendela, out Kotak kotak);
    public static int Jendela(int proses)
    {
        int banyak = 0;
        EnumWindows((h, l) =>
        {
            GetWindowThreadProcessId(h, out uint milik);
            if (milik == proses && IsWindowVisible(h) && GetWindowRect(h, out Kotak k) && k.Kanan - k.Kiri > 60 && k.Bawah - k.Atas > 10) banyak++;
            return true;
        }, IntPtr.Zero);
        return banyak;
    }
}
'@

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
    while ([Layar]::Jendela($p.Id) -eq 0 -and $jam.Elapsed.TotalSeconds -lt 60 -and -not $p.HasExited) { Start-Sleep -Milliseconds 10 }
    [pscustomobject]@{ Proses = $p; Tampil = $jam.ElapsedMilliseconds }
}
function Tutup($p) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; $p.WaitForExit(5000) | Out-Null; Start-Sleep 1 }
function Angka([double]$n, [string]$bentuk = '0.0') { $n.ToString($bentuk, [cultureinfo]'id-ID') }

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
        $sendiri = (Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($p.Id)").WorkingSetPrivate
        "${nama}, $($keadaan[0]): RAM $(Angka ($p.WorkingSet64 / 1MB)) MB, milik sendiri $(Angka ($sendiri / 1MB)) MB, CPU $(Angka $cpu '0.00')% dari satu core, $([Layar]::Jendela($p.Id)) jendela, hidup $(-not $p.HasExited)"
        Tutup $p
    }
}
