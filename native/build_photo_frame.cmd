@echo off
setlocal
if not defined NMS_VR_VCVARS set "NMS_VR_VCVARS=%ProgramFiles(x86)%\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
if not defined VCToolsInstallDir call "%NMS_VR_VCVARS%" || exit /b 1
if not defined NMS_VR_OPENVR_INCLUDE set "NMS_VR_OPENVR_INCLUDE=build\vr-null-714"
pushd "%~dp0.." || exit /b 1
cl /nologo /EHsc /std:c++17 /O2 /LD /MT /I"%NMS_VR_OPENVR_INCLUDE%" native\photo_frame.cpp /Fobuild\photo_frame.obj /link /IMPLIB:build\photo_frame.lib /OUT:research\vr_photo\photo_frame.dll
set result=%errorlevel%
popd
exit /b %result%
