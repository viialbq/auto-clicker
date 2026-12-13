$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$rustc = "$env:USERPROFILE\.cargo\bin\rustc.exe"
if (-not (Test-Path $rustc)) { $rustc = "rustc" }

& $rustc --edition 2021 -O `
    -C panic=abort `
    -C lto=fat `
    -C codegen-units=1 `
    -C strip=symbols `
    -C debuginfo=0 `
    -C target-feature=+crt-static `
    autoclicker.rs -o autoclicker.exe

if ($LASTEXITCODE -ne 0) { throw "build failed" }

$size = [math]::Round((Get-Item autoclicker.exe).Length / 1KB)
Write-Host "OK: autoclicker.exe ($size KB)" -ForegroundColor Green
