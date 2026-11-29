@echo off
py -3.13 "%~dp0setup_photo.py" --copy-launch-option
if errorlevel 1 (
    echo.
    echo Setup failed. Check the message above and see the Python 3.13 installation steps in README.md.
    pause
    exit /b 1
)
echo.
echo Paste the Steam launch option into the No Man's Sky game properties.
pause
