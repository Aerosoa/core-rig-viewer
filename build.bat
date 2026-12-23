@echo off
rem Builds CORE.exe from the source in this folder. Only needed after changing the code.
rem Needs Rust (GNU toolchain), Node.js and w64devkit. See README.md.
rem   build.bat        build, then wait for a key
rem   build.bat /q     build and close
rem   build.bat /test  only run the tests
setlocal
title Building CORE
cd /d "%~dp0"

rem Everything the build needs or makes stays in this folder, outside the project
set "KIT=%USERPROFILE%\.core-build"
set "DEVKIT=%KIT%\devkit\w64devkit\bin"

rem Tools in that folder come first, then the ones Windows already knows
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
for /d %%d in ("%KIT%\node\node-v*-win-x64") do set "NODE_DIR=%%d"
if defined NODE_DIR set "PATH=%NODE_DIR%;%PATH%"
where cargo >nul 2>nul || goto no_rust
where npm >nul 2>nul || goto no_node
if not exist "%DEVKIT%\windres.exe" goto no_devkit
set "WINDRES=%DEVKIT:\=/%/windres.exe"
set "FLAGS=target.x86_64-pc-windows-gnu.rustflags=['-C','dlltool=%DEVKIT:\=/%/dlltool.exe']"

set "CARGO_TARGET_DIR=%KIT%\target"
if /i "%~1"=="/test" goto test

echo [1/3] Interface
set "npm_config_cache=%KIT%\npm-cache"
set "npm_config_update_notifier=false"
set "npm_config_fund=false"
set "npm_config_audit=false"
set "CORE_DIST=%~dp0ui\dist"
robocopy ui "%KIT%\ui" /MIR /XD node_modules dist /NFL /NDL /NJH /NJS /NP >nul
if errorlevel 8 goto failed
pushd "%KIT%\ui"
if not exist node_modules call npm ci || goto failed
call npm run -s check || goto failed
call npm run -s build || goto failed
popd

echo [2/3] Program (the first time takes a few minutes)
cargo build --release --locked --bin core-rig-viewer --config "%FLAGS%" || goto failed

echo [3/3] Copy
set "LOADER="
for /f "delims=" %%f in ('dir /s /b "%CARGO_TARGET_DIR%\release\WebView2Loader.dll" ^| findstr /i "x64.WebView2Loader"') do set "LOADER=%%f"
if not defined LOADER goto failed
copy /y "%CARGO_TARGET_DIR%\release\core-rig-viewer.exe" CORE.exe >nul || goto in_use
copy /y "%LOADER%" WebView2Loader.dll >nul || goto in_use
echo.
echo Done. Open CORE with start.bat
if /i not "%~1"=="/q" pause
exit /b 0

:test
cargo test --locked --lib --config "%FLAGS%"
set "RESULT=%ERRORLEVEL%"
pause
exit /b %RESULT%

:no_rust
echo Rust is missing. Get it from https://rustup.rs and pick the toolchain stable-x86_64-pc-windows-gnu.
goto failed
:no_node
echo Node.js is missing. Get it from https://nodejs.org
goto failed
:no_devkit
echo w64devkit is missing. Get it from https://github.com/skeeto/w64devkit and unpack it to
echo   %KIT%\devkit\w64devkit
goto failed
:in_use
echo CORE is open. Close it and run this again.
:failed
echo.
echo CORE was not built.
if /i not "%~1"=="/q" pause
exit /b 1
