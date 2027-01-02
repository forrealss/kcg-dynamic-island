# Menjalankan KCG Notch sungguhan di Windows, mencobanya dengan mouse dan keyboard tiruan, lalu memotret hasilnya.
#   uji/windows.ps1 <program> <folder foto>
# Hanya untuk mesin GitHub: mouse, keyboard, dan papan kliknya benar-benar dipakai.
param([string]$Program, [string]$Foto)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/layar.ps1"
$Program = (Resolve-Path $Program).Path
$Foto = (New-Item -ItemType Directory -Force $Foto).FullName
$data = Join-Path ([IO.Path]::GetTempPath()) "kcgnotch-uji-$PID"
New-Item -ItemType Directory $data | Out-Null
@{ Greeting = $false; Language = 'Indonesian'; StartWindowsKey = $true; DockOn = $true; DockItems = @(@{ Kind = 'Start' }, @{ Kind = 'Trash' }) } |
    ConvertTo-Json -Depth 4 | Set-Content "$data/pengaturan.json" -Encoding utf8NoBOM

$gagal = 0
function Test-Lulus([string]$apa, $hasil) {
    if ($hasil) { "lulus: $apa" } else { "GAGAL: $apa; di depan $([Layar]::Depan())"; $script:gagal++ }
}
function Show-Foto([string]$nama) { Save-Layar "$Foto/$nama.png" }
$Alt, $Spasi, $Enter, $Esc, $Bawah, $Win = 0x12, 0x20, 0x0D, 0x1B, 0x28, 0x5B
function Spotlight { Get-Jendela $p.Id 'Spotlight' }
function Notch { Get-Jendela $p.Id 'KCG Notch' }
# Membuka Spotlight, lalu menunggu sampai ia yang menerima ketikan.
function Open-Spotlight([int[]]$tombol = @($Alt, $Spasi)) {
    [Layar]::Tekan($tombol)
    Wait-Sampai { ($s = Spotlight) -and [Layar]::GetForegroundWindow() -eq $s.Alamat }
}
function Test-Tertutup { Wait-Sampai { -not (Spotlight) } }
# Pemakaian prosesor, dalam persen satu inti, selama sekian detik sambil melakukan sesuatu.
function Get-Beban([double]$detik, [scriptblock]$sambil = {}) {
    $p.Refresh(); $awal = $p.TotalProcessorTime; $jam = [Diagnostics.Stopwatch]::StartNew()
    while ($jam.Elapsed.TotalSeconds -lt $detik) { & $sambil $jam.Elapsed.TotalSeconds; Start-Sleep -Milliseconds 15 }
    $p.Refresh(); ($p.TotalProcessorTime - $awal).TotalSeconds / $jam.Elapsed.TotalSeconds * 100
}
$tengah = [int]([Layar]::Lebar / 2)

"mesin: $((Get-CimInstance Win32_OperatingSystem).Caption), layar $([Layar]::Lebar)x$([Layar]::Tinggi)"
(New-Object -ComObject Shell.Application).MinimizeAll()
[Layar]::Animasi($true)
$p = Start-Process $Program -ArgumentList '--mulai', '--data', $data -PassThru
Test-Lulus 'programnya jalan' (Wait-Sampai { Notch } 15)
Start-Sleep 4; Show-Foto '01-tertutup'
[Layar]::Ke([int]([Layar]::Lebar / 2), 3)
Test-Lulus 'notch terbuka saat ditunjuk' (Wait-Sampai { (Notch).Tinggi -gt 150 })
Start-Sleep 1; Show-Foto '02-terbuka'
'CPU saat mouse berputar di atas notch yang terbuka: {0:n1}%' -f (Get-Beban 3 { param($t) [Layar]::Ke([int]($tengah + 180 * [math]::Cos($t * 3)), [int](110 + 50 * [math]::Sin($t * 2))) })
[Layar]::Ke([int]([Layar]::Lebar / 2), 500)
Test-Lulus 'notch tertutup saat ditinggalkan' (Wait-Sampai { (Notch).Tinggi -lt 150 })

