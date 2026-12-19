@echo off
setlocal
cd /d "%~dp0"

REM Lance le binaire le plus recent entre release et debug
powershell -NoProfile -Command "$rel = Get-Item 'src-tauri\target\release\vesper.exe' -ErrorAction SilentlyContinue; $dbg = Get-Item 'src-tauri\target\debug\vesper.exe' -ErrorAction SilentlyContinue; if ($rel -and (-not $dbg -or $rel.LastWriteTime -ge $dbg.LastWriteTime)) { Start-Process $rel.FullName } elseif ($dbg) { Start-Process $dbg.FullName } else { exit 1 }"

if errorlevel 1 (
  echo Compilation de Vesper en cours...
  cargo build --manifest-path "src-tauri\Cargo.toml"
  if exist "src-tauri\target\debug\vesper.exe" (
    start "" "src-tauri\target\debug\vesper.exe"
  ) else (
    pause
  )
)
