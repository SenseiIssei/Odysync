# Updates a program that is open, on a machine that is thrown away.
#
#   1. closes programs made for this, with a window nobody sees;
#   2. installs the release before the newest Notepad++ and starts it;
#   3. waits until it is closed, starts it again, asks it to close, updates it;
#   4. reads the version back from the registry, without asking Odysync.
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
if (-not ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted')) {
    throw 'This installs and closes programs. It only runs on a GitHub-hosted runner.'
}
$app = 'notepad-plus-plus'
$script = Join-Path $PSScriptRoot 'install-path-test.ps1'
$list = Join-Path $env:RUNNER_TEMP 'open-program-test.txt'
Remove-Item $list -ErrorAction SilentlyContinue

function Invoke-Test([string[]] $more) {
    # What cargo says about its progress is no error.
    $ErrorActionPreference = 'Continue'
    cargo test --locked -p odysync-auto --test open_programs -- @more
    if ($LASTEXITCODE -ne 0) { throw "the test ended with $LASTEXITCODE" }
}

$ErrorActionPreference = 'Continue'
cargo build --locked -p odysync-auto --example test_window
if ($LASTEXITCODE -ne 0) { throw "the build ended with $LASTEXITCODE" }
$ErrorActionPreference = 'Stop'
Invoke-Test '--include-ignored', '--skip', 'a_real_program'

& $script -App $app -PreviousOnly $list
$wanted = @(Get-Content $list -ErrorAction SilentlyContinue)
if ($wanted.Count -ne 1) { throw "$app has no installer right now" }
$version = ($wanted[0] -split '=', 2)[1]

$exe = Join-Path $env:ProgramFiles 'Notepad++\notepad++.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw "$exe is missing" }

# What runs from its folder, and so stands in the way of an update.
function Get-Running {
    @(Get-Process -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -like "$env:ProgramFiles\Notepad++\*" })
}
# An old Notepad++ starts its own updater, which stays open with a question when
# Notepad++ is closed. Odysync is right to go on waiting then, but nobody
# answers here. So it is looked for, and then taken away.
$own = Start-Process $exe -PassThru
Start-Sleep -Seconds 15
Stop-Process -Id $own.Id -Force
Start-Sleep -Seconds 3
$left = Get-Running
Write-Host "open after Notepad++ is closed: $(($left | ForEach-Object { Split-Path $_.Path -Leaf }) -join ', ')"
foreach ($process in $left) {
    if ((Split-Path $process.Path -Leaf) -ne 'GUP.exe') { throw "nobody expected $($process.Path)" }
    Stop-Process -Id $process.Id -Force
    if (-not $process.WaitForExit(10000)) { throw 'the updater of Notepad++ does not end' }
}
# Its file can stay in use for a moment longer.
$updater = "$env:ProgramFiles\Notepad++\updater"
foreach ($try in 1..10) {
    Remove-Item -LiteralPath $updater -Recurse -Force -ErrorAction SilentlyContinue
    if (-not (Test-Path -LiteralPath $updater)) { break }
    Start-Sleep -Seconds 1
}
if (Test-Path -LiteralPath $updater) { throw "$updater cannot be removed" }

$env:ODYSYNC_OPEN_TEST = "$exe=$app=$version"
try {
    Invoke-Test '--ignored', '--nocapture', '--exact', 'a_real_program_is_closed_and_updated'
} catch {
    Get-Running | ForEach-Object { Write-Host "still open: $($_.Id) $($_.Path)" }
    throw
}
& $script -App $app -Expect $version
