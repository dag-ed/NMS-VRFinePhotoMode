# Run the desktop-only NMS.py photo experiment after starting the isolated game.
$ErrorActionPreference = 'Stop'
$exe = (Get-Item "E:\SteamLibrary\steamapps\common\No Man's Sky\Binaries\NMS.exe").FullName
$game = @(Get-Process -Name NMS)
if ($game.Count -ne 1 -or $game[0].Path -ne $exe -or
    (Get-FileHash -LiteralPath $exe).Hash -ne '092236962EE050E419424699B5C343A0173F7773D5AD0866B7EC366D334C07D4') {
    throw 'Requires the installed 7.14 executable.'
}
$vault = Join-Path $env:LOCALAPPDATA 'NMSPhotoSaveGuard'
$active = Get-Content -Raw -LiteralPath (Join-Path $vault 'active.json') | ConvertFrom-Json
if ($active.source -ne (Join-Path $env:APPDATA 'HelloGames\NMS') -or
    $active.session -notmatch '^\d{8}T\d{6}Z-[0-9a-f]{12}$' -or
    !(Test-Path -LiteralPath (Join-Path $vault "$($active.session)\original") -PathType Container)) {
    throw 'Requires isolated original saves.'
}
$settings = [xml](Get-Content -Raw -LiteralPath (Join-Path (Split-Path $exe) 'SETTINGS\GCUSERSETTINGSDATA.MXML'))
$solo = @($settings.SelectNodes("/Data/Property[@name='Multiplayer']"))
if ($solo.Count -ne 1 -or $solo[0].value -ne 'false') { throw 'Requires multiplayer off.' }
& (Join-Path $PSScriptRoot '..\build\photo-sdk-env\Scripts\python.exe') -u (Join-Path $PSScriptRoot 'run_desktop_photo_sdk.py')
exit $LASTEXITCODE
