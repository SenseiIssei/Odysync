# From a released version to this one and out again, with real scheduled
# tasks, on a machine that is thrown away afterwards.
#
#   1. installs the old version and leaves the tasks it left on real computers;
#   2. installs the new version over it while a run holds the lock;
#   3. lets the old task run once: one of 3.1.1 must bring itself up to date,
#      a newer one must stay as it is;
#   4. removes the old version the way a setup does: the tasks stay;
#   5. uninstalls: no task may be left that starts something in the folder;
#   6. from 3.1.1 only: the same as somebody without administrator rights.
#
# Windows PowerShell 5.1 on purpose: it is what every Windows has.
param(
    # The setup built from this commit.
    [Parameter(Mandatory)] [string] $Setup,
    # The setup of the version before, straight from its release.
    [Parameter(Mandatory)] [string] $OldSetup,
    # Which version that is.
    [Parameter(Mandatory)] [version] $From
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

if (-not ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted')) {
    throw 'This installs programs and changes scheduled tasks. It only runs on a GitHub-hosted runner.'
}

# 3.2.0 brought the program without a window and the task that starts it.
$windowed = $From -lt [version] '3.2.0'
$dir = Join-Path $env:ProgramFiles 'Odysync'
$configDir = Join-Path $env:APPDATA 'SenseiIssei\Odysync\config'
$cli = Join-Path $dir 'odysync.exe'
$background = Join-Path $dir 'odysync-background.exe'
$template = Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot '..\..\crates\odysync-auto\tests\task-3.1.1.xml')
$sidInTemplate = 'S-1-5-21-1-2-3-1001'

function Assert([bool] $condition, [string] $what) {
    if (-not $condition) { throw "FAILED: $what" }
    Write-Host "ok: $what"
}

# A setup that hangs must fail the test, not the job's time limit.
function Invoke-Program([string] $file, [string] $arguments = '', [int] $seconds = 300) {
    # An empty argument list is an error to Start-Process.
    $extra = @{}
    if ($arguments) { $extra.ArgumentList = $arguments }
    $process = Start-Process -FilePath $file -PassThru @extra
    # Without this, Windows PowerShell forgets the exit code.
    $null = $process.Handle
    if (-not $process.WaitForExit($seconds * 1000)) {
        $process.Kill()
        throw "$file $arguments did not end within $seconds seconds"
    }
    $process.ExitCode
}

