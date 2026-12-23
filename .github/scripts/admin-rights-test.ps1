# What Odysync does and leaves alone when it runs with administrator rights.
#
#   connections  a server whose root only the user trusts is refused;
#   quarantine   a file goes to the protected folder, one reached through a
#                link stays where it is;
#   drivers      a driver is saved, restored, and refused once others can
#                change the backup or if it lies in the user's folder; one that
#                is replaced is saved first and comes back;
#   settings     nothing is written through a folder of the user that leads
#                elsewhere;
#   cleanup      the user's folders stay, the computer's are cleaned.
#
# This changes certificates, drivers and the registry and deletes files, so it
# only runs on a machine that is thrown away afterwards.

param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('connections', 'quarantine', 'drivers', 'settings', 'cleanup')]
    [string] $Part
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted')) {
    throw 'This changes the whole machine. It only runs on a GitHub-hosted runner.'
}
$me = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Without administrator rights this would prove nothing.'
}

function Assert([bool] $condition, [string] $what) {
    if (-not $condition) { throw "Not so: $what" }
    Write-Host "ok: $what"
}

function Invoke-Test([string] $name) {
    $lines = @(cargo test --locked -p odysync-backends --lib -- --ignored --exact --nocapture $name)
    $code = $LASTEXITCODE
    $lines | Write-Host
    if ($code -ne 0) { throw "$name failed" }
    # A name that matches nothing would pass as well.
    if (-not ($lines -match '^test result: ok\. 1 passed')) { throw "$name did not run" }
}

# Both outputs through files: PowerShell turns redirected errors into its own.
function Invoke-Odysync([string[]] $options) {
    $out = Join-Path $env:RUNNER_TEMP 'odysync-out.txt'
    $err = Join-Path $env:RUNNER_TEMP 'odysync-err.txt'
    Write-Host "> odysync $options"
    $run = Start-Process -FilePath (Join-Path $PWD 'target\debug\odysync.exe') -ArgumentList $options `
        -NoNewWindow -Wait -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
    $result = New-Object psobject -Property @{
        Code = $run.ExitCode
        Out  = [IO.File]::ReadAllText($out)
        Err  = [IO.File]::ReadAllText($err)
    }
    Write-Host $result.Out
    Write-Host $result.Err
    $result
}

function Test-Connections {
    . (Join-Path $PSScriptRoot 'user-root.ps1')
    # The certificate is its own root, so there is no issuer to ask about it.
    $certificate = New-SelfSignedCertificate -DnsName 'localhost' -FriendlyName 'Odysync CI server' `
        -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(1)
    $portFile = Join-Path $env:RUNNER_TEMP 'odysync-port.txt'
    Remove-Item $portFile -ErrorAction SilentlyContinue
    $server = $null
    try {
        Add-UserRoot $certificate
        $server = Start-Job -ArgumentList $certificate.Thumbprint, $portFile -ScriptBlock {
            param($thumbprint, $portFile)
            $certificate = Get-Item "Cert:\CurrentUser\My\$thumbprint"
            $listener = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback, 0)
            $listener.Start()
            [IO.File]::WriteAllText($portFile, [string] $listener.LocalEndpoint.Port)
            while ($true) {
                $client = $listener.AcceptTcpClient()
                try {
                    $client.ReceiveTimeout = 5000
                    $stream = New-Object Net.Security.SslStream ($client.GetStream(), $false)
                    $stream.AuthenticateAsServer($certificate, $false, [Security.Authentication.SslProtocols]::Tls12, $false)
                    $null = $stream.Read((New-Object byte[] 8192), 0, 8192)
                    $answer = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Length: 2`r`nConnection: close`r`n`r`nok")
                    $stream.Write($answer, 0, $answer.Length)
                    $stream.Flush()
                }
                catch {
                    # The client hangs up on a certificate it refuses.
                    "$_"
                }
                finally { $client.Close() }
            }
        }
        foreach ($attempt in 1..60) {
            if ((Test-Path $portFile) -and (Get-Item $portFile).Length -gt 0) { break }
            Start-Sleep -Milliseconds 500
        }
        if (-not (Test-Path $portFile)) { throw 'the server did not start' }
        # By number the name would not match; `localhost` may mean ::1 first,
        # where nobody listens, and then the other address is tried.
        $env:ODYSYNC_TEST_SERVER = "https://localhost:$([IO.File]::ReadAllText($portFile))/"
        Invoke-Test 'tls::computer::tests::a_server_only_the_user_trusts_is_refused'
    }
    finally {
        if ($server) {
            Receive-Job $server -ErrorAction Continue | Write-Host
            Stop-Job $server
            Remove-Job $server -Force
        }
        Remove-Item "Cert:\CurrentUser\My\$($certificate.Thumbprint)" -ErrorAction SilentlyContinue
    }
}

