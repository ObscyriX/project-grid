@echo off
rem Removes everything that build.bat can make again, so the folder is small enough to zip and copy.
rem It does not touch the source, the docs, or your projects (those are in .aic in your home folder).
setlocal
cd /d "%~dp0"

tasklist /fi "imagename eq aic-server.exe" 2>nul | find /i "aic-server.exe" >nul
if not errorlevel 1 goto :running

for %%D in ("target" "ui\node_modules" "ui\dist") do (
  if exist "%%~D" (
    echo Removing %%~D ...
    rmdir /s /q "%%~D"
  )
)
for %%D in ("target" "ui\node_modules" "ui\dist") do if exist "%%~D" goto :left

echo.
echo Clean. Run build.bat to build again.
exit /b 0

:running
echo aic-server is running, so its files cannot be removed. Stop it and run this again.
exit /b 1

:left
echo.
echo Some files could not be removed. Close any program that has them open and run this again.
exit /b 1
