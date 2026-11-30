# Run from an x64 Visual Studio developer shell with the OpenVR SDK.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OpenVrInclude,
    [Parameter(Mandatory)][string]$OpenVrLibrary,
    [Parameter(Mandatory)][string]$OpenVrDll,
    [Parameter(Mandatory)][string]$OutputDirectory
)

$ErrorActionPreference = 'Stop'
$headers = (Resolve-Path -LiteralPath $OpenVrInclude).Path
$library = (Resolve-Path -LiteralPath $OpenVrLibrary).Path
$runtime = (Resolve-Path -LiteralPath $OpenVrDll).Path
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
if (Test-Path -LiteralPath $output) { throw 'Use a new output directory for the mirror worker' }
New-Item -ItemType Directory -Path $output | Out-Null
$exe = Join-Path $output 'photo_mirror.exe'
$obj = Join-Path $output 'photo_mirror.obj'
$source = Join-Path $PSScriptRoot 'photo_mirror.cpp'
& cl.exe /nologo /O2 /EHsc /std:c++17 "/I$headers" "/Fo$obj" "/Fe$exe" $source $library d3d11.lib dxgi.lib | Out-Host
if ($LASTEXITCODE -ne 0) { throw "Virtual mirror build failed: $LASTEXITCODE" }
Copy-Item -LiteralPath $runtime -Destination (Join-Path $output 'openvr_api.dll')
$exe
