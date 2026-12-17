@echo off
setlocal
cd /d "%~dp0"
echo HaxAdCore - Sala online
echo Edita sala.json antes de empezar. Para cerrar la sala pulsa Ctrl+C.
echo Obten tu token en https://www.haxball.com/headlesstoken
powershell.exe -NoProfile -Command "if (-not $env:HAXBALL_TOKEN) { $env:HAXBALL_TOKEN = [System.Net.NetworkCredential]::new('', (Read-Host 'Pega tu token (oculto)' -AsSecureString)).Password }; & '.\HaxAdCore Room.exe'; exit $LASTEXITCODE"
pause