# Asked of Windows here, not of the code that is tested.
function Test-AdministratorsOnly([string] $path) {
    $sid = [Security.Principal.SecurityIdentifier]
    $trusted = 'S-1-5-18', 'S-1-5-32-544'
    $change = [Security.AccessControl.FileSystemRights] 'Write, Delete, DeleteSubdirectoriesAndFiles, ChangePermissions, TakeOwnership'
    foreach ($item in @(Get-Item -LiteralPath $path) + @(Get-ChildItem -LiteralPath $path -Recurse -Force)) {
        $acl = Get-Acl -LiteralPath $item.FullName
        if ($trusted -notcontains $acl.GetOwner($sid).Value) {
            Write-Host "$($item.FullName) belongs to $($acl.Owner)"
            return $false
        }
        foreach ($rule in $acl.GetAccessRules($true, $true, $sid)) {
            if ($rule.AccessControlType -eq 'Allow' -and ($rule.FileSystemRights -band $change) -ne 0 -and
                $trusted -notcontains $rule.IdentityReference.Value) {
                Write-Host "$($item.FullName): $($rule.IdentityReference) has $($rule.FileSystemRights)"
                return $false
            }
        }
    }
    $true
}

function Get-Backup([string] $id) {
    $listed = Invoke-Odysync 'drivers', 'list', '--json'
    if ($listed.Code -ne 0) { throw 'the backups were not listed' }
    $all = ConvertFrom-Json $listed.Out
    @($all | Where-Object { $_.id -eq $id -or -not $id })
}

# Whether the driver is in the store, and whether the device uses it.
function Test-Stored { [bool] ((pnputil /enum-drivers) -match 'odysynctest\.inf') }
function Get-DeviceVersion {
    $device = Get-PnpDevice | Where-Object { $_.InstanceId -like 'ROOT\ODYSYNCTEST\*' }
    if (-not $device) { throw 'the test device is gone' }
    (Get-PnpDeviceProperty -InstanceId $device.InstanceId -KeyName 'DEVPKEY_Device_DriverVersion').Data
}

function Remove-TestDriver {
    # The name in the store can be another one after each restore.
    $name = $null
    foreach ($block in ((pnputil /enum-drivers) -join "`n") -split "`n\s*`n") {
        if ($block -match 'odysynctest\.inf' -and $block -match '\boem\d+\.inf\b') { $name = $Matches[0] }
    }
    if (-not $name) { throw 'the test driver is not in the store' }
    pnputil /delete-driver $name /uninstall /force | Out-Host
    if (Test-Stored) { throw "$name was not removed: $LASTEXITCODE" }
}

