# Win11 Theme Studio - One-Click Windows Installer
$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$rootDir = Split-Path -Parent $scriptDir
$exePath = Join-Path $rootDir "target\release\win11-theme-studio.exe"

if (-not (Test-Path $exePath)) {
    Write-Host "Chua tim thay file release. Dang bien dich (cargo build --release)..." -ForegroundColor Cyan
    Push-Location $rootDir
    cargo build --release
    Pop-Location
}

if (-not (Test-Path $exePath)) {
    Write-Error "Khong tim thay $exePath sau khi bien dich."
    exit 1
}

Write-Host "Dang cai dat Win11 Theme Studio vao he thong Windows..." -ForegroundColor Green
& $exePath --install --desktop-shortcut
Write-Host "Hoan tat! Ban co the mo Win11 Theme Studio tu Start Menu hoac Desktop." -ForegroundColor Green
