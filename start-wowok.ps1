$ErrorActionPreference = "Stop"
$winlibs = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT*" -Directory -ErrorAction SilentlyContinue | Select-Object -First 1
if ($winlibs) {
    $mingwBin = Join-Path $winlibs.FullName "mingw64\bin"
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$mingwBin;$env:PATH"
} else {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
}

Set-Location $PSScriptRoot
Write-Host "=====================================================" -ForegroundColor Cyan
Write-Host " 🚀 Menjalankan Wowok (Rust Server + Web + WA Bot)  " -ForegroundColor Cyan
Write-Host "=====================================================" -ForegroundColor Cyan

if (-not (Test-Path "frontend\dist\index.html")) {
    Write-Host "📦 Membuild tampilan Web PWA..." -ForegroundColor Yellow
    Push-Location "frontend"
    npm run build
    Pop-Location
}

if (Test-Path "wa-bridge\package.json") {
    if (-not (Test-Path "wa-bridge\node_modules")) {
        Write-Host "📦 Menginstal dependensi Jembatan WhatsApp..." -ForegroundColor Yellow
        Push-Location "wa-bridge"
        npm install
        Pop-Location
    }
    Write-Host "🤖 Menyalakan Panel Tautkan WhatsApp Bot di http://127.0.0.1:3001 ..." -ForegroundColor Magenta
    Start-Process -FilePath "node" -ArgumentList "index.mjs" -WorkingDirectory (Join-Path $PSScriptRoot "wa-bridge")
}

Write-Host "🦀 Menjalankan Wowok Core Server di http://127.0.0.1:8080 ..." -ForegroundColor Green
cargo run --package wowok-backend