function Test-Drivers {
    . (Join-Path $PSScriptRoot 'test-driver.ps1')
    $inf = New-Package '1.0.0.0' '01/01/2025'
    [TestDevice]::Add($hardwareId)
    $added = (pnputil /add-driver $inf /install) -join "`n"
    $code = $LASTEXITCODE
    Write-Host $added
    if ($code -ne 0 -or $added -notmatch '\boem\d+\.inf\b') { throw "The driver was not installed: $code" }
    $published = $Matches[0]
    if ((Get-DeviceVersion) -ne '1.0.0.0') { throw 'The device does not use the driver' }

    # Save.
    $saved = Invoke-Odysync 'drivers', 'backup', '--only', $published
    Assert ($saved.Code -eq 0) 'the driver is saved'
    $backups = @(Get-Backup)
    Assert ($backups.Count -eq 1) 'there is one backup'
    $id = $backups[0].id
    $root = Join-Path $env:ProgramFiles 'Odysync Backups\Drivers'
    $dir = Join-Path $root $id
    Assert (Test-Path (Join-Path $dir "$published\odysynctest.inf")) "it is in $dir"
    Assert (Test-AdministratorsOnly $dir) 'only administrators can change it'
    Assert (Test-AdministratorsOnly $root) 'nor the folder it is in'

    # Restore.
    Remove-TestDriver
    $restored = Invoke-Odysync 'drivers', 'rollback', '--to', $id
    Assert ($restored.Code -eq 0) 'the backup is restored'
    Assert (Test-Stored) 'the driver is back in the store'
    Assert ((Get-DeviceVersion) -eq '1.0.0.0') 'the device uses it again'

    # The same backup in the user's folder, where earlier versions kept them.
    $oldId = '2026-01-01T00-00-00Z'
    $old = Join-Path $env:LOCALAPPDATA "SenseiIssei\Odysync\data\driver-backup\$oldId"
    $null = New-Item -ItemType Directory -Force (Split-Path $old)
    Copy-Item -LiteralPath $dir -Destination $old -Recurse
    $manifest = Join-Path $old 'odysync-driver-backup.json'
    [IO.File]::WriteAllText($manifest, [IO.File]::ReadAllText($manifest).Replace($id, $oldId))
    $before = @(Get-ChildItem $old -Recurse -File).Count

    # Others may change one file of the first.
    icacls (Join-Path $dir "$published\odysynctest.inf") /grant '*S-1-5-32-545:(M)' | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'the file was not opened up' }
    Remove-TestDriver

    $refused = Invoke-Odysync 'drivers', 'rollback', '--to', $id
    Assert ($refused.Code -ne 0 -and $refused.Err -match 'other programs could change it') `
        'a backup that others can change is refused'
    Assert (-not (Test-Stored)) 'and nothing was installed from it'

    $listed = @(Get-Backup $oldId)
    Assert ($listed.Count -eq 1 -and $listed[0].unprotected -eq $old) 'the old backup is listed with its place'
    $refused = Invoke-Odysync 'drivers', 'rollback', '--to', $oldId
    Assert ($refused.Code -ne 0 -and $refused.Err.Contains($old)) 'it is refused, and the message says where it is'
    Assert (-not (Test-Stored)) 'and nothing was installed from it either'

    $pruned = Invoke-Odysync 'drivers', 'prune', '--keep', '0'
    Assert ($pruned.Code -eq 0 -and -not (Test-Path $dir)) 'pruning removes the new one'
    Assert (@(Get-ChildItem $old -Recurse -File).Count -eq $before) 'and leaves the old one whole'

    # A newer version replaces the driver. Which of the two the device ends up
    # with is Windows' decision, so the test asks the device after every step.
    $newer = New-Package '2.0.0.0' '06/01/2025'
    pnputil /add-driver $inf /install | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "The first driver was not installed again: $LASTEXITCODE" }
    $env:ODYSYNC_TEST_DEVICE = $hardwareId
    $env:ODYSYNC_TEST_NEWER_INF = $newer
    Invoke-Test 'driver_backup::on_a_real_device::a_replaced_driver_comes_back'
    Assert ((Get-DeviceVersion) -eq '1.0.0.0') 'the device is back on the driver that was replaced'

    # The backup it made on its own is as safe as one a person asks for.
    $made = @(Get-Backup | Where-Object { $_.automatic })
    Assert ($made.Count -eq 1) 'one backup was made before the update'
    $dir = Join-Path $root $made[0].id
    Assert (Test-Path $dir) "it is in $dir"
    Assert (Test-AdministratorsOnly $dir) 'only administrators can change it'
    $pruned = Invoke-Odysync 'drivers', 'prune', '--keep', '0'
    Assert ($pruned.Code -eq 0 -and (Test-Path $dir)) 'pruning leaves it alone'
    icacls (Join-Path $dir 'odysync-driver-backup.json') /grant '*S-1-5-32-545:(M)' | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'the file was not opened up' }
    $refused = Invoke-Odysync 'drivers', 'rollback', '--to', $made[0].id
    Assert ($refused.Code -ne 0 -and $refused.Err -match 'other programs could change it') `
        'and it is refused once others can change it'
}

# Runners have user account control switched off, and then there is nothing to
# keep apart. Odysync only reads the setting. Hands back what it was.
function Set-AccountControl($value) {
    $policies = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
    $was = (Get-ItemProperty $policies).EnableLUA
    if ($null -ne $value) { Set-ItemProperty $policies -Name EnableLUA -Value $value -Type DWord }
    $was
}

