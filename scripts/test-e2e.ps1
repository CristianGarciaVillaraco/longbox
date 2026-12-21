# Requiere haber ejecutado antes build-debug.ps1 (necesita el .exe de debug).
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

npm run test:e2e
