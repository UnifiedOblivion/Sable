# PowerShell 7. Package only the release executable and clean distribution files.
[CmdletBinding()]
param(
    [string]$Executable = (Join-Path $PSScriptRoot '../target/release/sable.exe')
)

$ErrorActionPreference = 'Stop'
$exe = Get-Item -LiteralPath $Executable
if ($exe.Name -cne 'sable.exe' -or $exe.DirectoryName -notmatch '^[A-CE-Z]:[\\/]') {
    throw 'Use a local sable.exe build outside drive D.'
}
$destination = Join-Path $exe.DirectoryName 'Sable-portable-x64.zip'
$instructions = @'
Sable Portable for Windows 11 x64

1. Extract the entire Sable Portable folder to a writable local drive other than D.
2. Quit other copies of Sable, then run sable.exe.
3. Press Alt+Space, then Ctrl+, for Settings. Settings and the screenshot editor
   require the Microsoft Edge WebView2 Runtime.

Keep sable.portable beside sable.exe. The marker selects a separate Data folder
on first launch. Updates replace the executable and leave the marker and Data
alone. To update by hand, quit Sable and replace only sable.exe.

Data can hold private history, notes, screenshots and recordings. Protect this
folder. To move it, quit Sable and copy the whole folder. Provider credentials
stay in Windows Credential Manager, separate from the standard edition. Portable
copies under the same Windows account share those credential entries.
Encrypted assistant memory is tied to your Windows account. App paths, hooks and
hardware options can require reconfiguration on another computer. Remove any
enabled agent hooks from Settings before moving or deleting the folder.

https://github.com/UnifiedOblivion/Sable
'@
$files = [ordered]@{
    'sable.exe' = [IO.File]::ReadAllBytes($exe.FullName)
    'sable.portable' = [Text.Encoding]::UTF8.GetBytes("Sable portable profile`r`n")
    'Read me.txt' = [Text.Encoding]::UTF8.GetBytes($instructions)
    'LICENSE' = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot '../LICENSE'))
}
# Create mode refuses to overwrite an existing archive.
$archive = [IO.Compression.ZipFile]::Open($destination, [IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($name in $files.Keys) {
        $entry = $archive.CreateEntry("Sable Portable/$name", [IO.Compression.CompressionLevel]::Optimal)
        $stream = $entry.Open()
        try { $stream.Write($files[$name], 0, $files[$name].Length) }
        finally { $stream.Dispose() }
    }
}
finally { $archive.Dispose() }

$archive = [IO.Compression.ZipFile]::OpenRead($destination)
try {
    if ($archive.Entries.Count -ne $files.Count) { throw 'Unexpected portable archive entries.' }
    foreach ($name in $files.Keys) {
        $stream = $archive.GetEntry("Sable Portable/$name").Open()
        try {
            $actual = [Security.Cryptography.SHA256]::HashData($stream)
            $expected = [Security.Cryptography.SHA256]::HashData([byte[]]$files[$name])
            if ([Convert]::ToHexString($actual) -cne [Convert]::ToHexString($expected)) {
                throw "Archive verification failed for $name."
            }
        }
        finally { $stream.Dispose() }
    }
}
finally { $archive.Dispose() }
Get-FileHash -LiteralPath $exe.FullName, $destination -Algorithm SHA256
