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
$env:ODYSYNC_OPEN_TEST = "$exe=$app=$version"
Invoke-Test '--ignored', '--nocapture', '--exact', 'a_real_program_is_closed_and_updated'
& $script -App $app -Expect $version
