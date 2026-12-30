# Each job has its own Windows VM. On that VM, keep every binary and test
# serial, including all users of the Windows copy engine.
param([Parameter(Mandatory)][string] $Shard)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This runner is only for disposable GitHub-hosted jobs.'
}
$plan = Get-Content -LiteralPath test-plan.json -Raw | ConvertFrom-Json -AsHashtable
if (!$plan.Contains($Shard) -or !$plan[$Shard].Count) { throw "Unknown or empty test shard: $Shard" }

if ($plan[$Shard].exe -match '(^|[\\/])(sable|files_guest|files_show)-[0-9a-f]+\.exe$') {
    if ((Get-Service seclogon).StartType -eq 'Disabled') {
        Set-Service seclogon -StartupType Manual
    }
    Start-Service seclogon
    icacls.exe C:/sable-build /grant '*S-1-5-32-545:(OI)(CI)RX'
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}

$failed = @()
foreach ($entry in $plan[$Shard]) {
    $program = (Resolve-Path -LiteralPath $entry.exe).Path
    $filters = @('--test-threads=1')
    if ($entry.Contains('tests')) {
        if (!$entry.tests.Count) { throw "Empty filter for $program" }
        $filters += '--exact'
        $filters += $entry.tests
    }
    Push-Location -LiteralPath $entry.cwd
    try {
        Write-Host "::group::$($entry.exe)"
        & "$PSScriptRoot/ci-windows-test.ps1" -Program $program -TestArgs $filters
        if ($LASTEXITCODE) { $failed += $entry.exe }
    } finally {
        Write-Host '::endgroup::'
        Pop-Location
    }
}
if ($failed.Count) { throw "Failed tests in $($failed -join ', ')" }
