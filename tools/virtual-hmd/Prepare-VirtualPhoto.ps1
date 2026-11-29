# Run from an x64 Visual Studio developer shell. Creates a private SteamVR profile.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$SteamVrRoot,
    [Parameter(Mandatory)][string]$OpenVrInclude,
    [string]$OutputDirectory,
    [string]$StockGameRoot
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$runtime = (Resolve-Path -LiteralPath $SteamVrRoot).Path
$startup = Join-Path $runtime 'bin/win64/vrstartup.exe'
$headers = (Resolve-Path -LiteralPath $OpenVrInclude).Path
$header = Join-Path $headers 'openvr_driver.h'
if (!(Test-Path -LiteralPath $startup -PathType Leaf)) {
    throw "SteamVR startup was not found: $startup"
}
if (!(Test-Path -LiteralPath $header -PathType Leaf)) {
    throw "OpenVR driver header was not found: $header"
}
$gameExe = $null
if ($StockGameRoot) {
    $stock = (Resolve-Path -LiteralPath $StockGameRoot).Path
    foreach ($relativePath in 'Binaries/NMS.exe', 'GAMEDATA/PCBANKS/BankSignatures.bin', 'GAMEDATA/INPUT/ACTIONS.JSON', 'GAMEDATA/INPUT/TOUCH.JSON') {
        $file = Get-Item -LiteralPath (Join-Path $stock $relativePath) -ErrorAction SilentlyContinue
        if (!$file -or $file.PSIsContainer -or $file.Length -eq 0) {
            throw "Missing stock game file: $relativePath. Copy PCBANKS in full, including non-PAK files."
        }
    }
    $mods = Join-Path $stock 'GAMEDATA/MODS'
    if ((Test-Path -LiteralPath (Join-Path $stock 'Binaries/xinput9_1_0.dll')) -or
        ((Test-Path -LiteralPath $mods) -and (Get-ChildItem -LiteralPath $mods -Force | Select-Object -First 1))) {
        throw 'The stock test copy contains a proxy DLL or MOD assets.'
    }
    $gameExe = Join-Path $stock 'Binaries/NMS.exe'
}
$compiler = Get-Command cl.exe -CommandType Application
if (!$OutputDirectory) {
    $runId = [Guid]::NewGuid().ToString('N')
    $OutputDirectory = Join-Path $repo "build/virtual-photo/$runId"
}
$run = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
if (Test-Path -LiteralPath $run) {
    throw "Use a new output directory: $run"
}

$config = Join-Path $run 'config'
$logs = Join-Path $run 'logs'
$driver = Join-Path $run 'photohands'
$binary = Join-Path $driver 'bin/win64'
$settings = Join-Path $driver 'resources/settings'
New-Item -ItemType Directory -Path $binary, $settings, $config, $logs -Force | Out-Null
$library = Join-Path $binary 'driver_photohands.dll'
$object = Join-Path $run 'photo_hands.obj'
$importLibrary = Join-Path $run 'driver_photohands.lib'
$source = Join-Path $PSScriptRoot 'photo_hands.cpp'
$arguments = @('/nologo', '/LD', '/O2', '/EHsc', '/std:c++17', '/DNMS_PHOTO_VIRTUAL_DISPLAY',
               "/I$headers", "/Fo$object", "/Fe$library", $source, '/link', "/IMPLIB:$importLibrary", '/MACHINE:X64')
& $compiler.Source @arguments | Out-Host
if ($LASTEXITCODE -ne 0) {
    throw "The virtual HMD driver build failed: $LASTEXITCODE"
}

$manifest = Join-Path $driver 'driver.vrdrivermanifest'
@{name = 'photohands'; alwaysActivate = $true; directory = ''; resourceOnly = $false; hmd_presence = @('*.*')} |
    ConvertTo-Json | Set-Content -LiteralPath $manifest -Encoding ascii
@{driver_photohands = @{enable = $true}} |
    ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $settings 'default.vrsettings') -Encoding ascii
@{
    steamvr = @{forcedDriver = 'photohands'; activateMultipleDrivers = $true; enableHomeApp = $false; requireHmd = $true}
    driver_null = @{enable = $false}
    driver_vrlink = @{enable = $false}
    power = @{pauseCompositorOnStandby = $false; turnOffScreensTimeout = 86400}
} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $config 'steamvr.vrsettings') -Encoding ascii

$handState = Join-Path $run 'hands.txt'
@('-0.18 -0.15 -0.30 0 0 0 0 0 0 0 0 0 0',
  '0.18 -0.15 -0.30 0 0 0 0 0 0 0 0 0 0',
  '0 0 0 0 0 0') | Set-Content -LiteralPath $handState -Encoding ascii
$registry = Join-Path $run 'openvrpaths.vrpath'
$paths = @{
    version = 1
    jsonid = 'vrpathreg'
    runtime = @($runtime)
    config = @($config)
    log = @($logs)
    external_drivers = @($driver)
} | ConvertTo-Json
[IO.File]::WriteAllText($registry, $paths, [Text.UTF8Encoding]::new($false))

[PSCustomObject]@{
    Startup = $startup
    GameExe = $gameExe
    Registry = $registry
    HandState = $handState
    Logs = $logs
}
