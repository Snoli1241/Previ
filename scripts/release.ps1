# Publishes a new version: bumps the version in Cargo.toml, commits, tags and pushes.
# GitHub Actions then builds the installer and every installed copy of Previ updates itself.
#   .\scripts\release.ps1 0.2.0
param([Parameter(Mandatory = $true)][string]$Version)
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot)
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Use a version like 0.2.0" }
if (git status --porcelain) { throw "Commit or stash your changes first." }
$toml = Get-Content Cargo.toml -Raw
$toml = [regex]::Replace($toml, '(?m)^version = "[^"]+"', "version = `"$Version`"", 1)
Set-Content Cargo.toml $toml -NoNewline
cargo update -p previ --offline 2>$null
git add Cargo.toml Cargo.lock
git commit -m "Release v$Version"
git tag "v$Version"
git push
git push origin "v$Version"
Write-Host "Pushed v$Version. The installer will appear under Releases in a few minutes." -ForegroundColor Green
