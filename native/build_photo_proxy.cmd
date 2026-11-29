@echo off
setlocal
if not defined VCToolsInstallDir call "%NMS_VR_VCVARS%" || exit /b 1
pushd "%~dp0.." || exit /b 1
cl /nologo /EHsc /std:c++17 /O2 /MT /LD native\photo_proxy.cpp /Fobuild\photo_proxy.obj /link shell32.lib /IMPLIB:build\photo_proxy.lib /OUT:build\xinput9_1_0.dll /EXPORT:XInputGetCapabilities,@2 /EXPORT:XInputGetDSoundAudioDeviceGuids,@3 /EXPORT:XInputGetState,@4 /EXPORT:XInputSetState,@5
exit /b %errorlevel%
