@echo off
setlocal
if not defined VCToolsInstallDir call "%ProgramFiles(x86)%\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" || exit /b 1
pushd "%~dp0.." || exit /b 1
cl /nologo /EHsc /std:c++17 /O2 /LD /MT /Ibuild\vr-null-714 native\photo_frame.cpp /Fobuild\photo_frame.obj /link /IMPLIB:build\photo_frame.lib /OUT:research\vr_photo\photo_frame.dll
set result=%errorlevel%
popd
exit /b %result%
