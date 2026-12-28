# Win11 Theme Studio - Clean Windows Uninstaller
$ErrorActionPreference = "Stop"

$installedExe = Join-Path $env:LOCALAPPDATA "Programs\Win11ThemeStudio\Win11ThemeStudio.exe"
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$rootDir = Split-Path -Parent $scriptDir
$localExe = Join-Path $rootDir "target\release\Win11ThemeStudio.exe"

if (Test-Path $installedExe) {
    & $installedExe --uninstall
} elseif (Test-Path $localExe) {
    & $localExe --uninstall
} else {
    Write-Host "Win11 Theme Studio chua duoc cai dat." -ForegroundColor Yellow
}
