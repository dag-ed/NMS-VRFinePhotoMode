# Windows PowerShell. Block/Release need an administrator. Check is read-only.
[CmdletBinding()]
param([Parameter(Mandatory,Position=0)]
      [ValidateSet('Block','Check','Release')][string]$Action)
$ErrorActionPreference = 'Stop'
$name = 'NMSPhotoSaveGuard.OutboundInternet'
$label = 'NMS photo test - game Internet isolation'
$exe = (Get-Item -LiteralPath "E:\SteamLibrary\steamapps\common\No Man's Sky\Binaries\NMS.exe").FullName

function Confirm-Rule($Rule) {
    if (!$Rule) { throw 'The NMS test firewall rule was not found.' }
    $program = ($Rule | Get-NetFirewallApplicationFilter).Program
    $remote = @(($Rule | Get-NetFirewallAddressFilter).RemoteAddress)
    if ($Rule.DisplayName -ne $label -or $Rule.Enabled -ne 'True' -or
        $Rule.Action -ne 'Block' -or $Rule.Direction -ne 'Outbound' -or
        $Rule.Profile -ne 'Any' -or $program -ne $exe -or
        $remote.Count -ne 1 -or $remote[0] -ne 'Internet') {
        throw 'Rule definition differs from the expected game-only block.'
    }
}

$localRules = @(Get-NetFirewallRule -PolicyStore PersistentStore)
$rule = $localRules | Where-Object Name -eq $name
if ($Action -eq 'Release') {
    if (Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'NMSPhotoSaveGuard\active.json')) {
        throw 'Restore and verify the original save before releasing the network block.'
    }
    if (Get-Process -Name NMS -ErrorAction SilentlyContinue) { throw 'Exit NMS first.' }
    if ($rule) {
        Confirm-Rule $rule
        $rule | Remove-NetFirewallRule
    }
    'Test firewall rule released.'
    return
}
if ($Action -eq 'Block' -and !$rule) {
    $rule = New-NetFirewallRule -PolicyStore PersistentStore -Name $name -DisplayName $label -Enabled True -Profile Any -Direction Outbound -Action Block -Program $exe -RemoteAddress Internet
}
Confirm-Rule $rule
$effective = Get-NetFirewallRule -PolicyStore ActiveStore -Name $name
Confirm-Rule $effective
$profiles = @(Get-NetFirewallProfile -PolicyStore ActiveStore)
if ($profiles.Count -ne 3 -or @($profiles | Where-Object Enabled -ne 'True').Count -gt 0) {
    throw 'An active firewall profile is unavailable or disabled.'
}
'Game-only outbound Internet block verified in active Windows Firewall policy.'
