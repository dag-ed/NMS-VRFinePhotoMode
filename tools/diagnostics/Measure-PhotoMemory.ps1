# Samples Windows GPU counters outside the game. Match the local timestamps
# against the photo exit events and the SteamVR frame submission log.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Csv,
    [int]$ProcessId,
    [ValidateRange(1, 86400)][int]$Seconds = 600,
    [ValidateRange(1, 60)][int]$IntervalSeconds = 2
)
$ErrorActionPreference = 'Stop'
if ($ProcessId) {
    $target = Get-Process -Id $ProcessId
} else {
    $games = @(Get-Process -Name NMS -ErrorAction SilentlyContinue)
    if ($games.Count -ne 1) { throw 'Start a single NMS instance before sampling.' }
    $target = $games[0]
}
$gpuClass = 'Win32_PerfFormattedData_GPUPerformanceCounters_GPU'
$filter = "Name LIKE 'pid_$($target.Id)_%'"
$outputPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Csv)
$stream = [IO.File]::Open($outputPath, 'CreateNew', 'Write', 'Read')
try {
    $writer = [IO.StreamWriter]::new($stream)
    $writer.AutoFlush = $true
    $writer.WriteLine('timestamp,pid,processPrivateBytes,adapter,processDedicatedBytes,processSharedBytes,adapterDedicatedBytes,adapterSharedBytes')
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.Elapsed.TotalSeconds -lt $Seconds -and !$target.HasExited) {
        $stamp = [DateTimeOffset]::Now.ToString('o')
        $target.Refresh()
        if ($target.HasExited) { break }
        $privateBytes = $target.PrivateMemorySize64
        $byAdapter = @{}
        foreach ($item in (Get-CimInstance -ClassName ($gpuClass + 'ProcessMemory') -Filter $filter)) {
            $prefix = "pid_$($target.Id)_"
            if ($item.Name.StartsWith($prefix)) {
                $byAdapter[$item.Name.Substring($prefix.Length)] = $item
            }
        }
        foreach ($adapter in (Get-CimInstance -ClassName ($gpuClass + 'AdapterMemory'))) {
            $usage = $byAdapter[$adapter.Name]
            # Missing process counters stay blank, distinct from a measured zero.
            $writer.WriteLine((@($stamp, $target.Id, $privateBytes, $adapter.Name,
                $usage.DedicatedUsage, $usage.SharedUsage,
                $adapter.DedicatedUsage, $adapter.SharedUsage) -join ','))
        }
        Start-Sleep -Seconds $IntervalSeconds
    }
} finally {
    if ($writer) { $writer.Dispose() }
    $stream.Dispose()
    $target.Dispose()
}
