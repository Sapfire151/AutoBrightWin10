# Removes AutoBrightness for the current user.
#   irm https://raw.githubusercontent.com/Sapfire151/AutoBrightWin10/HEAD/uninstall.ps1 | iex
$dir = Join-Path $env:LOCALAPPDATA 'AutoBrightWin10'

Get-Process AutoBrightWin10, auto_brightness -ErrorAction SilentlyContinue | Stop-Process -Force -PassThru | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name AutoBrightness -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
Write-Host 'AutoBrightWin10 uninstalled. Your screen stays at its current brightness.'