# Hitungan, perintah, dan aplikasi, semuanya diketik.
Set-Clipboard 'belum'
Test-Lulus 'Alt+Spasi membuka Spotlight, yang langsung menerima ketikan' (Open-Spotlight)
Start-Sleep -Milliseconds 500; Show-Foto '10-spotlight'
[Layar]::Ketik('12*12'); Start-Sleep 1; Show-Foto '11-hitungan'
[Layar]::Tekan($Enter)
Test-Lulus 'hasil hitungannya tersalin' (Wait-Sampai { (Get-Clipboard -Raw) -eq '144' })
Test-Lulus 'Spotlight menutup setelah hasilnya dipakai' (Test-Tertutup)
Test-Lulus 'terbuka lagi' (Open-Spotlight)
[Layar]::Ketik('todo beli beras'); Start-Sleep -Milliseconds 700; [Layar]::Tekan($Enter)
Test-Lulus 'perintahnya tersimpan' (Wait-Sampai { (Test-Path "$data/tugas.json") -and (Get-Content "$data/tugas.json" -Raw) -match 'Beli beras' })
Test-Lulus 'Spotlight menutup setelah perintahnya jalan' (Test-Tertutup)
# Aplikasi yang pasti ada di menu mesin ini.
$menu = @((New-Object -ComObject Shell.Application).NameSpace('shell:AppsFolder').Items() | ForEach-Object Name)
$nama, $proses = if ('Notepad' -in $menu) { 'notepad', 'notepad' } else { 'task manager', 'Taskmgr' }
"$($menu.Count) aplikasi di menu mesin ini; yang dicari $nama"
Test-Lulus 'terbuka untuk mencari aplikasi' (Open-Spotlight)
[Layar]::Ketik($nama); Start-Sleep 2; Show-Foto '12-aplikasi'
[Layar]::Tekan($Enter)
Test-Lulus 'Enter membuka aplikasinya' (Wait-Sampai { Get-Process $proses -ErrorAction SilentlyContinue } 10)
Test-Lulus 'Spotlight menutup setelah aplikasinya dibuka' (Test-Tertutup)
Start-Sleep 2

# Menutupnya kembali, dan fokus yang pulang ke aplikasi sebelumnya.
$sebelum = [Layar]::GetForegroundWindow()
$null = Open-Spotlight; [Layar]::Tekan($Esc)
Test-Lulus 'Esc menutupnya, dan fokusnya kembali ke aplikasi sebelumnya' ((Test-Tertutup) -and (Wait-Sampai { [Layar]::GetForegroundWindow() -eq $sebelum }))
$null = Open-Spotlight; [Layar]::Tekan(@($Alt, $Spasi))
Test-Lulus 'pintasan yang sama menutupnya lagi' (Test-Tertutup)
Test-Lulus 'terbuka untuk semua aplikasi' (Open-Spotlight)
[Layar]::Tekan($Bawah); Start-Sleep 2; [Layar]::Tekan($Bawah); Start-Sleep -Milliseconds 500; Show-Foto '13-semua-aplikasi'
Test-Lulus 'semua aplikasi memanjangkan panelnya' ((Spotlight).Tinggi -gt 400)
[Layar]::Klik(30, 300)
Test-Lulus 'klik di luarnya menutup Spotlight' (Test-Tertutup)

# Tombol Windows, tanpa mengganggu kombinasinya, yang mana pun dilepas lebih dulu.
Test-Lulus 'tombol Windows membuka Spotlight' (Open-Spotlight $Win)
Start-Sleep 1; Show-Foto '14-tombol-windows'
[Layar]::Tekan($Esc); $null = Test-Tertutup
foreach ($urut in $false, $true) {
    [Layar]::Tekan(@($Win, 0x52), 60, $urut); Start-Sleep 2
    Test-Lulus "Win+R membuka Run, bukan Spotlight, dengan $(if ($urut) { 'tombol Windows' } else { 'R' }) dilepas lebih dulu" (-not (Spotlight) -and [Layar]::Depan() -match '#32770, explorer')
    [Layar]::Tekan($Esc); Start-Sleep 1
}

# Tombol Mulai ada di ujung kiri Dock.
$dock = Get-Jendela $p.Id 'Dock'
Test-Lulus 'Dock tampil' $dock
if ($dock) {
    $x = $dock.Letak.Kiri + 4
    while (-not (Spotlight) -and $x -lt $dock.Letak.Kiri + 90) { [Layar]::Klik($x, $dock.Letak.Bawah - 34); $null = Wait-Sampai { Spotlight } 0.8; $x += 12 }
    Test-Lulus 'tombol Mulai di Dock membuka Spotlight' (Spotlight)
    Start-Sleep 1; Show-Foto '16-tombol-mulai'
    [Layar]::Tekan($Esc); $null = Test-Tertutup
    'CPU saat mouse bolak-balik di atas Dock: {0:n1}%' -f (Get-Beban 3 { param($t) [Layar]::Ke([int]($dock.Letak.Kiri + $dock.Lebar * (0.5 + 0.4 * [math]::Sin($t * 3))), $dock.Letak.Bawah - 34) })
}

