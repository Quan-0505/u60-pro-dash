@echo off
setlocal
cd /d "%~dp0"
set "NODE_OPTIONS="
set "NODE_PATH="
if /i "%~1"=="--check" goto validate
"C:\Program Files\nodejs\node.exe" "%~dp0desktop\open.cjs" viewer
if errorlevel 1 pause
exit /b %errorlevel%
:validate
"C:\Program Files\nodejs\node.exe" "%~dp0desktop\open.cjs" viewer --check
exit /b %errorlevel%
