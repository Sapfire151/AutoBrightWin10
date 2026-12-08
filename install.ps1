# Installs (or updates) AutoBrightness for the current user. No admin needed.
#   irm https://raw.githubusercontent.com/Sapfire151/AutoBrightWin10/HEAD/install.ps1 | iex
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = 'Tls12'

$dir = Join-Path $env:LOCALAPPDATA 'AutoBrightWin10'
$exe = Join-Path $dir 'AutoBrightWin10.exe'
$url = 'https://github.com/Sapfire151/AutoBrightWin10/releases/download/latest/auto_brightness.exe'

New-Item -ItemType Directory -Force $dir | Out-Null
# Download first, so a failed download never leaves you without a working copy.
Invoke-WebRequest $url -OutFile "$exe.new" -UseBasicParsing

# auto_brightness = process name of copies installed before the rename.
Get-Process AutoBrightWin10, auto_brightness -ErrorAction SilentlyContinue | Stop-Process -Force -PassThru | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
Move-Item -Force "$exe.new" $exe

# Start with Windows (per user).
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name AutoBrightness -Value "`"$exe`""
Start-Process $exe
Write-Host "AutoBrightWin10 installed to $dir and running. It starts with Windows and updates itself."
