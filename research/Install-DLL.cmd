@echo off
"%~dp0runtime\python.exe" "%~dp0setup_photo.py" --dll
if errorlevel 1 (
    echo.
    echo Setup failed. See README.md in this folder.
    pause
    exit /b 1
)
pause
