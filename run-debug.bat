@echo off
rem Starts aic in debug mode: run.bat, plus a searchable log of the run in the folder "logs" beside this file.
rem   run-debug.bat            with the normal engine resolution
rem   run-debug.bat demo       with the stand-in engine
rem Options of aic-server can follow, as with run.bat.
setlocal
if /i "%~1"=="check" goto :no_check

echo Debug mode. A log of this run is written under:
echo   %~dp0logs
echo The newest run folder is named in logs\latest.txt. Start with errors.jsonl in it;
echo README.md in the same folder says how to search the rest.
echo The log holds everything the agents read and write. Keep it private.
echo.
call "%~dp0run.bat" %* --debug-dir "%~dp0logs"
exit /b %errorlevel%

:no_check
echo The check has no debug mode: it already saves every record the engine sends. Use run.bat check.
exit /b 1