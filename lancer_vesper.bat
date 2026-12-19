@echo off
setlocal
cd /d "%~dp0"

REM Lance Vesper installe, ou une compilation plus recente de ce dossier
powershell -NoProfile -Command "$best = $null; foreach ($p in @(\"$env:LOCALAPPDATA\Vesper\vesper.exe\", 'src-tauri\target\release\vesper.exe', 'src-tauri\target\debug\vesper.exe')) { $f = Get-Item $p -ErrorAction SilentlyContinue; if ($f -and (-not $best -or $f.LastWriteTime -gt $best.LastWriteTime.AddMinutes(1))) { $best = $f } }; if ($best) { Start-Process $best.FullName } else { exit 1 }"

if errorlevel 1 (
  echo Compilation de Vesper en cours...
  cargo build --manifest-path "src-tauri\Cargo.toml"
  if exist "src-tauri\target\debug\vesper.exe" (
    start "" "src-tauri\target\debug\vesper.exe"
  ) else (
    pause
  )
)
