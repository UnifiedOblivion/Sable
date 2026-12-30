# This process already runs under the ordinary desktop account. Keep the
# arguments as literal strings. The pipeline waits for GUI binaries too.
param([Parameter(Mandatory)][string] $Program,
      [Parameter(Mandatory)][string] $ArgumentFile)

$ErrorActionPreference = 'Stop'
$filters = @(Get-Content -LiteralPath $ArgumentFile -Encoding utf8)
if (!$filters.Count) { throw 'Missing test arguments.' }
& $Program @filters | Out-Host
exit $LASTEXITCODE
