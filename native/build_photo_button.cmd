@echo off
setlocal
if not defined NMS_VR_VCVARS set "NMS_VR_VCVARS=%ProgramFiles(x86)%\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
if not defined VCToolsInstallDir call "%NMS_VR_VCVARS%" || exit /b 1
if not defined NMS_VR_OPENVR_INCLUDE set "NMS_VR_OPENVR_INCLUDE=build\vr-null-714"
if not defined NMS_VR_MINHOOK set "NMS_VR_MINHOOK=build\photo-sdk-env\Lib\site-packages"
pushd "%~dp0.." || exit /b 1
cl /nologo /EHsc /std:c++17 /O2 /MD /LD /I"%NMS_VR_OPENVR_INCLUDE%" /I"%NMS_VR_MINHOOK%\include" native\photo_button.cpp /Fobuild\photo_button.obj /link "%NMS_VR_MINHOOK%\lib\minhook.x64.lib" /IMPLIB:build\photo_button.lib /OUT:research\vr_photo\photo_button.dll || exit /b 1
cl /nologo /EHsc /std:c++17 native\check_photo_button.cpp /Fobuild\check_photo_button.obj /Febuild\check_photo_button.exe || exit /b 1
build\check_photo_button.exe
exit /b %errorlevel%
