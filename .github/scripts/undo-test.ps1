# Updates programs that are installed for the user only and takes the update
# back, on a machine that is thrown away. For each of them:
#
#   1. installs the release before the newest one;
#   2. has Odysync update it and take the update back; every file has to be as
#      it was;
#   3. reads the version back from the registry, without asking Odysync.
#
# The programs are those in `TRIED` in crates/odysync-auto/src/undo.rs.
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
if (-not ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted')) {
    throw 'This installs and replaces programs. It only runs on a GitHub-hosted runner.'
}
# With rights the user lacks Odysync refuses. Where user account control is off,
# there is no such difference. Some runners have it on; Odysync only reads the
# setting, and this machine is gone afterwards.
$policies = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
Set-ItemProperty $policies -Name EnableLUA -Value 0 -Type DWord

$source = Get-Content -Raw (Join-Path $PSScriptRoot '..\..\crates\odysync-auto\src\undo.rs')
$tried = [regex]::Match($source, '(?s)pub const TRIED: &\[&str\] = &\[(.*?)\];').Groups[1].Value
$apps = @([regex]::Matches($tried, '"([a-z0-9-]+)"') | ForEach-Object { $_.Groups[1].Value })
if ($apps.Count -eq 0) { throw 'no program to try' }
$catalogFile = Join-Path $PSScriptRoot '..\..\crates\odysync-backends\src\direct\catalog.json'
$catalog = (Get-Content -Raw -Encoding UTF8 $catalogFile | ConvertFrom-Json).apps
$script = Join-Path $PSScriptRoot 'install-path-test.ps1'

function Get-UserEntry([string] $app) {
    $name = ($catalog | Where-Object { $_.id -eq $app }).match.display_name
    $list = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
    $found = @(Get-ChildItem $list | ForEach-Object { Get-ItemProperty $_.PSPath } |
        Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -match $name })
    if ($found.Count -ne 1) { throw "$app has $($found.Count) entries for this user" }
    $found[0]
}
function Get-UserVersion([string] $app) { (Get-UserEntry $app).DisplayVersion }

# Some start themselves once they are installed, and Odysync does not replace a
# program that runs. Its user would close it first.
function Close-Program([string] $app) {
    # Not every installer says where it put the program; its uninstaller is there.
    $entry = Get-UserEntry $app
    $folder = if ($entry.PSObject.Properties['InstallLocation']) { "$($entry.InstallLocation)".Trim('"') }
    if (-not $folder) {
        $folder = Split-Path ([regex]::Match($entry.UninstallString, '(?i)[a-z]:\\[^"]+?\.exe').Value)
    }
    $folder = $folder.TrimEnd('\') + '\'
    foreach ($attempt in 1..6) {
        Start-Sleep -Seconds 5
        $running = @(Get-CimInstance Win32_Process | Where-Object {
            "$($_.ExecutablePath)".StartsWith($folder, [StringComparison]::OrdinalIgnoreCase) })
        if (-not $running.Count) { return }
        Write-Host "closing $(@($running | ForEach-Object { $_.Name }) -join ', ')"
        foreach ($one in $running) { Stop-Process -Id $one.ProcessId -Force -ErrorAction SilentlyContinue }
    }
    throw "$app cannot be closed"
}

$failed = @()
foreach ($app in $apps) {
    Write-Host "::group::$app"
    try {
        $list = Join-Path $env:RUNNER_TEMP "undo-test-$app.txt"
        Remove-Item $list -ErrorAction SilentlyContinue
        & $script -App $app -PreviousOnly $list
        $wanted = @(Get-Content $list -ErrorAction SilentlyContinue)
        if ($wanted.Count -ne 1) {
            Write-Host "::warning::$app has no installer right now; not exercised"
            continue
        }
        $old = Get-UserVersion $app
        Close-Program $app
        $env:ODYSYNC_UNDO_TEST = $wanted[0]
        # What cargo says about its progress is no error.
        $ErrorActionPreference = 'Continue'
        cargo test --locked -p odysync-auto --test undo -- --ignored --nocapture --exact a_real_update_is_taken_back
        $code = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        if ($code -ne 0) { throw "the test ended with $code" }
        $now = Get-UserVersion $app
        if ($now -ne $old) { throw "the registry says $now instead of $old" }
        Write-Host "$app is $old again"
    } catch {
        Write-Host "::error::${app}: $_"
        $failed += $app
    } finally {
        $ErrorActionPreference = 'Stop'
        Write-Host '::endgroup::'
    }
}
if ($failed.Count) { throw "failed: $($failed -join ', ')" }
