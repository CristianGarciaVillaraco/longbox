$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

npx tauri dev
