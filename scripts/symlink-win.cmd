@echo off
rem Install byk for local development: symlink target\debug\byk.exe into %FCBYK_HOME%\bin (default %USERPROFILE%\.fcbyk\bin).
rem Run from anywhere. Requires Developer Mode or an elevated shell for mklink.
setlocal

if not defined FCBYK_HOME set "FCBYK_HOME=%USERPROFILE%\.fcbyk"
set "BIN=%FCBYK_HOME%\bin"
set "TARGET="

rem Resolve the build output to an absolute path (%~dp0 is this script's dir, with trailing slash).
for %%I in ("%~dp0..\target\debug\byk.exe") do set "TARGET=%%~fI"

if not exist "%TARGET%" (
    echo [error] Build output not found: %TARGET%
    echo [error] Run "cargo build" first.
    exit /b 1
)

if not exist "%BIN%" mkdir "%BIN%"

if exist "%BIN%\byk.exe" del "%BIN%\byk.exe"

mklink "%BIN%\byk.exe" "%TARGET%"
if errorlevel 1 (
    echo [error] Failed to create the symlink.
    echo [error] Enable Developer Mode or run from an elevated shell.
    exit /b 1
)

echo Installed: %BIN%\byk.exe -^> %TARGET%
endlocal
