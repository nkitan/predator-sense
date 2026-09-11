@echo off
setlocal enabledelayedexpansion
set SCRIPT_DIR=%~dp0
title Acer Predator Helios 16 Lighting Suite Installer (Windows)

echo ============================================================
echo   Acer Predator Helios 16 (PH16-72) Lighting Setup (Windows)
echo ============================================================
echo.

:: 1. Check Python
where python >nul 2>&1
if %ERRORLEVEL% neq 0 (
    echo [!] Python 3 is not installed or not in your PATH.
    echo     Please install Python 3 from https://www.python.org/ (ensure "Add to PATH" is checked).
    pause
    exit /b 1
)

echo [+] Python detected:
python --version
echo.

:: 2. Upgrade pip and install dependencies
echo [*] Installing required Python libraries (hidapi, pywal, pillow, textual, rich)...
python -m pip install --upgrade pip --quiet
python -m pip install -r "%SCRIPT_DIR%requirements.txt"
if %ERRORLEVEL% equ 0 (
    echo [+] Dependencies installed successfully.
) else (
    echo [!] Warning: pip install reported an error.
    echo     Attempting direct install of core libraries...
    python -m pip install hidapi openrgb-python pywal pillow textual rich windows-curses
)
echo.

:: 3. Create shortcut commands
set WRAPPER=%SCRIPT_DIR%predator-lights.bat
echo @echo off > "%WRAPPER%"
echo python "%SCRIPT_DIR%predator_ctl.py" %%* >> "%WRAPPER%"
echo [+] Created command wrapper: predator-lights.bat

echo.
echo ============================================================
echo   Installation Successful!
echo ============================================================
echo   Run the graphical TUI:        predator-lights.bat
echo   Sync with active wallpaper:   predator-lights.bat --wallpaper
echo   Set static color:             predator-lights.bat --all "#00AEC7"
echo ============================================================
echo.

:: 4. Launch TUI / Menu
set /p LAUNCH="Launch Predator Lighting TUI now? [Y/n]: "
if /i not "%LAUNCH%"=="n" (
    python "%SCRIPT_DIR%predator_ctl.py"
)

pause