function Test-Settings {
    $folder = Join-Path $env:APPDATA 'SenseiIssei\Odysync\config'
    $kept = "$folder-kept"
    $elsewhere = Join-Path $env:ProgramData 'odysync-elsewhere'
    $file = Join-Path $elsewhere 'config.json'
    $was = Set-AccountControl 1
    try {
        $done = Invoke-Odysync 'hold', 'Odysync.First'
        Assert ($done.Code -eq 0) 'settings are saved where they belong'
        Assert (@(Get-ChildItem $folder -Filter '*.tmp').Count -eq 0) 'and nothing is left beside them'

        Copy-Item -LiteralPath $folder -Destination $elsewhere -Recurse
        Rename-Item -LiteralPath $folder -NewName (Split-Path $kept -Leaf)
        $null = New-Item -ItemType Junction -Path $folder -Target $elsewhere
        $before = [IO.File]::ReadAllText($file)
        $names = @(Get-ChildItem $elsewhere).Count

        $refused = Invoke-Odysync 'hold', 'Odysync.Second'
        Assert ($refused.Code -ne 0 -and $refused.Err.Contains('leads to another place')) `
            'they are not saved through a folder that leads elsewhere'
        $refused = Invoke-Odysync 'diagnostics', '--out', (Join-Path $folder 'bundle.zip')
        Assert ($refused.Code -ne 0 -and $refused.Err.Contains('leads to another place')) 'nor is the bundle'
        Assert ([IO.File]::ReadAllText($file) -eq $before) 'the file there is as it was'
        Assert (@(Get-ChildItem $elsewhere).Count -eq $names) 'and it is alone there'

        # What makes the difference is the setting, not a mistake in the path.
        $null = Set-AccountControl 0
        $done = Invoke-Odysync 'hold', 'Odysync.Second'
        Assert ($done.Code -eq 0 -and [IO.File]::ReadAllText($file).Contains('Odysync.Second')) `
            'without user account control they are'
    }
    finally {
        $null = Set-AccountControl $was
        if (Test-Path -LiteralPath $kept) {
            if (Test-Path -LiteralPath $folder) { [IO.Directory]::Delete($folder) }
            Rename-Item -LiteralPath $kept -NewName (Split-Path $folder -Leaf)
        }
    }
}

# Files the cleanup would take, two days old.
function New-Marker([string] $path) {
    $null = New-Item -ItemType Directory -Force (Split-Path $path)
    [IO.File]::WriteAllText($path, 'odysync')
    $then = (Get-Date).AddDays(-2)
    [IO.File]::SetCreationTime($path, $then)
    [IO.File]::SetLastWriteTime($path, $then)
    $path
}

function Test-Cleanup {
    $own = @(
        New-Marker (Join-Path $env:LOCALAPPDATA 'CrashDumps\odysync-marker.dmp')
        New-Marker (Join-Path $env:LOCALAPPDATA 'D3DSCache\odysync-marker.bin')
        New-Marker (Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Explorer\thumbcache_odysync.db')
        New-Marker (Join-Path $env:APPDATA 'Microsoft\Windows\Recent\odysync-marker.lnk')
    )
    $temp = New-Marker (Join-Path $env:TEMP 'odysync-marker.txt')
    $computers = New-Marker (Join-Path $env:SystemRoot 'Temp\odysync-marker.txt')

    # A waiting restart keeps the temporary folders as they are.
    Remove-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' `
        -Name PendingFileRenameOperations -ErrorAction SilentlyContinue
    $was = Set-AccountControl 1
    try {
        $kinds = 'crash-dumps,shader-cache,thumbnail-cache,recent-items'
        $done = Invoke-Odysync 'clean', '--apply', '--yes', '--only', "temp-files,$kinds"
        Assert ($done.Code -eq 0) 'the cleanup ran'
        Assert ($done.Out.Contains('Your own folders are left alone')) 'it says what it leaves out'
        foreach ($file in $own + $temp) { Assert (Test-Path -LiteralPath $file) "$file is still there" }
        Assert (-not (Test-Path -LiteralPath $computers)) "$computers is gone"

        # The markers are such that they would go. Without the user's
        # temporary folder, which the runner itself uses.
        $null = Set-AccountControl 0
        $done = Invoke-Odysync 'clean', '--apply', '--yes', '--only', $kinds
        Assert ($done.Code -eq 0) 'the second cleanup ran'
        foreach ($file in $own) { Assert (-not (Test-Path -LiteralPath $file)) "$file is gone now" }
    }
    finally {
        $null = Set-AccountControl $was
        Remove-Item -LiteralPath $temp -ErrorAction SilentlyContinue
    }
}

switch ($Part) {
    'connections' { Test-Connections }
    'quarantine' { Invoke-Test 'security::remediate::tests::a_file_is_quarantined_with_administrator_rights' }
    'drivers' { Test-Drivers }
    'settings' { Test-Settings }
    'cleanup' { Test-Cleanup }
}
