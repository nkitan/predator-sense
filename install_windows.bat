@echo off
setlocal enabledelayedexpansion
title Acer Predator Lighting Installer & Setup (Windows)

echo ============================================================
echo   Acer Predator Helios 16 (PH16-72) Lighting Setup (Windows)
echo ============================================================
echo.

:: 1. Check Python
python --version >nul 2>&1
if %ERRORLEVEL% neq 0 (
    echo [!] Python 3 is not installed or not in your PATH.
    echo     Please install Python 3 from https://www.python.org/ or the Microsoft Store.
    pause
    exit /b 1
)

echo [+] Python detected:
python --version
echo.

:: 2. Install pip dependencies
echo [*] Installing required python libraries (hidapi)...
pip install -r "%SCRIPT_DIR%requirements.txt" --quiet
if %ERRORLEVEL% equ 0 (
    echo [+] hidapi installed successfully.
) else (
    echo [!] Warning: pip install hidapi returned an error code.
    echo     Falling back to bundled DriverStore hidapi.dll.
)
echo.

:: 3. Create convenient command alias
set SCRIPT_DIR=%~dp0
set WRAPPER=%SCRIPT_DIR%predator-lights.bat
echo @echo off > "%WRAPPER%"
echo python "%SCRIPT_DIR%predator_ctl.py" %%* >> "%WRAPPER%"

echo [+] Created shortcut command: predator-lights.bat
echo.
echo ============================================================
echo   Setup Complete!
echo   You can run this anytime with: predator-lights.bat
echo ============================================================
echo.

:: 4. Launch Interactive Menu
python "%SCRIPT_DIR%predator_ctl.py" -i

pause
