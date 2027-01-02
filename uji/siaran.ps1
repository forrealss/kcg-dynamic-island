# Mencoba tanda di bar atas dengan Chrome dan Edge yang benar-benar membagikan layar: tandanya muncul, dan menekannya menghentikannya.
#   uji/siaran.ps1 <program> <folder foto>
# Hanya untuk mesin GitHub: mouse dan browsernya benar-benar dipakai. Mesinnya tidak punya mic, jadi panggilannya dicoba lewat tesnya.
param([string]$Program, [string]$Foto)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/layar.ps1"
$Program = (Resolve-Path $Program).Path
$Foto = (New-Item -ItemType Directory -Force $Foto).FullName
$data = Join-Path ([IO.Path]::GetTempPath()) "kcgnotch-siaran-$PID"
New-Item -ItemType Directory $data | Out-Null
@{ Greeting = $false; Language = 'Indonesian'; BarOn = $true; BarAutoHide = $false; BarRight = @('Volume', 'Search', 'Control', 'Clock') } | ConvertTo-Json | Set-Content "$data/pengaturan.json" -Encoding utf8NoBOM
$gagal = 0
function Test-Lulus([string]$apa, $hasil) { if ($hasil) { "lulus: $apa" } else { "GAGAL: $apa; di depan $([Layar]::Depan())"; $script:gagal++ } }

# Halaman rapat contoh: membagikan layar setelah ditekan, dan punya tombol untuk mengakhiri panggilannya.
$laman = Join-Path ([IO.Path]::GetTempPath()) 'rapat.html'
@'
<!doctype html><meta charset=utf-8><title>Rapat uji</title>
<button onclick="mulai()" style="position:fixed;inset:0 0 120px 0;font-size:40px">Mulai</button>
<button aria-label="Mute" style="position:fixed;bottom:20px;left:130px;height:60px">M</button>
<button aria-label="Leave" style="position:fixed;bottom:20px;left:230px;height:60px" onclick="document.title='salah tombol'">L</button>
<button aria-label="Leave call (ctrl + shift + h)" onclick="document.title='panggilan berakhir';this.remove()" style="position:fixed;bottom:20px;left:20px;width:90px;height:60px">X</button>
<script>
async function mulai() {
  try {
    const s = await navigator.mediaDevices.getDisplayMedia({ video: true });
    document.title = 'sedang berbagi'; s.getVideoTracks()[0].onended = () => document.title = 'berhenti berbagi';
  } catch (e) { document.title = 'gagal ' + e.name }
}
</script>
'@ | Set-Content $laman -Encoding utf8
$browser = @(
    @{ Nama = 'Chrome'; Proses = 'chrome'; Jalur = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe" }
    @{ Nama = 'Edge'; Proses = 'msedge'; Jalur = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe" }
)
function Judul([string]$proses) { @(Get-Process $proses -ErrorAction SilentlyContinue | ForEach-Object { [Layar]::Milik($_.Id) } | ForEach-Object Judul) -join ' | ' }
# Titik tengah alas berwarna merah di bar atas, yaitu tanda layar yang sedang dibagikan.
function Get-Merah {
    $b = [Drawing.Bitmap]::new([Layar]::Lebar, 30); $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose()
    $kolom = for ($x = [int]([Layar]::Lebar / 2); $x -lt [Layar]::Lebar; $x++) { $c = $b.GetPixel($x, 7); if ($c.R -gt 225 -and $c.G -in 45..95 -and $c.B -in 35..85) { $x } }
    $b.Dispose()
    if (@($kolom).Count -ge 8) { [int](($kolom | Measure-Object -Average).Average) }
}

(New-Object -ComObject Shell.Application).MinimizeAll()
[Layar]::Animasi($true)
$p = Start-Process $Program -ArgumentList '--mulai', '--data', $data -PassThru
Test-Lulus 'bar atas tampil' (Wait-Sampai { Get-Jendela $p.Id 'Bar atas KCG Notch' } 15)
Start-Sleep 3; Save-Layar "$Foto/30-sebelum.png"
Test-Lulus 'tanpa berbagi layar tidak ada tandanya' (-not (Get-Merah))
foreach ($w in $browser) {
    $n = $w.Nama; $milik = { Judul $w.Proses }
    Start-Process $w.Jalur -ArgumentList "--user-data-dir=`"$data\$($w.Proses)`"", '--lang=en-US', '--no-first-run', '--no-default-browser-check', '--disable-sync', '--auto-select-desktop-capture-source=Screen', '--auto-select-desktop-capture-source=Entire', '--window-position=40,60', '--window-size=900,600', '--new-window', "`"$laman`""
    Test-Lulus "halaman rapatnya terbuka di $n" (Wait-Sampai { (& $milik) -match 'Rapat uji' } 30)
    Start-Sleep 3; [Layar]::Klik(460, 390)
    Test-Lulus "$n membagikan layar" (Wait-Sampai { (& $milik) -match 'sedang berbagi' } 15)
    Test-Lulus "tandanya muncul di bar atas ($n)" (Wait-Sampai { $script:x = Get-Merah; $x } 10)
    Start-Sleep 1; Save-Layar "$Foto/31-berbagi-$n.png"
    if ($x) {
        [Layar]::Klik($x, 14)
        Test-Lulus "menekan kotaknya menghentikan layar yang dibagikan ($n)" (Wait-Sampai { (& $milik) -match 'berhenti berbagi' } 10)
        Test-Lulus "tandanya hilang lagi ($n)" (Wait-Sampai { -not (Get-Merah) } 10)
    }
    $env:KCGNOTCH_BROWSER = $w.Jalur
    $hasil = cargo test --locked -- --ignored --exact win::live::tests::panggilan_di_browser_bisa_diakhiri 2>&1; $kode = $LASTEXITCODE
    if ($kode) { $hasil | Select-Object -Last 12 }
    Test-Lulus "panggilan di halamannya diakhiri, dengan tombol yang benar ($n)" ($kode -eq 0 -and (& $milik) -match 'panggilan berakhir')
    Get-Process $w.Proses -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep 2
}
$p.Refresh(); $awal = $p.TotalProcessorTime; Start-Sleep 8; $p.Refresh()
'RAM {0:n0} MB, CPU {1:n1}% dari satu inti dengan pemantaunya menyala' -f ($p.WorkingSet64 / 1MB), (($p.TotalProcessorTime - $awal).TotalSeconds / 8 * 100)
$tutup = Start-Process $Program -ArgumentList '--tutup', '--data', $data -Wait -PassThru
Test-Lulus 'bisa ditutup, dan tidak ada galat yang dicatat' ($tutup.ExitCode -eq 2 -and $p.WaitForExit(5000) -and -not (Test-Path "$data/galat.txt"))
Get-Content "$data/galat.txt" -ErrorAction SilentlyContinue | Select-Object -First 40
"$gagal gagal"
exit [int]($gagal -gt 0)
