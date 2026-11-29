@echo off
setlocal
if not defined VCToolsInstallDir call "%ProgramFiles(x86)%\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" || exit /b 1
pushd "%~dp0.." || exit /b 1
cl /nologo /EHsc /std:c++17 /O2 /MD /LD /Ibuild\vr-null-714 /Ibuild\photo-sdk-env\Lib\site-packages\include native\photo_button.cpp /Fobuild\photo_button.obj /link build\photo-sdk-env\Lib\site-packages\lib\minhook.x64.lib /IMPLIB:build\photo_button.lib /OUT:research\vr_photo\photo_button.dll || exit /b 1
cl /nologo /EHsc /std:c++17 native\check_photo_button.cpp /Fobuild\check_photo_button.obj /Febuild\check_photo_button.exe || exit /b 1
build\check_photo_button.exe
exit /b %errorlevel%
