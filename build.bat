@echo off
rem Builds the core and the page. Run it once, and again after the code changes.
setlocal
cd /d "%~dp0"

where node >nul 2>nul
if errorlevel 1 if exist "%ProgramFiles%\nodejs\node.exe" set "PATH=%ProgramFiles%\nodejs;%PATH%"

where cargo >nul 2>nul
if errorlevel 1 goto :no_rust
where node >nul 2>nul
if errorlevel 1 goto :no_node

tasklist /fi "imagename eq aic-server.exe" 2>nul | find /i "aic-server.exe" >nul
if not errorlevel 1 (
    echo Stopping running aic-server.exe...
    taskkill /f /im aic-server.exe >nul 2>nul
    timeout /t 1 /nobreak >nul
)

echo [1/3] Building the core...
cargo build --release
if errorlevel 1 goto :failed

echo.
echo [2/3] Installing the page's packages...
pushd ui
call npm install
if errorlevel 1 goto :failed_ui

echo.
echo [3/3] Building the page...
call npm run build
if errorlevel 1 goto :failed_ui
popd

echo.
echo Built. Start it with: run.bat
exit /b 0

:no_rust
echo Rust was not found. Install it from https://rustup.rs and open a new command prompt.
exit /b 1

:no_node
echo Node.js 22.19 or newer was not found. Install it from https://nodejs.org and open a new command prompt.
exit /b 1

:failed_ui
popd
:failed
echo.
echo The build failed. The lines above say why.
exit /b 1
