# Exercises one catalogue app on a machine that is thrown away afterwards.
#
#   1. installs the release before the newest one, straight from the publisher;
#   2. checks that updates which must be refused are refused, and change nothing;
#   3. runs `odysync apply --only <app> --yes`;
#   4. reads the version back from the registry, without asking Odysync.
#
# Windows PowerShell 5.1 on purpose: it is what every Windows has, and
# PowerShell 7 is itself one of the programs in the catalogue.
#
# `-PlanOnly` looks up which two releases would be used and changes nothing.
param(
    [Parameter(Mandatory)] [string] $App,
    [string] $Odysync,
    # A build whose catalogue expects another signer. With it, step 2 runs.
    [string] $WrongSignerOdysync,
    [switch] $PlanOnly
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

if (-not $PlanOnly -and -not ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted')) {
    throw 'This installs and replaces programs. It only runs on a GitHub-hosted runner.'
}

$catalogFile = Join-Path $PSScriptRoot '..\..\crates\odysync-backends\src\direct\catalog.json'
$catalog = Get-Content -Raw -Encoding UTF8 $catalogFile | ConvertFrom-Json
$entry = $catalog.apps | Where-Object { $_.id -eq $App }
if (-not $entry -and $PlanOnly) {
    # A proposal: whether its two releases can be found is worth knowing early.
    $draftFile = Join-Path $PSScriptRoot '..\..\crates\odysync-backends\catalog\drafts.json'
    $entry = (Get-Content -Raw -Encoding UTF8 $draftFile | ConvertFrom-Json).apps | Where-Object { $_.id -eq $App }
}
if (-not $entry) { throw "$App is not in the catalogue" }
if ($entry.source.type -notin 'github', 'mozilla', 'chrome', 'dotnet-desktop', 'latest') {
    throw "this script cannot find the previous version of $App"
}

function Get-Field($object, [string] $name) {
    $property = $object.PSObject.Properties[$name]
    if ($property) { $property.Value }
}

# --- Versions ---------------------------------------------------------------

# "4.0.2" and "4.0.2.0" are the same version to Windows Installer.
function ConvertTo-Version([string] $text) {
    $numbers = @([regex]::Matches($text, '\d+') | ForEach-Object { [int] $_.Value })
    while ($numbers.Count -lt 4) { $numbers += 0 }
    New-Object Version $numbers[0], $numbers[1], $numbers[2], $numbers[3]
}

function Find-GithubReleases {
    $headers = @{ Accept = 'application/vnd.github+json'; 'User-Agent' = 'odysync-ci' }
    if ($env:GITHUB_TOKEN) { $headers.Authorization = "Bearer $env:GITHUB_TOKEN" }
    $uri = "https://api.github.com/repos/$($entry.source.repo)/releases?per_page=30"
    # .NET writes named groups without the P. `Invoke-RestMethod` hands a JSON
    # array on as one object, so it is unrolled by the assignment.
    $tag = $entry.source.tag -replace '\(\?P<', '(?<'
    $releases = Invoke-RestMethod -Uri $uri -Headers $headers -TimeoutSec 60
    foreach ($release in $releases) {
        if ($release.draft -or $release.prerelease) { continue }
        $match = [regex]::Match($release.tag_name, $tag)
        if (-not $match.Success) { continue }
        $version = $match.Groups['v'].Value
        $rev = $match.Groups['rev'].Value
        if ($rev -and $rev -ne '1') { $version = "$version.$rev" }
        $asset = $release.assets | Where-Object { $_.name -match $entry.source.assets.x64 } | Select-Object -First 1
        [pscustomobject]@{
            Text = $version; Version = ConvertTo-Version $version; Asset = $asset
        }
    }
}

# One release, in the form GitHub describes a file.
function New-Release([string] $version, [string] $url, [string] $digest, [string] $name) {
    if (-not $name) { $name = [Uri]::UnescapeDataString(($url -split '/')[-1]) }
    [pscustomobject]@{
        Text = $version; Version = ConvertTo-Version $version
        Asset = [pscustomobject]@{ name = $name; browser_download_url = $url; digest = $digest }
    }
}

# The newest release and the one before it, x64 and in English.
function Find-MozillaReleases {
    $product = $entry.source.product
    $feed = 'https://product-details.mozilla.org/1.0'
    $versions = Invoke-RestMethod "$feed/${product}_versions.json" -TimeoutSec 60
    if ($entry.source.channel -eq 'esr') {
        $suffix = 'esr'
        $newest = (Get-Field $versions "$($product.ToUpper())_ESR") -replace 'esr$', ''
        # Extended support and ordinary fixes share this list. Those of the
        # same major version are the ones of this line.
        $list = "${product}_history_stability_releases.json"
        $line = "^$(($newest -split '\.')[0])\.\d+\.\d+$"
    } else {
        $suffix = ''
        $newest = Get-Field $versions "LATEST_$($product.ToUpper())_VERSION"
        $list = "${product}_history_major_releases.json"
        $line = '^\d+\.0$'
    }
    $before = (Invoke-RestMethod "$feed/$list" -TimeoutSec 60).PSObject.Properties.Name |
        Where-Object { $_ -match $line -and (ConvertTo-Version $_) -lt (ConvertTo-Version $newest) } |
        Sort-Object { ConvertTo-Version $_ } -Descending | Select-Object -First 1
    foreach ($version in @($newest, $before) | Where-Object { $_ }) {
        $base = "https://download-installer.cdn.mozilla.net/pub/$product/releases/$version$suffix"
        $file = "win64/en-US/$((Get-Culture).TextInfo.ToTitleCase($product)) Setup $version$suffix.exe"
        $sums = (Invoke-WebRequest "$base/SHA256SUMS" -UseBasicParsing -TimeoutSec 60).Content
        if ($sums -is [byte[]]) { $sums = [Text.Encoding]::ASCII.GetString($sums) }
        $hash = [regex]::Match($sums, "(?m)^([0-9a-f]{64})  $([regex]::Escape($file))\r?$").Groups[1].Value
        if (-not $hash) { throw "Mozilla names no checksum for $file" }
        New-Release $version "$base/$($file -replace ' ', '%20')" "sha256:$hash"
    }
}

function Find-ChromeReleases {
    $feed = 'https://versionhistory.googleapis.com/v1/chrome/platforms/win64/channels/stable/versions/all/releases?filter=endtime=none'
    $newest = (Invoke-RestMethod $feed -TimeoutSec 60).releases | Where-Object { $_.fraction -ge 0.95 } |
        Sort-Object { ConvertTo-Version $_.version } -Descending | Select-Object -First 1
    $major = [int] ($newest.version -split '\.')[0]
    foreach ($wanted in $newest.version, "$($major - 1).") {
        $question = @{ request = @{
            protocol = '3.1'; ismachine = $true
            os = @{ platform = 'win'; version = '10.0.26100.0'; arch = 'x64' }
            app = @(@{ appid = '{8A69D345-D564-463C-AFF1-A69D9E530F96}'; version = ''; ap = 'x64-stable'
                updatecheck = @{ targetversionprefix = $wanted } })
        } } | ConvertTo-Json -Depth 8
        $answer = (Invoke-WebRequest 'https://update.googleapis.com/service/update2/json' -Method Post -Body $question `
            -ContentType 'application/json' -UseBasicParsing -TimeoutSec 60).Content
        if ($answer -is [byte[]]) { $answer = [Text.Encoding]::UTF8.GetString($answer) }
        $check = ($answer.TrimStart() -replace "^\)\]\}'", '' | ConvertFrom-Json).response.app[0].updatecheck
        $base = $check.urls.url.codebase | Where-Object { $_ -like 'https://dl.google.com/*' } | Select-Object -First 1
        $package = $check.manifest.packages.package[0]
        New-Release $check.manifest.version "$base$($package.name)" "sha256:$($package.hash_sha256)"
    }
}

# The line that is supported for the longest time; the others work the same.
$dotnetLine = '10.0'
function Find-DotnetReleases {
    $feed = "https://builds.dotnet.microsoft.com/dotnet/release-metadata/$dotnetLine/releases.json"
    foreach ($release in (Invoke-RestMethod $feed -TimeoutSec 60).releases | Select-Object -First 5) {
        $runtime = Get-Field $release 'windowsdesktop'
        if (-not $runtime -or $runtime.version -match '-') { continue }
        $file = $runtime.files | Where-Object { $_.rid -eq 'win-x64' -and $_.name -like '*.exe' } | Select-Object -First 1
        if ($file) { New-Release $runtime.version $file.url "sha512:$($file.hash)" }
    }
}

# The newest, and what Visual Studio 2022 still ships. The version is in the
# first megabyte of the file, the checksum in its address.
function Find-VcReleases {
    foreach ($address in $entry.source.urls.x64, 'https://aka.ms/vs/17/release/vc_redist.x64.exe') {
        $request = [Net.HttpWebRequest]::Create($address)
        $request.AddRange(0, 1MB - 1)
        $response = $request.GetResponse()
        try {
            if ([int] $response.StatusCode -ne 206) { throw "$address cannot be read in pieces" }
            $url = $response.ResponseUri.AbsoluteUri
            $memory = New-Object IO.MemoryStream
            $response.GetResponseStream().CopyTo($memory)
        } finally { $response.Close() }
        $bytes = $memory.ToArray()
        $mark = -join [char[]] (0xBD, 0x04, 0xEF, 0xFE, 0, 0, 1, 0)
        $at = [Text.Encoding]::GetEncoding(28591).GetString($bytes).IndexOf($mark, [StringComparison]::Ordinal)
        if ($at -lt 0) { throw "$url names no version" }
        $part = foreach ($i in 1, 0, 3, 2) { [BitConverter]::ToUInt16($bytes, $at + 8 + 2 * $i) }
        New-Release ($part -join '.') $url "sha256:$(($url -split '/')[-2])"
    }
}

function Find-Releases {
    switch ($entry.source.type) {
        'github'         { Find-GithubReleases }
        'mozilla'        { Find-MozillaReleases }
        'chrome'         { Find-ChromeReleases }
        'dotnet-desktop' { Find-DotnetReleases }
        'latest'         { Find-VcReleases }
    }
}

# --- What Windows says is installed -----------------------------------------

# Several of these live side by side. The one that is tested is this one.
$sideBySide = (Get-Field $entry 'side_by_side') -eq $true
$ownName = if ($entry.source.type -eq 'dotnet-desktop') { "$($entry.name) $dotnetLine (x64)" } else { "$($entry.name) (x64)" }

function Test-Name([string] $name) {
    $match = [regex]::Match($name, ($entry.match.display_name -replace '\(\?P<', '(?<'))
    if (-not $match.Success) { return $false }
    if (-not $sideBySide) { return $true }
    $match.Groups['arch'].Value -eq 'x64' -and
        ($entry.source.type -ne 'dotnet-desktop' -or $match.Groups['line'].Value -eq $dotnetLine)
}

function Get-Installed {
    $publisher = Get-Field $entry.match 'publisher'
    $roots = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
             'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
             'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
    foreach ($key in Get-ItemProperty $roots -ErrorAction SilentlyContinue) {
        $name = Get-Field $key 'DisplayName'
        if (-not $name -or -not (Test-Name $name)) { continue }
        if ((Get-Field $key 'SystemComponent') -eq 1) { continue }
        if ($publisher -and "$(Get-Field $key 'Publisher')" -notmatch $publisher) { continue }
        [pscustomobject]@{
            Name = $name; Key = $key.PSChildName
            Msi = (Get-Field $key 'WindowsInstaller') -eq 1
            Bundle = Get-Field $key 'BundleCachePath'
            Uninstall = "$(Get-Field $key 'UninstallString')"
            Text = "$(Get-Field $key 'DisplayVersion')"
            Version = ConvertTo-Version "$(Get-Field $key 'DisplayVersion')"
        }
    }
}

function Assert-Installed($wanted, [string] $when) {
    $installed = @(Get-Installed)
    $found = ($installed | ForEach-Object { "$($_.Name) $($_.Text)" }) -join ', '
    Write-Host "registry ${when}: $found"
    if ($installed.Count -ne 1) { throw "${when}: expected exactly one entry for $App, found $($installed.Count): $found" }
    # Audacity and RustDesk add a build number that their releases do not name.
    $found = $installed[0].Version
    if ([regex]::Matches($wanted.Text, '\d+').Count -lt 4) {
        $found = New-Object Version $found.Major, $found.Minor, $found.Build, 0
    }
    if ($found -ne $wanted.Version) { throw "${when}: expected $($wanted.Text), the registry says $($installed[0].Text)" }
}

# --- Running things ---------------------------------------------------------

# Not `Start-Process -Wait`: that also waits for everything the installer
# started, and some installers start the program they installed.
function Invoke-Program([string] $file, [string[]] $arguments, [int] $minutes = 15) {
    $process = Start-Process -FilePath $file -ArgumentList $arguments -PassThru
    # Without this the exit code is gone once the process has ended.
    $null = $process.Handle
    if (-not $process.WaitForExit($minutes * 60000)) { throw "$file did not finish in $minutes minutes" }
    $process.ExitCode
}

# What runs from the programs in `$names`, and what started it.
function Show-Running([string] $when) {
    $all = @(Get-CimInstance Win32_Process)
    $own = @($all | Where-Object { [IO.Path]::GetFileNameWithoutExtension($_.Name) -in $names })
    Write-Host "running ${when}: $($own.Count)"
    foreach ($process in $own) {
        $parent = $all | Where-Object { $_.ProcessId -eq $process.ParentProcessId } | Select-Object -First 1
        $by = if ($parent) { $parent.Name } else { 'a program that has ended' }
        Write-Host "  $($process.ProcessId) since $($process.CreationDate.ToString('HH:mm:ss')), started by ${by}: $($process.CommandLine)"
    }
}

function Install-Release($release, [string] $folder) {
    $file = Join-Path $folder $release.Asset.name
    Invoke-WebRequest -Uri $release.Asset.browser_download_url -OutFile $file -UseBasicParsing -TimeoutSec 600
    $digest = Get-Field $release.Asset 'digest'
    if ($digest) {
        $algorithm = ($digest -split ':')[0]
        $actual = "${algorithm}:" + (Get-FileHash -Algorithm $algorithm $file).Hash
        if ($actual -ne $digest) { throw "$($release.Asset.name): $actual instead of $digest" }
    }
    # Some installers refuse to run silently unless they are told for whom.
    # Odysync tells them the same when it updates.
    $whom = @()
    $scopes = Get-Field $entry 'scope_args'
    if ($scopes) { $whom = @(Get-Field $scopes $(if ($entry.installer -eq 'exe') { 'machine' } else { 'user' })) }
    $code = switch ($entry.installer) {
        'msi'  { Invoke-Program 'msiexec.exe' @('/i', "`"$file`"", '/qn', '/norestart') }
        'inno' { Invoke-Program $file (@('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-') + $whom) }
        'nsis' { Invoke-Program $file (@('/S') + $whom) }
        'burn' { Invoke-Program $file @('/install', '/quiet', '/norestart') }
        # Into the folder it chooses itself: there is no install yet.
        'exe'  { Invoke-Program $file (@($entry.extra_args | Where-Object { $_ -notmatch '\{install_dir\}' }) + $whom) }
        default { throw "unknown installer kind $_" }
    }
    if ($code -notin 0, 3010, 1641) { throw "$($release.Asset.name) ended with $code" }
}

# Runs `apply` and returns the outcome of the one package it was asked for.
function Invoke-Apply([string] $exe) {
    $text = & $exe --json apply --backend direct --only $App --yes | Out-String
    $code = $LASTEXITCODE
    Write-Host $text
    $entries = @(($text | ConvertFrom-Json).entries | Where-Object { -not $sideBySide -or $_.name -eq $ownName })
    if ($entries.Count -ne 1) { throw "expected one result for $App, got $($entries.Count)" }
    [pscustomobject]@{ Code = $code; Outcome = $entries[0].outcome }
}

function Assert-Refused($result, [string] $status, [string] $pattern, [string] $why) {
    if ($result.Code -eq 0) { throw "${why}: exit code 0 for an update that must be refused" }
    if ($result.Outcome.status -ne $status) { throw "${why}: expected $status, got $($result.Outcome.status)" }
    if ($result.Outcome.detail -notmatch $pattern) { throw "${why}: refused for another reason: $($result.Outcome.detail)" }
    Write-Host "refused as it must be ($why): $($result.Outcome.detail)"
}

# ----------------------------------------------------------------------------

$releases = @(Find-Releases)
if ($releases.Count -eq 0) { throw "no stable release of $App found" }
$sameLine = Get-Field $entry.source 'same_line'

# Publishers create the release first and upload the files later; Telegram once
# took four days. Odysync says so and holds the app back. There is nothing to
# install then, and nothing wrong with the install path.
if (-not $sameLine -and -not $releases[0].Asset) {
    Write-Host "::warning::$App $($releases[0].Text) has no installer (yet); not exercised"
    exit 0
}

$usable = @($releases | Where-Object { $_.Asset } | Sort-Object Version -Descending)
$newest = $usable[0]
$previous = $usable | Where-Object { $_.Version -lt $newest.Version } | Select-Object -First 1
if (-not $previous) { throw "no earlier release of $App with an installer" }
Write-Host "$App ($($entry.installer)): $($previous.Text) -> $($newest.Text)"
if ($PlanOnly) { exit 0 }

# The runner image brings some of these along.
foreach ($present in @(Get-Installed)) {
    Write-Host "removing $($present.Name) $($present.Text) from the image"
    if ($present.Msi) {
        $code = Invoke-Program 'msiexec.exe' @('/x', $present.Key, '/qn', '/norestart')
    } elseif ($present.Bundle) {
        $code = Invoke-Program $present.Bundle @('/uninstall', '/quiet', '/norestart')
    } elseif ($entry.source.type -eq 'mozilla') {
        $code = Invoke-Program $present.Uninstall.Trim('"') @('/S')
    } else {
        throw "$($present.Name) is already on this image and cannot be removed here"
    }
    if ($code -notin 0, 3010, 1641) { throw "removing $($present.Name) ended with $code" }
}
# Mozilla's uninstaller goes on after it has returned.
foreach ($attempt in 1..30) {
    if (-not @(Get-Installed)) { break }
    Start-Sleep -Seconds 2
}
if (@(Get-Installed)) { throw "$App could not be removed from this image" }

$folder = Join-Path $env:RUNNER_TEMP "install-path-$App"
$null = New-Item -ItemType Directory -Force $folder
Install-Release $previous $folder
Assert-Installed $previous 'after installing the previous release'

# These run once they are installed, RustDesk as a service, and Odysync does not
# replace a program that runs. Its user has to close it first, and so does this
# script. In the order in which they have to be stopped.
$runs = @{
    'rustdesk'  = @('RustDesk')
    'greenshot' = @('Greenshot')
    'ollama'    = @('ollama app', 'ollama')
}
if ($runs.ContainsKey($App)) {
    $names = $runs[$App]
    Start-Sleep -Seconds 5
    if (-not (Get-Process -Name $names -ErrorAction SilentlyContinue)) { throw "$App does not run, so its refusal proves nothing" }
    $pattern = 'is running \(.*\\(' + (($names | ForEach-Object { [regex]::Escape($_) }) -join '|') + ')\.exe\)'
    Assert-Refused (Invoke-Apply $Odysync) 'failed' $pattern 'a running program'
    Assert-Installed $previous 'after the refused running program'
    Get-Service -Name "$App*" | Stop-Service -Force
    Show-Running 'before closing it'
    # Until it stays closed: some start themselves again.
    foreach ($attempt in 1..6) {
        foreach ($name in $names) { Get-Process -Name $name -ErrorAction SilentlyContinue | Stop-Process -Force }
        Start-Sleep -Seconds 5
        Show-Running "after closing it $attempt time(s)"
        if (-not (Get-Process -Name $names -ErrorAction SilentlyContinue)) { break }
    }
    if (Get-Process -Name $names -ErrorAction SilentlyContinue) { throw "$App cannot be closed" }
}

# An updater the program brought along would be a reason to refuse as well.
foreach ($part in @(Get-Field $entry 'updaters') | Where-Object { $_ }) {
    Get-Process | Where-Object { $_.Path -and $_.Path.ToLower().Contains($part.ToLower()) } | Stop-Process -Force
}

if ($WrongSignerOdysync) {
    # A valid signature from somebody else than the catalogue names.
    Assert-Refused (Invoke-Apply $WrongSignerOdysync) 'failed' 'was expected' 'another signer'
    Assert-Installed $previous 'after the refused signer'

    # An open program. Only Notepad++ is known to start and stay open here.
    if ($App -eq 'notepad-plus-plus') {
        $program = Start-Process "$env:ProgramFiles\Notepad++\notepad++.exe" -PassThru
        Start-Sleep -Seconds 5
        if ($program.HasExited) { throw 'Notepad++ did not stay open, so the check for open programs proves nothing' }
        # It starts its own updater, which outlives it and is refused as well.
        # Without it, the open program itself has to be the reason.
        Get-Process -Name 'gup' -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Seconds 1
        Assert-Refused (Invoke-Apply $Odysync) 'failed' 'is running \(.*notepad\+\+\.exe\)' 'an open program'
        Assert-Installed $previous 'after the refused open program'
        if ($program.HasExited) { throw 'Notepad++ was closed by Odysync' }
        Stop-Process -Id $program.Id -Force
        $null = $program.WaitForExit(10000)
    }
}

$result = Invoke-Apply $Odysync
if ($result.Code -ne 0 -or $result.Outcome.status -ne 'updated') {
    throw "apply ended with $($result.Code), $($result.Outcome.status)"
}
Assert-Installed $newest 'after odysync apply'

# And it knows that it is done.
$plan = & $Odysync --json scan --backend direct | Out-String
if ($LASTEXITCODE -ne 0) { throw "the scan afterwards ended with $LASTEXITCODE" }
$left = @($plan | ConvertFrom-Json | ForEach-Object { $_ } | Where-Object {
    (Get-Field $_.candidate.id 'alias') -eq $App -and -not $_.blocked_by -and
    (-not $sideBySide -or $_.candidate.name -eq $ownName) })
if ($left.Count) { throw "$App is still offered after the update" }
Write-Host "$App went from $($previous.Text) to $($newest.Text)"
