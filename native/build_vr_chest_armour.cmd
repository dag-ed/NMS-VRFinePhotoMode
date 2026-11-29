@echo off
setlocal
if not defined VCToolsInstallDir call "%ProgramFiles(x86)%\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" || exit /b 1
pushd "%~dp0.." || exit /b 1
if not exist build\vr-chest mkdir build\vr-chest
cl /nologo /std:c++17 /O2 /MT /LD native\vr_chest_armour.cpp /Fobuild\vr-chest\vr_chest_armour.obj /link /IMPLIB:build\vr-chest\vr_chest_armour.lib /OUT:build\vr-chest\vr_chest_armour.dll
exit /b %errorlevel%
