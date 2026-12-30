# Cargo runner on GitHub's disposable Windows VM. Per-user COM extensions
# must be registered and loaded by the same ordinary desktop user.
param([Parameter(Mandatory, Position = 0)][string] $Program,
      [Parameter(ValueFromRemainingArguments)][string[]] $TestArgs)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This runner is only for disposable GitHub-hosted jobs.'
}

$exe = Get-Item -LiteralPath $Program
if ($exe.Name -notmatch '^(sable|files_guest|files_show)-[0-9a-f]+\.exe$') {
    & $exe.FullName @TestArgs
    exit $LASTEXITCODE
}

# Keep the password in memory in this invocation. The account has no
# administrator membership and is removed when the test process exits.
$name = 'sable' + [Guid]::NewGuid().ToString('N').Substring(0, 10)
$random = [System.Security.Cryptography.RandomNumberGenerator]::GetBytes(24)
$secret = ConvertTo-SecureString ('aA1!' + [Convert]::ToBase64String($random)) -AsPlainText -Force
$user = New-LocalUser -Name $name -Password $secret
try {
    $users = Get-LocalGroup -SID 'S-1-5-32-545'
    if (-not (Get-LocalGroupMember -Group $users | Where-Object SID -eq $user.SID)) {
        Add-LocalGroupMember -Group $users -Member $user
    }
    $temp = New-Item -ItemType Directory -Path (Join-Path $env:TEMP $name)
    icacls.exe $temp.FullName /grant "*$($user.SID.Value):(OI)(CI)M" | Out-Null
    if ($LASTEXITCODE) { throw 'Could not grant the desktop test account its temporary directory.' }

    # CreateProcessWithLogonW limits the entire command to 1,024 characters.
    # Start the profile with a short command, then pass the exact filters to
    # libtest from inside that account, where the normal process limit applies.
    $argFile = Join-Path $temp.FullName 'test-arguments.txt'
    Set-Content -LiteralPath $argFile -Value $TestArgs -Encoding utf8NoBOM
    $start = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
    $start.WorkingDirectory = (Get-Location).Path
    $start.UseShellExecute = $false
    $start.WindowStyle = 'Hidden'
    $start.UserName = $name
    $start.Domain = $env:COMPUTERNAME
    $start.Password = $secret
    $start.LoadUserProfile = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $profileDir = Join-Path $env:SystemDrive "Users\$name"
    $start.Environment['USERPROFILE'] = $profileDir
    $start.Environment['USERNAME'] = $name
    $start.Environment['HOMEPATH'] = "\Users\$name"
    $start.Environment['APPDATA'] = Join-Path $profileDir 'AppData\Roaming'
    $start.Environment['LOCALAPPDATA'] = Join-Path $profileDir 'AppData\Local'
    $start.Environment['TEMP'] = $start.Environment['TMP'] = $temp.FullName
    foreach ($arg in @('-NoProfile', '-NonInteractive', '-File',
            "$PSScriptRoot/ci-profile-test.ps1", $exe.FullName, $argFile)) {
        $start.ArgumentList.Add($arg)
    }
    Write-Host "Testing $($exe.Name) with an ordinary Windows profile"
    $child = [Diagnostics.Process]::Start($start)
    $stdout = $child.StandardOutput.ReadToEndAsync()
    $stderr = $child.StandardError.ReadToEndAsync()
    $child.WaitForExit()
    [Console]::Out.Write($stdout.GetAwaiter().GetResult())
    [Console]::Error.Write($stderr.GetAwaiter().GetResult())
    $code = $child.ExitCode
    $child.Dispose()
} finally {
    Remove-LocalUser -SID $user.SID
    $secret.Dispose()
}
exit $code
