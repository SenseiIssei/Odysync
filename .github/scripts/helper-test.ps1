# Updates several programs through the helper, the part of Odysync that gets
# administrator rights for one batch, on a machine that is thrown away.
#
#   1. installs the release before the newest one of each app;
#   2. has the helper bring all of them up to date over one connection;
#   3. has it install a program that is not there;
#   4. reads the versions back from the registry, without asking Odysync.
#
# The runner is elevated already, so Windows' own question is the one step that
# is not exercised here.
param([Parameter(Mandatory)] [string[]] $Apps)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
$script = Join-Path $PSScriptRoot 'install-path-test.ps1'
$list = Join-Path $env:RUNNER_TEMP 'helper-test.txt'
Remove-Item $list -ErrorAction SilentlyContinue

foreach ($app in $Apps) { & $script -App $app -PreviousOnly $list }
$wanted = @(Get-Content $list -ErrorAction SilentlyContinue)
if ($wanted.Count -lt 2) { throw 'fewer than two of the apps have an installer right now' }

$env:ODYSYNC_HELPER_TEST = $wanted -join ','
# What cargo says about its progress is no error.
$ErrorActionPreference = 'Continue'
# Everything the helper refuses, which it only gets to with administrator rights.
cargo test --locked -p odysync-auto --test helper
if ($LASTEXITCODE -ne 0) { throw "the refusals ended with $LASTEXITCODE" }
cargo test --locked -p odysync-auto --test helper -- --ignored --nocapture --exact it_updates_several_programs_in_one_go
if ($LASTEXITCODE -ne 0) { throw "the helper test ended with $LASTEXITCODE" }
# The test says which version it has installed.
$env:ODYSYNC_HELPER_FRESH = Join-Path $env:RUNNER_TEMP 'helper-fresh.txt'
cargo test --locked -p odysync-auto --test helper -- --ignored --nocapture --exact it_installs_a_program_that_is_not_there
if ($LASTEXITCODE -ne 0) { throw "the first install ended with $LASTEXITCODE" }
$ErrorActionPreference = 'Stop'
$wanted += @(Get-Content $env:ODYSYNC_HELPER_FRESH)

foreach ($pair in $wanted) {
    $app, $version = $pair -split '=', 2
    & $script -App $app -Expect $version
}
