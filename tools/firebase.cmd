@echo off
rem Runs Firebase's own program, which uploads the website. See docs\RELEASING.md, "Put it online".
rem The variable makes the download start directly, without its welcome window.
setlocal
set FIREPIT_VERSION=1
set NODE_NO_WARNINGS=1
cd /d "%~dp0.."
if not exist target\firebase\firebase.exe (echo Save https://firebase.tools/bin/win/instant/latest as target\firebase\firebase.exe first.& exit /b 1)
target\firebase\firebase.exe %*
