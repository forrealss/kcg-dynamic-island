@echo off
rem Membangun bila kodenya berubah, lalu menjalankan HanzDeck versi Rust.
setlocal
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%~dp0"
rem Programnya tidak bisa ditimpa selagi berjalan; cukup buka notch-nya.
tasklist /FI "IMAGENAME eq hanzdeck.exe" 2>nul | find /I "hanzdeck.exe" >nul && (start "" "target\release\hanzdeck.exe" & exit /b 0)
cargo build --release --quiet || (pause & exit /b 1)
start "" "target\release\hanzdeck.exe"
