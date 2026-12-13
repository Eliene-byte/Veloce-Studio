@echo off
rem Veloce Studio (Web): duplo clique para abrir o aplicativo no navegador.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0ABRIR-VELOCE-WEB.ps1"
if errorlevel 1 pause
