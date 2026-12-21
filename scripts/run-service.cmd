@echo off
rem Start the dashboard (scraper + API + UI) for the scheduled task.
rem Logs go to data\service.log (written by scripts\service.mjs).
setlocal
cd /d "%~dp0.."
if not exist data mkdir data

set "NODE=%ProgramFiles%\nodejs\node.exe"
if not exist "%NODE%" set "NODE=node.exe"

"%NODE%" "scripts\service.mjs"
exit /b %ERRORLEVEL%
