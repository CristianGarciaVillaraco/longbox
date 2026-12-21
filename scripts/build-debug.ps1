# Compila el binario de debug (con CDP habilitado) que usa el harness e2e.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

npx tauri build --debug --no-bundle
