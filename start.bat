@echo off
rem Opens CORE. Nothing is installed, and nothing on this PC is changed.
if exist "%~dp0CORE.exe" goto open
echo CORE.exe is missing. Run build.bat first.
pause
exit /b 1

:open
start "" "%~dp0CORE.exe"
