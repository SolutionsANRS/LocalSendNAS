# Development mode on Windows: backend (demonstration mode) + Vite dev server.
#   powershell -ExecutionPolicy Bypass -File scripts\dev.ps1
# Web interface with hot reload: http://localhost:5173
# Backend alone (built interface): http://localhost:53380
#
# Demonstration mode simulates the NAS information (model, DSM, volumes) and
# keeps everything under .dev/ — LocalSend transfers are REAL: phones on the
# same network can send files to it.
param(
    [string]$DevDir = (Join-Path (Split-Path -Parent $PSScriptRoot) '.dev')
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
New-Item -ItemType Directory -Force (Join-Path $DevDir 'nas\volume1'), (Join-Path $DevDir 'nas\volume2'), (Join-Path $DevDir 'data') | Out-Null

Push-Location (Join-Path $root 'frontend')
if (-not (Test-Path node_modules)) { npm install }
if (-not (Test-Path dist\index.html)) { npm run build }
Pop-Location

Write-Host "Compilation du backend..."
cargo build --manifest-path (Join-Path $root 'backend\Cargo.toml')
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$exe = Join-Path $root 'backend\target\debug\localsendnas.exe'
$backend = Start-Process -FilePath $exe -ArgumentList 'run', '--demo', (Join-Path $DevDir 'nas'), '--data', (Join-Path $DevDir 'data'), '--verbose' -PassThru -NoNewWindow
try {
    Push-Location (Join-Path $root 'frontend')
    npm run dev
} finally {
    Pop-Location
    if (-not $backend.HasExited) { Stop-Process -Id $backend.Id }
}