function Get-Definition([string] $name) {
    [xml] (Export-ScheduledTask -TaskName $name -TaskPath '\')
}

function Get-OurTasks {
    @(Get-ScheduledTask | Where-Object {
        $_.Actions | Where-Object {
            $_.PSObject.Properties['Execute'] -and "$($_.Execute)" -like "*$dir\*"
        }
    })
}

# Only the tasks are tested here, not the updates of the runner's programs.
function Write-QuietConfig {
    $null = New-Item -ItemType Directory -Force $configDir
    $ids = @()
    # A source that answers slowly on a fresh machine can be missing the first
    # time, so what turns up later is switched off as well.
    foreach ($attempt in 1..4) {
        $left = @(& $cli --json backends | Out-String | ConvertFrom-Json | ForEach-Object { $_ } | ForEach-Object { $_.id })
        if ($attempt -gt 1 -and $left.Count -eq 0) { break }
        $ids = @($ids + $left | Select-Object -Unique)
        $json = ConvertTo-Json @{ 'disabled-backends' = $ids }
        [IO.File]::WriteAllText((Join-Path $configDir 'config.json'), $json)
        Write-Host "switched off: $($ids -join ', ')"
    }
    # A key Odysync does not know is ignored, and then this would install
    # real updates.
    Assert ($left.Count -eq 0) 'every source is switched off'
}

function Assert-NewCareTask([string] $hour) {
    $task = (Get-Definition 'OdysyncCare').Task
    Assert ($task.Actions.Exec.Command -eq $background) 'the care task starts the program without a window'
    Assert (-not $task.Actions.Exec.PSObject.Properties['Arguments']) 'and hands it nothing'
    Assert ($task.Triggers.CalendarTrigger.StartBoundary -like "*T${hour}:00*") "it kept its hour, $hour"
    Assert ($task.Settings.StopIfGoingOnBatteries -eq 'false') 'a pulled plug does not stop an installer'
    Assert ($task.OuterXml -notlike '*HighestAvailable*') 'it has no more rights than its user'
    if ($task.Triggers.PSObject.Properties['IdleTrigger']) { 'idle' }
    elseif ($task.OuterXml -like '*PT30M*') { 'every half hour' }
    else { throw 'FAILED: nothing but the hour starts the care task' }
}

# --- 1. The old version and its tasks ---------------------------------------

Assert ((Invoke-Program $OldSetup '/S') -eq 0) "$From is installed"
Assert (Test-Path $cli) 'its command line is there'
$installed = "$(& $cli --version)"
Assert ($installed -like "*$From*") "it is that version: $installed"
Assert ((Test-Path $background) -ne $windowed) 'the program without a window is there since 3.2.0'
Write-QuietConfig

$me = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$null = Register-ScheduledTask -TaskName 'OdysyncCare' -Xml $template.Replace($sidInTemplate, $me)
& $cli schedule --frequency weekly --time 08:30
if ($LASTEXITCODE -ne 0) { throw "$From could not create its update schedule" }
if (-not $windowed) {
    # The old version writes the task of its own kind out of the one of 3.1.1,
    # as it did for everybody who came from there.
    & $cli care --yes
    if ($LASTEXITCODE -notin 0, 2) { throw "care of $From ended with $LASTEXITCODE" }
    Write-Host "before the update, started by: $(Assert-NewCareTask '12:00')"
}
# Somebody's own task, which starts something else.
$null = Register-ScheduledTask -TaskName 'NotOurs' -Action (New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\whoami.exe")
$careBefore = (Get-Definition 'OdysyncCare').OuterXml
$applyBefore = (Get-Definition 'Odysync').OuterXml
Write-Host $applyBefore
$settingsFiles = @('config.json')
if (-not $windowed) { $settingsFiles += 'automation.json' }
$settingsBefore = @{}
foreach ($name in $settingsFiles) { $settingsBefore[$name] = Get-Content -Raw (Join-Path $configDir $name) }

# --- 2. The new version over it ---------------------------------------------

$lockFile = Join-Path $env:ProgramData 'Odysync\apply.lock'
$null = New-Item -ItemType Directory -Force (Split-Path $lockFile)
$holder = Start-Job -ArgumentList $lockFile -ScriptBlock {
    param($file)
    $stream = [IO.File]::Open($file, 'OpenOrCreate', 'ReadWrite', 'ReadWrite, Delete')
    $stream.Lock(0, 1)
    'held'
    Start-Sleep 20
    $stream.Close()
}
while (-not ($holder.ChildJobs[0].Output -contains 'held')) {
    if ($holder.State -eq 'Failed') { throw 'the lock could not be taken' }
    Start-Sleep -Milliseconds 200
}
$watch = [Diagnostics.Stopwatch]::StartNew()
Assert ((Invoke-Program $Setup '/S') -eq 0) 'the new version is installed'
Assert ($holder.State -eq 'Completed') "the setup waited for the run to end ($([int] $watch.Elapsed.TotalSeconds) s)"
Remove-Job -Force $holder
$installed = "$(& $cli --version)"
Assert ($installed -notlike "*$From*") "the old version is replaced: $installed"
Assert (Test-Path $background) 'the program without a window is there'
$entry = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Odysync'
$quiet = (Get-ItemProperty $entry).QuietUninstallString
Assert ($quiet -eq "`"$(Join-Path $dir 'uninstall.exe')`" /S") "Windows knows how to uninstall without questions: $quiet"
Assert ((Get-Definition 'OdysyncCare').OuterXml -eq $careBefore) 'the setup leaves the care task alone'
Assert ((Get-Definition 'Odysync').OuterXml -eq $applyBefore) 'and the update task'
foreach ($name in $settingsFiles) {
    Assert ((Get-Content -Raw (Join-Path $configDir $name)) -eq $settingsBefore[$name]) "and $name"
}

# --- 3. The old task runs once more -----------------------------------------

# A task for the signed-in user needs a session, which a runner may not have.
Start-ScheduledTask -TaskName 'OdysyncCare'
$ran = $false
for ($i = 0; $i -lt 300; $i++) {
    Start-Sleep 1
    $state = (Get-ScheduledTask -TaskName 'OdysyncCare').State
    $info = Get-ScheduledTaskInfo -TaskName 'OdysyncCare'
    # 267011: has not run yet. 267009: is running.
    if ($state -ne 'Running' -and $state -ne 'Queued' -and $info.LastTaskResult -notin 267011, 267009) { $ran = $true; break }
    if ($i -ge 60 -and $state -ne 'Running') { break }
}
if ($state -eq 'Running') { throw 'FAILED: the old task did not end within five minutes' }
if ($ran) {
    # 0: done. 2: no source answered, because all are switched off here.
    # Anything else means that rewriting the task stopped its own run.
    Assert ($info.LastTaskResult -in 0, 2) "the run that changed its own task ended by itself ($($info.LastTaskResult))"
} else {
    Write-Host '::warning::This runner does not start tasks for the signed-in user. The command of the task was started directly.'
    & $cli care --yes
    if ($LASTEXITCODE -notin 0, 2) { throw "care ended with $LASTEXITCODE" }
    # 2 is also what a run says that found another one at work.
    $file = [IO.File]::Open($lockFile, 'OpenOrCreate', 'ReadWrite', 'ReadWrite, Delete')
    try { $file.Lock(0, 1) } catch { throw 'FAILED: another run was still at work' } finally { $file.Close() }
}
Write-Host "started by: $(Assert-NewCareTask '12:00')"
if (-not $windowed) {
    Assert ((Get-Definition 'OdysyncCare').OuterXml -eq $careBefore) "the care task of $From needs no change"
}

[xml] $expected = $applyBefore
$expected.Task.Actions.Exec.Arguments = 'apply --yes --unattended'
$apply = (Get-Definition 'Odysync').Task
Assert ($apply.Actions.Exec.Arguments -eq 'apply --yes --unattended') 'the update task leaves developer packages alone'
Assert ($apply.Actions.Exec.Command -eq $expected.Task.Actions.Exec.Command) 'and starts the same program'
Assert ($apply.Triggers.OuterXml -eq $expected.Task.Triggers.OuterXml) 'at the same time'
Assert ($null -ne (Get-ScheduledTask -TaskName 'NotOurs')) "somebody else's task is still there"

$settings = Get-Content -Raw (Join-Path $configDir 'automation.json') | ConvertFrom-Json
Assert ($settings.frequency -eq 'daily') 'how often is remembered'

if ($ran) {
    Start-ScheduledTask -TaskName 'OdysyncCare'
    for ($i = 0; $i -lt 180; $i++) {
        Start-Sleep 1
        $info = Get-ScheduledTaskInfo -TaskName 'OdysyncCare'
        if ($i -ge 5 -and (Get-ScheduledTask -TaskName 'OdysyncCare').State -notin 'Running', 'Queued') { break }
    }
    Assert ($info.LastTaskResult -eq 0) "the new task starts its program ($($info.LastTaskResult))"
}
Assert ((Invoke-Program $background) -eq 0) 'the program itself runs and ends'

# --- 4. A setup removes the old version first -------------------------------

$uninstaller = Join-Path $dir 'uninstall.exe'
Assert ((Invoke-Program $uninstaller "/S _?=$dir") -eq 0) 'the old version is removed by a setup'
Assert (-not (Test-Path $cli)) 'its files are gone'
Assert (@(Get-OurTasks).Count -eq 2) 'both tasks survive an update'
Assert ((Invoke-Program $Setup '/S') -eq 0) 'the new version is installed again'

# --- 5. Uninstalling --------------------------------------------------------

function Uninstall {
    $null = Invoke-Program $uninstaller '/S'
    # It works in a copy of itself and returns at once.
    for ($i = 0; $i -lt 60 -and ((Test-Path $uninstaller) -or (Test-Path $entry)); $i++) { Start-Sleep 1 }
    Assert (-not (Test-Path $cli)) 'Odysync is uninstalled'
    Assert (-not (Test-Path $entry)) 'and gone from the list of programs'
    # A function that returns an empty list returns nothing.
    $left = @(Get-OurTasks | ForEach-Object { $_.TaskName })
    Assert ($left.Count -eq 0) "no task is left behind $($left -join ', ')"
    Assert ($null -ne (Get-ScheduledTask -TaskName 'NotOurs')) "somebody else's task is still there"
}
Uninstall

# --- 6. Without administrator rights ----------------------------------------

# What happens here does not depend on the version before, so once is enough.
if (-not $windowed) {
    Unregister-ScheduledTask -TaskName 'NotOurs' -Confirm:$false
    Write-Host "From $From to this version and out again: everything as expected."
    exit 0
}

Assert ((Invoke-Program $Setup '/S') -eq 0) 'installed for somebody else to use'
$shared = Join-Path $env:PUBLIC 'odysync-test'
$null = New-Item -ItemType Directory -Force $shared
& icacls.exe $shared /grant '*S-1-5-32-545:(OI)(CI)M' | Out-Null
[IO.File]::WriteAllText("$shared\old.xml", $template)

# Exists for this one step, on this one machine.
$bytes = New-Object byte[] 24
$random = [Security.Cryptography.RandomNumberGenerator]::Create()
$random.GetBytes($bytes)
$password = ConvertTo-SecureString ('aA1!' + [Convert]::ToBase64String($bytes)) -AsPlainText -Force
$null = New-LocalUser -Name 'odysync-user' -Password $password
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member 'odysync-user'

$asUser = @'
$ErrorActionPreference = 'Stop'
try {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    if ((New-Object Security.Principal.WindowsPrincipal $identity).IsInRole('Administrators')) { throw 'this account is an administrator' }
    $folder = "$env:APPDATA\SenseiIssei\Odysync\config"
    $null = New-Item -ItemType Directory -Force $folder
    $cli = "$env:ProgramFiles\Odysync\odysync.exe"
    $ids = @(& $cli --json backends | Out-String | ConvertFrom-Json | ForEach-Object { $_ } | ForEach-Object { $_.id })
    [IO.File]::WriteAllText("$folder\config.json", (ConvertTo-Json @{ 'disabled-backends' = $ids }))
    if (@(& $cli --json backends | Out-String | ConvertFrom-Json | ForEach-Object { $_ }).Count) { throw 'a source is still switched on' }
    $xml = [IO.File]::ReadAllText("$PSScriptRoot\old.xml").Replace('S-1-5-21-1-2-3-1001', $identity.User.Value)
    $null = Register-ScheduledTask -TaskName 'OdysyncCare' -Xml $xml
    # Windows PowerShell takes a line on standard error for a failure.
    $ErrorActionPreference = 'Continue'
    & $cli care --yes *> "$PSScriptRoot\care.txt"
    $ErrorActionPreference = 'Stop'
    if ($LASTEXITCODE -notin 0, 2) { throw "care ended with $LASTEXITCODE" }
    'done' > "$PSScriptRoot\result.txt"
} catch {
    "$_" > "$PSScriptRoot\result.txt"
}
'@
[IO.File]::WriteAllText("$shared\as-user.ps1", $asUser)
$credential = New-Object Management.Automation.PSCredential "$env:COMPUTERNAME\odysync-user", $password
Start-Process -FilePath "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -Credential $credential -LoadUserProfile `
    -WorkingDirectory $shared -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $shared\as-user.ps1"
for ($i = 0; $i -lt 300 -and -not (Test-Path "$shared\result.txt"); $i++) { Start-Sleep 1 }
Start-Sleep 1
if (Test-Path "$shared\care.txt") { Get-Content "$shared\care.txt" | Write-Host }
Assert (Test-Path "$shared\result.txt") 'the other user got to the end'
$result = (Get-Content -Raw "$shared\result.txt").Trim()
Assert ($result -eq 'done') "nothing went wrong there: $result"
# Both are fine. Which one it is, is worth knowing.
Write-Host "::notice::Without administrator rights the care task is started by: $(Assert-NewCareTask '12:00')"

Uninstall
Unregister-ScheduledTask -TaskName 'NotOurs' -Confirm:$false
Write-Host "From $From to this version and out again: everything as expected."