function Stop-Notch {
    $tutup = Start-Process $Program -ArgumentList '--tutup', '--data', $data -Wait -PassThru
    Test-Lulus 'bisa ditutup dari luar' ($tutup.ExitCode -eq 2 -and $p.WaitForExit(5000))
    Test-Lulus 'tidak ada galat yang dicatat' (-not (Test-Path "$data/galat.txt"))
    Get-Content "$data/galat.txt" -ErrorAction SilentlyContinue | Select-Object -First 40
}
# Memori dan pemakaian prosesor selama didiamkan.
[Layar]::Ke($tengah, 400); Start-Sleep 5
$beban = Get-Beban 10
'RAM {0:n0} MB, CPU {1:n1}% dari satu inti saat diam' -f ($p.WorkingSet64 / 1MB), $beban
Stop-Notch

# Mata di notch, di salinan lain supaya angka di atas tetap sebanding dengan sebelumnya.
$data = Join-Path ([IO.Path]::GetTempPath()) "kcgnotch-mata-$PID"
New-Item -ItemType Directory $data | Out-Null
@{ Greeting = $false; Language = 'Indonesian'; IdleEyes = $true; HudCapsLock = $true } | ConvertTo-Json | Set-Content "$data/pengaturan.json" -Encoding utf8NoBOM
# Piksel putih di daerah ini: sidik gambarnya, banyaknya, dan letak rata-ratanya dari tengah.
function Get-Putih([int]$x, [int]$y, [int]$lebar, [int]$tinggi) {
    $b = [Drawing.Bitmap]::new($lebar, $tinggi); $g = [Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen($x, $y, 0, 0, $b.Size); $g.Dispose()
    $n = 0; $jumlah = 0; $sidik = [Text.StringBuilder]::new()
    for ($i = 0; $i -lt $lebar; $i++) {
        for ($j = 0; $j -lt $tinggi; $j++) {
            if ($b.GetPixel($i, $j).GetBrightness() -gt 0.85) { $n++; $jumlah += $i - $lebar / 2; $null = $sidik.Append("$i,$j ") }
        }
    }
    $b.Dispose()
    [pscustomobject]@{ Sidik = "$sidik"; Banyak = $n; Letak = if ($n) { $jumlah / $n } else { 0 } }
}
function Get-Mata { Get-Putih ($tengah - 45) 2 90 30 }
# Isi tengahnya berganti dalam sedetik, seperti hitungan mundur.
function Test-Berganti { $awal = (Get-Mata).Sidik; Start-Sleep -Milliseconds 1300; $awal -ne (Get-Mata).Sidik }
[Layar]::Animasi($false); [Layar]::Ke(40, 400)
$p = Start-Process $Program -ArgumentList '--mulai', '--data', $data -PassThru
Test-Lulus 'salinan yang bermata jalan' (Wait-Sampai { Notch } 15)
Start-Sleep 3
Test-Lulus 'matanya tampil, dan diam selama animasi Windows mati' ((Get-Mata).Banyak -gt 150 -and [math]::Abs((Get-Mata).Letak) -lt 1)
[Layar]::Animasi($true); Start-Sleep 1
foreach ($sisi in @{ Nama = 'kiri'; Arah = -1 }, @{ Nama = 'kanan'; Arah = 1 }) {
    [Layar]::Ke($tengah + $sisi.Arah * ($tengah - 40), 400)
    Test-Lulus "matanya melirik ke $($sisi.Nama)" (Wait-Sampai { $sisi.Arah * (Get-Mata).Letak -gt 4 })
    Show-Foto "20-mata-$($sisi.Nama)"
}
$diam = Get-Beban 5
$putar = { param($t) [Layar]::Ke([int]($tengah + 400 * [math]::Cos($t * 3)), [int](400 + 250 * [math]::Sin($t * 2))) }
$ikut = Get-Beban 5 $putar
[Layar]::Tekan(0x14); Start-Sleep -Milliseconds 300
$pesan = Get-Beban 1.1
[Layar]::Tekan(0x14); Start-Sleep 2
'CPU dengan mata: {0:n1}% saat diam, {1:n1}% selama mouse berputar terus, {2:n1}% selama pesan singkat menutupinya' -f $diam, $ikut, $pesan
Test-Lulus 'prosesornya tidak sibuk selama pesan singkat menutupi matanya' ($pesan -lt 25)

# Pratinjaunya di Pengaturan punya mata sendiri, yang melirik dari tempatnya di jendela itu.
Test-Lulus 'Spotlight terbuka untuk mencari pengaturannya' (Open-Spotlight)
[Layar]::Ketik('bilah tertutup'); Start-Sleep 1; [Layar]::Tekan($Enter)
Test-Lulus 'Pengaturan terbuka' (Wait-Sampai { $script:atur = Get-Jendela $p.Id 'Pengaturan KCG Notch'; $atur } 8)
if ($atur) {
    Start-Sleep 1
    $lirik = foreach ($sisi in @{ Nama = 'kiri'; X = 5 }, @{ Nama = 'kanan'; X = [Layar]::Lebar - 5 }) {
        [Layar]::Ke($sisi.X, [int](($atur.Letak.Atas + $atur.Letak.Bawah) / 2)); Start-Sleep 1
        Show-Foto "21-pengaturan-$($sisi.Nama)"
        (Get-Putih ($atur.Letak.Kiri + 300) ($atur.Letak.Atas + 100) ($atur.Lebar - 340) 40).Letak
    }
    Test-Lulus "mata di pratinjaunya ikut melirik ($('{0:n1} lalu {1:n1}' -f $lirik))" ($lirik[1] - $lirik[0] -gt 2)
    'CPU dengan Pengaturan terbuka: {0:n1}% selama mouse berputar terus' -f (Get-Beban 5 $putar)
    [Layar]::Tekan(@($Alt, 0x73)); Test-Lulus 'Alt+F4 menutup Pengaturan' (Wait-Sampai { -not (Get-Jendela $p.Id 'Pengaturan KCG Notch') })
}

# Selama kata sandi diketik, mata yang terpejam menggantikan hitungan mundur di tengah notch.
Test-Lulus 'Spotlight terbuka untuk menyalakan timer' (Open-Spotlight)
[Layar]::Ketik('timer 10 menit'); Start-Sleep -Milliseconds 700; [Layar]::Tekan($Enter); $null = Test-Tertutup; Start-Sleep 1
Test-Lulus 'timer yang berjalan menggantikan matanya' (Test-Berganti)
$kode = @'
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object Windows.Forms.Form; $f.Text = 'Kolom sandi'; $f.StartPosition = 'Manual'; $f.SetBounds(200, 250, 320, 160); $f.TopMost = $true
$biasa = New-Object Windows.Forms.TextBox; $biasa.SetBounds(20, 20, 260, 24)
$sandi = New-Object Windows.Forms.TextBox; $sandi.SetBounds(20, 60, 260, 24); $sandi.UseSystemPasswordChar = $true
$f.Controls.AddRange(@($biasa, $sandi)); [Windows.Forms.Application]::Run($f)
'@
$kotak = Start-Process powershell -ArgumentList '-NoProfile', '-STA', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($kode))) -PassThru
Test-Lulus 'contoh kolom sandi tampil' (Wait-Sampai { $script:form = Get-Jendela $kotak.Id 'Kolom sandi'; $form } 30)
if ($form) {
    [Layar]::KlikDi($form.Alamat, 100, 72); [Layar]::Ketik('rahasia'); Start-Sleep 1; Show-Foto '22-mata-sandi'
    $terpejam = (Get-Mata).Banyak
    Test-Lulus "matanya terpejam selama kata sandi diketik ($terpejam piksel putih)" ($terpejam -gt 10 -and $terpejam -lt 130 -and -not (Test-Berganti))
    [Layar]::KlikDi($form.Alamat, 100, 32); [Layar]::Ketik('biasa'); Start-Sleep 1; Show-Foto '23-mata-kembali'
    Test-Lulus 'timernya kembali di kolom biasa' (Test-Berganti)
}
Stop-Process $kotak
Stop-Notch
"$gagal gagal"
exit [int]($gagal -gt 0)
