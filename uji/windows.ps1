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

"mesin: $((Get-CimInstance Win32_OperatingSystem).Caption), layar $([Layar]::Lebar)x$([Layar]::Tinggi)"
(New-Object -ComObject Shell.Application).MinimizeAll()
$p = Start-Process $Program -ArgumentList '--mulai', '--data', $data -PassThru
Test-Lulus 'programnya jalan' (Wait-Sampai { Notch } 15)
Start-Sleep 4; Show-Foto '01-tertutup'
[Layar]::Ke([int]([Layar]::Lebar / 2), 3)
Test-Lulus 'notch terbuka saat ditunjuk' (Wait-Sampai { (Notch).Tinggi -gt 150 })
Start-Sleep 1; Show-Foto '02-terbuka'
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
}

# Memori dan pemakaian prosesor selama didiamkan.
[Layar]::Ke([int]([Layar]::Lebar / 2), 400); Start-Sleep 5
$p.Refresh(); $awal = $p.TotalProcessorTime; Start-Sleep 10; $p.Refresh()
'RAM {0:n0} MB, CPU {1:n1}% dari satu inti saat diam' -f ($p.WorkingSet64 / 1MB), (($p.TotalProcessorTime - $awal).TotalSeconds * 10)
$tutup = Start-Process $Program -ArgumentList '--tutup', '--data', $data -Wait -PassThru
Test-Lulus 'bisa ditutup dari luar' ($tutup.ExitCode -eq 2 -and $p.WaitForExit(5000))
Test-Lulus 'tidak ada galat yang dicatat' (-not (Test-Path "$data/galat.txt"))
Get-Content "$data/galat.txt" -ErrorAction SilentlyContinue | Select-Object -First 40
"$gagal gagal"
exit [int]($gagal -gt 0)
