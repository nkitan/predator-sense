# Acer Predator Helios 16 Lighting Setup (PowerShell)
$ErrorActionPreference = "Stop"

Write-Host "============================================================" -ForegroundColor Cyan
Write-Host "  Acer Predator Helios 16 (PH16-72) Lighting Setup (Windows)" -ForegroundColor Cyan
Write-Host "============================================================" -ForegroundColor Cyan
Write-Host ""

# Check Python
try {
    $pyVer = python --version 2>&1
    Write-Host "[+] Python detected: $pyVer" -ForegroundColor Green
} catch {
    Write-Host "[!] Python 3 not found. Please install Python 3." -ForegroundColor Red
    Exit 1
}

# Install hidapi
Write-Host "[*] Installing Python hidapi library..." -ForegroundColor Yellow
try {
    pip install -r "\requirements.txt" --quiet
    Write-Host "[+] hidapi installed successfully." -ForegroundColor Green
} catch {
    Write-Host "[!] Pip install returned warning/error, using bundled DLL." -ForegroundColor Yellow
}

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$wrapperPath = Join-Path $scriptDir "predator-lights.bat"
"@echo off`npython `"$scriptDir\predator_ctl.py`" %*" | Set-Content -Path $wrapperPath -Encoding Ascii
Write-Host "[+] Created command: $wrapperPath" -ForegroundColor Green
Write-Host ""

Write-Host "============================================================" -ForegroundColor Cyan
Write-Host "  Setup Complete! Starting interactive color chooser..." -ForegroundColor Cyan
Write-Host "============================================================" -ForegroundColor Cyan
Write-Host ""

python "$scriptDir\predator_ctl.py" -i
