@echo off
setlocal
cd /d "%~dp0"
set "NODE_OPTIONS="
set "NODE_PATH="
if /i "%~1"=="--check" goto validate
"C:\Program Files\nodejs\node.exe" "%~dp0desktop\open.cjs" operator
if errorlevel 1 pause
exit /b %errorlevel%
:validate
"C:\Program Files\nodejs\node.exe" "%~dp0desktop\open.cjs" operator --check
exit /b %errorlevel%
