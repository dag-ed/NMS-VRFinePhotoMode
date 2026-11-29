@echo off
py -3.11 "%~dp0setup_photo.py" --copy-launch-option
if errorlevel 1 (
    echo.
    echo Setup failed. Check the message above and verify that 64-bit Python 3.11 is installed.
    pause
    exit /b 1
)
echo.
echo Paste the Steam launch option into the No Man's Sky game properties.
pause
