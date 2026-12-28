@echo off
rem Double-click for the window, or run "VasleshKon.bat console" for the text menu.
rem Other arguments go to vasleshkon-cli.exe, which also sets the exit code.
rem Works in the program's own folder and in the folder above "App".
setlocal
set "APP=%~dp0"
if exist "%~dp0App\vasleshkon-cli.exe" set "APP=%~dp0App\"
if "%~1"=="" (
    start "" "%APP%vasleshkon.exe"
    exit /b
)
rem (goto) ends this file first and keeps the rest of the line: uninstall deletes the file.
(goto) 2>nul & "%APP%vasleshkon-cli.exe" %*
