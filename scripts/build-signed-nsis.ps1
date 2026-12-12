$ErrorActionPreference = "Stop"

$keyPath = Join-Path $env:USERPROFILE ".tauri\stock-helper-windows.key"
if (-not (Test-Path $keyPath)) {
    Write-Error "未找到更新签名私钥：$keyPath"
    exit 1
}

$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content -Path $keyPath -Raw).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""

$projectRoot = Split-Path -Parent $PSScriptRoot
Push-Location $projectRoot
try {
    pnpm tauri build
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
