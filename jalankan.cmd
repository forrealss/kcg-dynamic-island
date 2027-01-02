@echo off
rem Membangun bila kodenya berubah, lalu menjalankan KCG Notch.
setlocal
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0"
rem Programnya tidak bisa ditimpa selagi berjalan; cukup buka notch-nya.
tasklist /FI "IMAGENAME eq kcgnotch.exe" 2>nul | find /I "kcgnotch.exe" >nul && (start "" "target\release\kcgnotch.exe" & exit /b 0)
cargo build --release --quiet || (pause & exit /b 1)
start "" "target\release\kcgnotch.exe"
