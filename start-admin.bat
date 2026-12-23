@echo off
rem Opens CORE with administrator rights, so Windows also hands out the readings it
rem keeps for administrators. Windows asks for permission first. CORE still only reads.
if exist "%~dp0CORE.exe" goto open
echo CORE.exe is missing. Run build.bat first.
pause
exit /b 1

:open
start "" "%~dp0CORE.exe" --admin
