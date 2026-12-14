# Builds and runs Previ on Windows.
#   .\build.ps1            optimized build, then launch
#   .\build.ps1 -Debug     faster compile, slower app
param([switch]$Debug, [switch]$NoRun)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "Rust isn't installed. Get it from https://rustup.rs (accept the Visual Studio C++ Build Tools prompt), then open a new terminal and run this again." -ForegroundColor Yellow
    exit 1
}

$profile = if ($Debug) { "debug" } else { "release" }
$out = "target\$profile"
New-Item -ItemType Directory -Force $out | Out-Null

# PDF engine (pdfium.dll), pinned to the version Previ is tested with
$dll = "$out\pdfium.dll"
if (-not (Test-Path $dll)) {
    Write-Host "Downloading the PDF engine..."
    $tmp = Join-Path $env:TEMP "previ-pdfium"
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force $tmp | Out-Null
    Invoke-WebRequest "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/8076/pdfium-win-x64.tgz" -OutFile "$tmp\pdfium.tgz"
    tar -xzf "$tmp\pdfium.tgz" -C $tmp
    Copy-Item "$tmp\bin\pdfium.dll" $dll
}

Copy-Item assets\previ-pdf-v2.ico "$out\previ-pdf-v2.ico" -Force
Write-Host "Building Previ ($profile)..."
if ($Debug) { cargo build } else { cargo build --release }
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Built: $out\previ.exe" -ForegroundColor Green
if (-not $NoRun) { Start-Process "$out\previ.exe" }
