@echo off
rem Starts aic. Any option of aic-server can follow, for example: run.bat --port 9000 --lan
rem   run.bat                      start with the normal engine resolution
rem   run.bat demo                 start with the stand-in engine
rem   run.bat check --model NAME   the first-run check
setlocal
cd /d "%~dp0"
set "SERVER=%~dp0target\release\aic-server.exe"
set "FAKE=%~dp0target\release\fake-pi.exe"
if not exist "%SERVER%" goto :not_built

set "MODE=serve"
set "DEMO="
set "OWN_ENGINE="
set "OWN_ROOT="
set "ARGS="
set "ENGINE="
set "ROOT="
if /i "%~1"=="demo" set "DEMO=1" & shift
if /i "%~1"=="check" set "MODE=check" & shift

:collect
if "%~1"=="" goto :engine
if /i "%~1"=="--engine-command" set "OWN_ENGINE=1"
if /i "%~1"=="--root" set "OWN_ROOT=1"
set ARGS=%ARGS% %1
shift
goto :collect

:engine
if defined OWN_ENGINE goto :start
if defined DEMO goto :demo
goto :start

:demo
if not exist "%FAKE%" goto :not_built
set ENGINE=--engine-command "%FAKE%"
if /i "%MODE%"=="check" goto :start
if not defined OWN_ROOT set ROOT=--root "%TEMP%\aic-demo"
echo Demo: the stand-in for the agent engine answers, not a real model. Set a card's model to
echo scenario:echo, scenario:tool or scenario:slow.
if not defined OWN_ROOT echo Demo projects are kept in %TEMP%\aic-demo, apart from your real ones.
echo.

:start
if /i "%MODE%"=="check" goto :check
if not exist "%~dp0ui\dist\index.html" goto :not_built
echo Open the address below in a browser. Press Ctrl+C here to stop.
echo.
"%SERVER%" --ui "%~dp0ui\dist" %ROOT% %ARGS% %ENGINE%
exit /b %errorlevel%

:check
"%SERVER%" check %ARGS% %ENGINE%
exit /b %errorlevel%

:not_built
echo aic is not built yet. Run build.bat first.
exit /b 1
