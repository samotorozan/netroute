@echo off
rem Runs the new Rust engine (replaces start.cmd). Asks for admin rights, then
rem keeps routing on until Ctrl+C or the window is closed (routes are cleaned up).
rem Change apps from a normal window: target\debug\netroute.exe set Discord.exe mobile
set "EXE=%~dp0..\target\debug\netroute.exe"
if not exist "%EXE%" (
  echo netroute.exe not built yet: run "cargo build" in %~dp0..
  pause
  exit /b 1
)
net session >nul 2>&1
if errorlevel 1 (
  powershell -NoProfile -Command "Start-Process -Verb RunAs -FilePath '%~f0'"
  exit /b
)
"%EXE%" run
pause
