# PowerShell 7. Build Sable-Setup-x64.exe from the tested release executable.
# Needs Inno Setup 6: winget install JRSoftware.InnoSetup
[CmdletBinding()]
param(
    [string]$Executable = (Join-Path $PSScriptRoot '../target/release/sable.exe')
)

$ErrorActionPreference = 'Stop'
$exe = Get-Item -LiteralPath $Executable
if ($exe.Name -cne 'sable.exe' -or $exe.DirectoryName -notmatch '^[A-CE-Z]:[\\/]') {
    throw 'Use a local sable.exe build outside drive D.'
}
$compiler = @(
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
    (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (-not $compiler) { throw 'Inno Setup 6 was not found. Install it with: winget install JRSoftware.InnoSetup' }

# The installer carries the version the executable was built with.
$workspace = cargo metadata --no-deps --format-version 1 --manifest-path (Join-Path $PSScriptRoot '../Cargo.toml') | ConvertFrom-Json
$version = ($workspace.packages | Where-Object name -eq 'sable').version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Unexpected Sable version '$version'." }

# The uninstaller reads it before it asks sable.exe to give folders back.
if ("$($exe.VersionInfo.FileVersionRaw)" -ne "$version.0") {
    throw "sable.exe carries version '$($exe.VersionInfo.FileVersionRaw)', not $version. Build it where rc.exe is installed."
}

$destination = Join-Path $exe.DirectoryName 'Sable-Setup-x64.exe'
# As with the portable archive, never write over an earlier package.
if (Test-Path -LiteralPath $destination) { throw "Remove $destination first." }
& $compiler /Qp "/DAppVersion=$version" "/DExecutable=$($exe.FullName)" "/O$($exe.DirectoryName)" (Join-Path $PSScriptRoot 'installer.iss')
if ($LASTEXITCODE) { throw "Inno Setup failed with exit code $LASTEXITCODE." }

$setup = Get-Item -LiteralPath $destination
if ($setup.VersionInfo.ProductVersion.Trim() -notlike "$version*") {
    throw "The installer reports version '$($setup.VersionInfo.ProductVersion)', not $version."
}
Get-FileHash -LiteralPath $exe.FullName, $destination -Algorithm SHA256
