param([Parameter(Mandatory)][int]$ProcessId)
$ErrorActionPreference = 'Stop'
$app = Get-Process -Id $ProcessId
if ($app.ProcessName -ne 'sable') { throw [ArgumentException]::new('ProcessId') }

# Sample one shell process. Skip launch work and keep its helpers separate.
$delay = [Math]::Ceiling(120 - ((Get-Date) - $app.StartTime).TotalSeconds)
if ($delay -gt 0) { Start-Sleep -Seconds $delay }

function Read-SableBoundary {
    $s = Get-CimInstance Win32_Process -Filter "ProcessId=$ProcessId" -Property KernelModeTime, UserModeTime, ReadTransferCount
    if (!$s -or $app.HasExited) { throw [InvalidOperationException]::new('HasExited') }
    [pscustomobject]@{
        Seconds = $timer.Elapsed.TotalSeconds
        CpuMs = ([double]$s.KernelModeTime + $s.UserModeTime) / 1e4
        ReadBytes = [double]$s.ReadTransferCount
    }
}

$timer = [Diagnostics.Stopwatch]::StartNew()
$last = Read-SableBoundary
foreach ($sample in 1..5) {
    $working = $privateBytes = 0.0
    foreach ($second in 1..30) {
        $ms = [int](1000 * ($last.Seconds + $second - $timer.Elapsed.TotalSeconds))
        if ($ms -gt 0) { Start-Sleep -Milliseconds $ms }
        $app.Refresh()
        $working += $app.WorkingSet64
        $privateBytes += $app.PrivateMemorySize64
    }
    $next = Read-SableBoundary
    $dt = $next.Seconds - $last.Seconds
    [pscustomobject]@{
        Sample = $sample
        Seconds = $dt
        CpuMsPerSec = ($next.CpuMs - $last.CpuMs) / $dt
        ReadMBPerSec = ($next.ReadBytes - $last.ReadBytes) / 1e6 / $dt
        WorkingSetMiB = $working / 30 / 1MB
        PrivateMiB = $privateBytes / 30 / 1MB
    }
    $last = $next
}
