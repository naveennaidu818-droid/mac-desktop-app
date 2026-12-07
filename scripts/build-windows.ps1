<#
.SYNOPSIS
  Build VitelGlobal Desktop for Windows (NSIS EXE + WiX MSI) using Tauri 2.
.DESCRIPTION
  Verifies Rust, MSVC, and Node.js prerequisites, installs npm dependencies if needed,
  and produces signed/unsigned Windows installers depending on environment variables.
  Set TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD in CI for updater signatures.
#>
[CmdletBinding()]
param(
    [switch]$DebugBuild,
    [string]$Bundles = "nsis,msi"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    foreach ($cmd in @("rustc", "cargo", "node", "npm")) {
        if (-not (Get-Command $cmd -ErrorAction SilentlyContinue)) {
            throw "Required tool '$cmd' was not found in PATH. See docs/WINDOWS-BUILD.md."
        }
    }

    if (-not (Test-Path (Join-Path $RepoRoot "node_modules"))) {
        Write-Host "Installing npm dependencies..."
        npm ci
        if ($LASTEXITCODE -ne 0) { throw "npm ci failed" }
    }

    Write-Host "Running Rust unit tests..."
    cargo test --manifest-path "src-tauri\Cargo.toml"
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }

    $tauriArgs = @("tauri", "build", "--target", "x86_64-pc-windows-msvc", "--bundles", $Bundles)
    if ($DebugBuild) {
        $tauriArgs += "--debug"
    }

    Write-Host "Building VitelGlobal Desktop for Windows ($Bundles)..."
    npx @tauriArgs
    if ($LASTEXITCODE -ne 0) { throw "tauri build failed" }

    $profileDir = if ($DebugBuild) { "debug" } else { "release" }
    $targetDir = Join-Path $RepoRoot "src-tauri\target\x86_64-pc-windows-msvc\$profileDir"
    $distDir = Join-Path $RepoRoot "dist"
    New-Item -ItemType Directory -Force -Path $distDir | Out-Null

    # 1. Copy Portable .exe
    $portableExe = Join-Path $targetDir "vitelglobal-desktop.exe"
    if (Test-Path $portableExe) {
        Copy-Item $portableExe (Join-Path $distDir "VitelGlobal-portable-x64.exe") -Force
        Write-Host "Copied portable EXE to dist\VitelGlobal-portable-x64.exe"
    }

    # 2. Copy NSIS Installer .exe
    $nsisDir = Join-Path $targetDir "bundle\nsis"
    if (Test-Path $nsisDir) {
        Get-ChildItem $nsisDir -Filter "*-setup.exe" | ForEach-Object {
            Copy-Item $_.FullName (Join-Path $distDir $_.Name) -Force
            Write-Host "Copied installer EXE to dist\$($_.Name)"
        }
    }

    # 3. Copy MSI Installer (if built)
    $msiDir = Join-Path $targetDir "bundle\msi"
    if (Test-Path $msiDir) {
        Get-ChildItem $msiDir -Filter "*.msi" | ForEach-Object {
            Copy-Item $_.FullName (Join-Path $distDir $_.Name) -Force
            Write-Host "Copied MSI installer to dist\$($_.Name)"
        }
    }

    Write-Host "Windows build completed. Portable & Installer artifacts are in $distDir"
}
finally {
    Pop-Location
}
