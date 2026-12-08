# Removes AutoBrightness for the current user.
#   irm https://raw.githubusercontent.com/Sapfire151/Auto-brightness-for-Windows-10/HEAD/uninstall.ps1 | iex
$dir = Join-Path $env:LOCALAPPDATA 'AutoBrightness'

Get-Process auto_brightness -ErrorAction SilentlyContinue | Stop-Process -Force -PassThru | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name AutoBrightness -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
Write-Host 'AutoBrightness uninstalled. Your screen stays at its current brightness.'
