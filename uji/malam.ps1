# Mencoba ubin cahaya malam di Windows 11 sungguhan: menekannya harus mengganti tombol Night light di Pengaturan Windows juga.
#   uji/malam.ps1 <program> <folder foto>
# Hanya untuk mesin GitHub. Windows Server tidak mendukung Night light, jadi perlu mesin Windows 11.
param([string]$Program, [string]$Foto)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/layar.ps1"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$Program = (Resolve-Path $Program).Path
$Foto = (New-Item -ItemType Directory -Force $Foto).FullName
$data = Join-Path ([IO.Path]::GetTempPath()) "kcgnotch-malam-$PID"
New-Item -ItemType Directory $data | Out-Null
@{ Greeting = $false; Language = 'Indonesian'; Pages = @('Control', 'Home'); LastPage = 'Control'; Fullscreen = 'Keep' } | ConvertTo-Json | Set-Content "$data/pengaturan.json" -Encoding utf8NoBOM
$gagal = 0
function Test-Lulus([string]$apa, $hasil) { if ($hasil) { "lulus: $apa" } else { "GAGAL: $apa; di depan $([Layar]::Depan())"; $script:gagal++ } }
$akar = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current'
function Get-Catatan { Get-ChildItem $akar -ErrorAction SilentlyContinue | Where-Object PSChildName -Match 'bluelightreductionstate' | ForEach-Object { Get-ChildItem $_.PSPath } | ForEach-Object { ($_.GetValue('Data') | ForEach-Object { $_.ToString('X2') }) -join ' ' } }
# Keadaan menurut Windows sendiri: nama tombol di halaman Night light.
function Get-Windows {
    $syarat = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Button)
    foreach ($e in [Windows.Automation.AutomationElement]::RootElement.FindAll('Descendants', $syarat)) { if ($e.Current.AutomationId -match 'BlueLight_ManualToggle(On|Off)') { return $(if ($Matches[1] -eq 'Off') { 'menyala' } else { 'mati' }) } }
    'tidak terbaca'
}
function Push-Ubin {
    $k = [Layar]::Skala()
    [Layar]::Ke([int]([Layar]::Lebar / 2), 3)
    $buka = Wait-Sampai { (Get-Jendela $p.Id 'KCG Notch').Tinggi -gt 200 } 10; Start-Sleep 1
    $x = [int]([Layar]::Lebar / 2 + 237 * $k); $y = [int](265 * $k)
    # Mesinnya kadang menampilkan jendelanya sendiri di atas semuanya, dan kliknya jatuh ke sana.
    if (-not (Wait-Sampai { [Layar]::PemilikDi($x, $y) -eq $p.Id } 5)) { "   ubinnya tertutup $([Layar]::Di($x, $y)), terbuka: $buka" }
    [Layar]::Klik($x, $y); Start-Sleep 2
}

"mesin: $((Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').DisplayVersion) $((Get-CimInstance Win32_OperatingSystem).BuildNumber), skala $([Layar]::Skala())"
# Mesinnya menampilkan ajakan masuk akun Microsoft sepenuh layar, di atas semuanya.
Get-Process WWAHost -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 2
(New-Object -ComObject Shell.Application).MinimizeAll()
Start-Process 'ms-settings:nightlight'
Test-Lulus 'halaman Night light milik Windows terbuka' (Wait-Sampai { (Get-Windows) -ne 'tidak terbaca' } 25 500)
"catatan awal: $(Get-Catatan)"
$p = Start-Process $Program -ArgumentList '--mulai', '--data', $data -PassThru
Test-Lulus 'programnya jalan' (Wait-Sampai { Get-Jendela $p.Id 'KCG Notch' } 15)
Start-Sleep 4
foreach ($kali in 1..4) {
    $mau = if ((Get-Windows) -eq 'menyala') { 'mati' } else { 'menyala' }
    Get-Process WWAHost -ErrorAction SilentlyContinue | Stop-Process -Force
    Push-Ubin; Save-Layar "$Foto/40-malam-$kali.png"
    Test-Lulus "ubinnya ditekan ke-$kali, dan menurut Windows cahaya malamnya $mau" (Wait-Sampai { (Get-Windows) -eq $mau } 8 300)
    "   catatan: $(Get-Catatan)"
    [Layar]::Ke([int]([Layar]::Lebar / 2), 620); Start-Sleep 2
}
$tutup = Start-Process $Program -ArgumentList '--tutup', '--data', $data -Wait -PassThru
Test-Lulus 'bisa ditutup, dan tidak ada galat yang dicatat' ($tutup.ExitCode -eq 2 -and $p.WaitForExit(5000) -and -not (Test-Path "$data/galat.txt"))
Get-Content "$data/galat.txt" -ErrorAction SilentlyContinue | Select-Object -First 40
"$gagal gagal"
exit [int]($gagal -gt 0)
