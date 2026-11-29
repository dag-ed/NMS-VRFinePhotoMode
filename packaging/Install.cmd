@echo off
"%~dp0SetupPhoto.exe" --install
set "nmsvr_setup_status=%errorlevel%"
if not "%nmsvr_setup_status%"=="0" echo Setup failed. See README.md before retrying.
pause
exit /b %nmsvr_setup_status%
