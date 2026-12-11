@echo off
setlocal
cd /d "%~dp0\.."
if not exist "target\release\termplay.exe" (
  echo No release binary at target\release\termplay.exe. Run: cargo build --release 1>&2
  exit /b 1
)
"target\release\termplay.exe" uninstall %*
exit /b %ERRORLEVEL%
