<#
.SYNOPSIS
    Builds R.A.V.E.N in release mode and installs R.A.V.E.N.exe onto your Windows Desktop.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\scripts\install-desktop.ps1
#>
[CmdletBinding()]
param(
    [switch]$CreateStartMenuShortcut
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot

Write-Host "=== R.A.V.E.N Desktop Installer ===" -ForegroundColor Cyan

# Ensure Cargo is available
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if (Test-Path $cargoBin) {
        $env:PATH = "$cargoBin;$env:PATH"
    }
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "Cargo / Rust toolchain not found. Install Rust from https://rustup.rs/ and re-run this script."
}

# Auto-detect WinLibs MinGW if installed via winget and not yet on PATH
if (-not (Get-Command windres -ErrorAction SilentlyContinue)) {
    $wingetMinGw = Get-ChildItem -Path (Join-Path $env:LOCALAPPDATA "Microsoft\WinGet\Packages") -Directory -Filter "*WinLibs*" -ErrorAction SilentlyContinue |
        ForEach-Object { Join-Path $_.FullName "mingw64\bin" } |
        Where-Object { Test-Path $_ } |
        Select-Object -First 1
    if ($wingetMinGw) {
        $env:PATH = "$wingetMinGw;$env:PATH"
    }
}

Push-Location $RepoRoot
try {
    Write-Host "[1/3] Building optimized release binary (voice-os-app)..." -ForegroundColor Yellow
    cargo build --release -p voice-os-app
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }

    $builtExe = Join-Path $RepoRoot "target\release\voice-os-app.exe"
    if (-not (Test-Path $builtExe)) {
        throw "Expected release binary not found at $builtExe"
    }

    Write-Host "[2/3] Stopping any running R.A.V.E.N instance..." -ForegroundColor Yellow
    Get-Process -Name "R.A.V.E.N","voice-os-app" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300

    $desktopDir = [Environment]::GetFolderPath("Desktop")
    $desktopExe = Join-Path $desktopDir "R.A.V.E.N.exe"
    $localExe   = Join-Path $RepoRoot "R.A.V.E.N.exe"

    Write-Host "[3/3] Installing R.A.V.E.N.exe to Desktop ($desktopExe)..." -ForegroundColor Yellow
    Copy-Item -Force $builtExe $localExe
    Copy-Item -Force $builtExe $desktopExe

    if ($CreateStartMenuShortcut) {
        $programsDir = [Environment]::GetFolderPath("Programs")
        $shortcutPath = Join-Path $programsDir "R.A.V.E.N.lnk"
        $wsh = New-Object -ComObject WScript.Shell
        $sc = $wsh.CreateShortcut($shortcutPath)
        $sc.TargetPath = $desktopExe
        $sc.WorkingDirectory = $desktopDir
        $sc.Description = "R.A.V.E.N — Rust Agent for Voice Execution & Navigation"
        $sc.Save()
        Write-Host "Created Start Menu shortcut: $shortcutPath" -ForegroundColor Green
    }

    $info = Get-Item $desktopExe
    Write-Host ""
    Write-Host "Installed successfully!" -ForegroundColor Green
    Write-Host "  Desktop Binary : $($info.FullName) ($([math]::Round($info.Length / 1MB, 1)) MB)"
    Write-Host "  Next Step      : Double-click R.A.V.E.N.exe on your Desktop to launch."
} finally {
    Pop-Location
}
