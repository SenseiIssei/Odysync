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
# `firefox-esr-after-firefox` is not an app of its own but what happens to
# somebody who had Firefox before Firefox ESR; see `Get-AgentProfile`.
#
# `-PlanOnly` looks up which two releases would be used and what would have to be
# removed first, and changes nothing.
param(
    [Parameter(Mandatory)] [string] $App,
    [string] $Odysync,
    # A build whose catalogue expects another signer. With it, step 2 runs.
    [string] $WrongSignerOdysync,
    # Stops after step 1 and adds "<app>=<newest version>" to this file.
    [string] $PreviousOnly,
    # Only compares what is installed with this version.
    [string] $Expect,
    [switch] $PlanOnly,
    # Installs the newest release with `odysync install` where there is none, in
    # place of all of the above. A draft, which Odysync does not know yet, is
    # installed by this script, which then says what that added to the registry
    # and whether the draft recognises it.
    [switch] $Fresh
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

if (-not $PlanOnly -and -not ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted')) {
    throw 'This installs and replaces programs. It only runs on a GitHub-hosted runner.'
}

$afterFirefox = $App -eq 'firefox-esr-after-firefox'
if ($afterFirefox) { $App = 'firefox-esr' }

$catalogFile = Join-Path $PSScriptRoot '..\..\crates\odysync-backends\src\direct\catalog.json'
$catalog = Get-Content -Raw -Encoding UTF8 $catalogFile | ConvertFrom-Json
$entry = $catalog.apps | Where-Object { $_.id -eq $App }
$draft = -not $entry
if ($draft -and ($PlanOnly -or $Fresh)) {
    # A proposal: whether its two releases can be found, and how it is listed
    # once it is installed, is worth knowing early.
    $draftFile = Join-Path $PSScriptRoot '..\..\crates\odysync-backends\catalog\drafts.json'
    $entry = (Get-Content -Raw -Encoding UTF8 $draftFile | ConvertFrom-Json).apps | Where-Object { $_.id -eq $App }
}
if (-not $entry) { throw "$App is not in the catalogue" }
# These publishers offer only their newest version for download, or keep the
# others elsewhere. Windows' own package list names the address and the
# checksum of each; the file still comes from the publisher.
$inWinget = @{
    'slack'   = @{ Id = 'SlackTechnologies.Slack'; From = 'https://downloads.slack-edge.com/desktop-releases/windows/x64/' }
    'calibre' = @{ Id = 'calibre.calibre'; From = 'https://download.calibre-ebook.com/' }
    'plex'    = @{ Id = 'Plex.Plex'; From = 'https://downloads.plex.tv/plex-desktop/' }
}
# Named differently up to the release before the newest one.
$formerAssets = @{ 'bambu-studio' = '^Bambu_Studio_win-v[\d.]+-\d+\.exe$' }
# One earlier version of what Windows' package list does not have.
$earlier = @{ 'faststone-resizer' = '4.4' }
# Where the publisher puts what is no longer the newest.
$archives = @{
    'libreoffice' = 'https://downloadarchive.documentfoundation.org/libreoffice/old/{v}/win/x86_64/LibreOffice_{v}_Win_x86-64.msi'
}

# Read by the trap below, also when this ends before there is anything.
$known = $null
if ($entry.source.type -notin 'github', 'mozilla', 'chrome', 'dotnet-desktop', 'latest', 'text' -and
    -not ($entry.source.type -eq 'json' -and ($Fresh -or $App -eq 'vscode' -or $inWinget.ContainsKey($App)))) {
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
        if (-not $asset -and $formerAssets.ContainsKey($App)) {
            $asset = $release.assets | Where-Object { $_.name -match $formerAssets[$App] } | Select-Object -First 1
        }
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

# What the catalogue itself asks. It names only the newest version, which is all
# a first install needs.
function Find-JsonRelease {
    $endpoint = $entry.source.endpoints.PSObject.Properties | Where-Object { $_.Name -like '*-x64' } | Select-Object -First 1
    $answer = Invoke-RestMethod $endpoint.Value -TimeoutSec 60
    $newest = New-Release (Get-Field $answer $entry.source.version_field) (Get-Field $answer $entry.source.url_field)
    $newest
    if ($App -ne 'vscode') { return }
    # Microsoft lists every version and answers for each like for the newest.
    $api = 'https://update.code.visualstudio.com/api'
    # Unrolled by the assignment, as above.
    $all = Invoke-RestMethod "$api/releases/stable" -TimeoutSec 60
    $before = $all | Where-Object { (ConvertTo-Version $_) -lt $newest.Version } | Select-Object -First 1
    if (-not $before) { return }
    $answer = Invoke-RestMethod "$api/versions/$before/win32-x64-user/stable" -TimeoutSec 60
    New-Release $answer.productVersion $answer.url "sha256:$($answer.sha256hash)"
}

# The page the catalogue reads names the newest version, and the address of a
# file follows from its version. Which versions there were before is in Windows'
# own package list; the files come from the publisher.
function New-TextRelease([string] $version, [string] $address, [string] $again, $found) {
    $parts = $version -split '\.'
    $fill = { param($text)
        # What only the page knows, such as Plex's build, comes from the page.
        if ($found) {
            foreach ($name in [regex]::Matches($text, '\{(\w+)\}') | ForEach-Object { $_.Groups[1].Value }) {
                if ($found.Groups[$name].Success) { $text = $text.Replace("{$name}", $found.Groups[$name].Value) }
            }
        }
        $text = $text.Replace('{v}', $version).Replace('{again}', $again).Replace('{line}', ($parts[0..1] -join '.'))
        $text.Replace('{a}', $parts[0]).Replace('{b}', $parts[1]).Replace('{c}', $parts[2]).Replace('{d}', $parts[-1]) }
    $release = New-Release $version (& $fill $address)
    $recorded = Get-Field $entry.source 'recorded'
    if ($recorded) { $release.Text = & $fill $recorded; $release.Version = ConvertTo-Version $release.Text }
    $release
}
$agent = 'Odysync-CI (+https://github.com/SenseiIssei/Odysync)'
function Test-Address([string] $url) {
    # curl for the same reason as below: some speak newer TLS only.
    $null = & curl.exe -fsLI -A $agent --proto '=https' --max-time 30 $url
    $LASTEXITCODE -eq 0
}
function Find-TextReleases {
    $source = $entry.source
    # Not Invoke-WebRequest: Tuta speaks TLS 1.3 only, which this PowerShell
    # does not know.
    $page = & curl.exe -fsSL -A $agent --proto '=https' --max-time 60 $source.page | Out-String
    if ($LASTEXITCODE) { throw "$($source.page) could not be read: curl ended with $LASTEXITCODE" }
    $found = @([regex]::Matches($page, $source.version.Replace('(?P<', '(?<')) |
        Sort-Object { ConvertTo-Version $_.Groups['v'].Value } -Descending)
    $ids = Get-Content -Raw (Join-Path $PSScriptRoot '..\..\crates\odysync-backends\catalog\winget-ids.json') | ConvertFrom-Json
    # Windows does not list every program.
    $id = Get-Field $ids $App
    $known = @($(if ($id) { Get-WingetVersions $id } else { $earlier[$App] }) | Where-Object { $_ })
    # Odysync stays on the line that is installed. The newest one may have had
    # a single release so far, then the one below it is updated.
    $line = [int] (Get-Field $source 'same_line')
    $starts = @($found | ForEach-Object {
        if ($line) { (($_.Groups['v'].Value -split '\.')[0..($line - 1)] -join '.') + '.' } else { '' } } | Select-Object -Unique)
    $first = $null
    foreach ($start in $starts) {
        $match = $found | Where-Object { $_.Groups['v'].Value.StartsWith($start) } | Select-Object -First 1
        $newest = New-TextRelease $match.Groups['v'].Value $source.files.x64 $match.Groups['again'].Value $match
        if (-not $first) { $first = $newest }
        $before = @($known | Where-Object {
            $_.StartsWith($start) -and (ConvertTo-Version $_) -lt $newest.Version } | Select-Object -First 8)
        foreach ($version in $before) {
            # The list fills short versions up with zeros, and it knows what is
            # written into Windows, where one number may be left out.
            $written = @($version, ($version -replace '(?<=\.\d+)(\.0)+$', ''), ($version -replace '^(\d+\.\d+\.\d+)\.0$', '$1'))
            if (Get-Field $source 'recorded') { $written = @($version -replace '^(\d+\.\d+)\.(\d+)$', '$1.0.$2') }
            foreach ($one in $written | Select-Object -Unique) {
                foreach ($address in @($source.files.x64, $archives[$App] | Where-Object { $_ })) {
                    $release = New-TextRelease $one $address ''
                    if (Test-Address $release.Asset.browser_download_url) { return $newest, $release }
                }
            }
        }
    }
    # A first install needs no earlier one, and some are found elsewhere.
    if ($Fresh -or $inWinget.ContainsKey($App)) { $first }
}

# Newest first.
function Get-WingetVersions([string] $id) {
    $path = "manifests/$($id.Substring(0, 1).ToLower())/$($id -replace '\.', '/')"
    $headers = @{ Accept = 'application/vnd.github+json'; 'User-Agent' = 'odysync-ci' }
    if ($env:GITHUB_TOKEN) { $headers.Authorization = "Bearer $env:GITHUB_TOKEN" }
    $names = Invoke-RestMethod "https://api.github.com/repos/microsoft/winget-pkgs/contents/$path" -Headers $headers -TimeoutSec 60
    $names | ForEach-Object { $_.name } | Where-Object { $_ -match '^\d+(\.\d+)+$' } |
        Sort-Object { ConvertTo-Version $_ } -Descending
}

# The newest version before `$newest` that Windows' package list knows.
function Find-WingetBefore($newest) {
    $id = $inWinget[$App].Id
    $from = $inWinget[$App].From
    $path = "manifests/$($id.Substring(0, 1).ToLower())/$($id -replace '\.', '/')"
    $before = Get-WingetVersions $id | Where-Object { (ConvertTo-Version $_) -lt $newest.Version } | Select-Object -First 1
    if (-not $before) { return }
    $manifest = Invoke-RestMethod "https://raw.githubusercontent.com/microsoft/winget-pkgs/master/$path/$before/$id.installer.yaml" -TimeoutSec 60
    $kind = if ($entry.installer -eq 'msi') { 'msi' } else { 'exe' }
    # One block for each installer; the checksum follows its address.
    foreach ($block in $manifest -split '(?m)^- ' | Select-Object -Skip 1) {
        if ($block -notmatch '(?m)^\s*Architecture: x64\s*$') { continue }
        $url = [regex]::Match($block, "(?m)^\s*InstallerUrl: (\S+\.$kind)\s*$").Groups[1].Value
        $hash = [regex]::Match($block, '(?m)^\s*InstallerSha256: ([0-9A-Fa-f]{64})\s*$').Groups[1].Value
        if ($url -and $hash) {
            if (-not $url.StartsWith($from)) { throw "$url is not from the publisher" }
            return New-Release $before $url "sha256:$hash"
        }
    }
    throw "the package list names no x64 $kind of $App $before"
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
        'json'           { Find-JsonRelease }
        'text'           { Find-TextReleases }
    }
}

# --- What Windows says is installed -----------------------------------------

# Several of these live side by side. The one that is tested is this one.
$sideBySide = (Get-Field $entry 'side_by_side') -eq $true
# What Odysync is asked for: only this one, not the others beside it.
$ownId = switch ($entry.source.type) {
    'dotnet-desktop' { "machine:${App}:$dotnetLine-x64" }
    'latest'         { "machine:${App}:x64" }
    default          { $App }
}

function Test-Name([string] $name) {
    $match = [regex]::Match($name, ($entry.match.display_name -replace '\(\?P<', '(?<'))
    if (-not $match.Success) { return $false }
    if (-not $sideBySide) { return $true }
    $match.Groups['arch'].Value -eq 'x64' -and
        ($entry.source.type -ne 'dotnet-desktop' -or $match.Groups['line'].Value -eq $dotnetLine)
}

# Every entry, also those that Windows hides from its list.
function Get-Listed {
    $roots = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
             'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
             'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
    foreach ($key in Get-ItemProperty $roots -ErrorAction SilentlyContinue) {
        $name = Get-Field $key 'DisplayName'
        if (-not $name) { continue }
        [pscustomobject]@{
            Name = $name; Key = $key.PSChildName
            Hidden = (Get-Field $key 'SystemComponent') -eq 1
            Publisher = "$(Get-Field $key 'Publisher')"
            Msi = (Get-Field $key 'WindowsInstaller') -eq 1
            Bundle = Get-Field $key 'BundleCachePath'
            Uninstall = "$(Get-Field $key 'UninstallString')"
            Folder = "$(Get-Field $key 'InstallLocation')".Trim('"')
            Icon = "$(Get-Field $key 'DisplayIcon')"
            Text = "$(Get-Field $key 'DisplayVersion')"
            Version = ConvertTo-Version "$(Get-Field $key 'DisplayVersion')"
        }
    }
}

function Get-Installed {
    $publisher = Get-Field $entry.match 'publisher'
    Get-Listed | Where-Object {
        -not $_.Hidden -and (Test-Name $_.Name) -and (-not $publisher -or $_.Publisher -match $publisher)
    }
}

# The packages inside a bundle. Visual Studio installs them without the bundle,
# and an older bundle does not replace newer ones: it would be listed, and
# nothing of it would be on the disk.
$packages = switch ($entry.source.type) {
    'latest'         { '^Microsoft Visual C\+\+ .*\bX64 (Minimum|Additional) Runtime - 14\.' }
    'dotnet-desktop' {
        '^Microsoft (Windows Desktop Runtime|\.NET Runtime|\.NET Host FX Resolver|\.NET Host) - ' +
            [regex]::Escape($dotnetLine) + '\.\d+ \(x64\)$'
    }
}

# What the image brings along and would falsify the test, in the order in which
# it has to go.
function Get-InTheWay {
    Get-Installed | Where-Object { -not $_.Msi }
    Get-Installed | Where-Object { $_.Msi }
    if ($entry.source.type -eq 'mozilla') {
        # The normal line and extended support install into the same folder.
        $others = "^Mozilla $($entry.source.product)( ESR)? \("
        Get-Listed | Where-Object { $_.Name -match $others -and -not (Test-Name $_.Name) }
    }
    if ($packages) { Get-Listed | Where-Object { $_.Hidden -and $_.Msi -and $_.Name -match $packages } }
}

# Never green, and never mistaken for a broken install path.
function Stop-NotTested([string] $why) {
    Write-Host "::error title=$App was not tested::$why"
    throw "$App was NOT TESTED: $why"
}

function Remove-FromImage($present) {
    $what = "$($present.Name) $($present.Text)"
    Write-Host "removing $what, which came with this image"
    if ($present.Msi) {
        # Visual Studio depends on some of them. It is not used here.
        $code = Invoke-Program 'msiexec.exe' @('/x', $present.Key, '/qn', '/norestart', 'IGNOREDEPENDENCIES=ALL')
    } elseif ($present.Bundle) {
        $code = Invoke-Program $present.Bundle @('/uninstall', '/quiet', '/norestart')
    } elseif ($entry.source.type -eq 'mozilla') {
        $code = Invoke-Program $present.Uninstall.Trim('"') @('/S')
    } elseif ($entry.source.type -eq 'chrome' -and $present.Uninstall -match '^"([^"]+)" (.+)$') {
        $code = Invoke-Program $Matches[1] @($Matches[2], '--force-uninstall')
    } else {
        Stop-NotTested "$what came with this image, and this script does not know how to remove it"
    }
    # Exit codes differ, and Mozilla's uninstaller goes on after it has
    # returned. What counts is that the entry is gone.
    foreach ($attempt in 1..60) {
        if (-not @(Get-Listed | Where-Object { $_.Key -eq $present.Key -and $_.Name -eq $present.Name })) { return }
        Start-Sleep -Seconds 2
    }
    Stop-NotTested "$what came with this image and could not be removed (its uninstaller ended with $code)"
}

# Firefox's uninstaller leaves the profile of its default browser agent behind,
# and the next Firefox in the same folder uses it again. If that one is older by
# a major version, as extended support is, it opens a message about the profile
# although it was installed silently, and its installer waits until somebody
# answers. Nobody does here.
$profiles = Join-Path $env:APPDATA 'Mozilla\Firefox\Background Tasks Profiles'

# The agent's profiles, each with the major version that used it last.
function Get-AgentProfile {
    foreach ($place in Get-ChildItem $profiles -Directory -Filter '*-defaultagent' -ErrorAction SilentlyContinue) {
        $file = Join-Path $place.FullName 'compatibility.ini'
        if (-not (Test-Path $file)) { continue }
        $match = [regex]::Match((Get-Content -Raw $file), '(?m)^LastVersion=((\d+)\.[^_\r\n]*)')
        if (-not $match.Success) { continue }
        [pscustomobject]@{ Path = $place.FullName; Text = $match.Groups[1].Value; Major = [int] $match.Groups[2].Value }
    }
}

# Puts what the newer Firefox left behind aside, as it is.
function Save-AgentProfile([string] $to, [int] $than) {
    $left = @(Get-AgentProfile | Where-Object { $_.Major -gt $than })
    if ($left.Count -ne 1) { Stop-NotTested "expected one background profile of a Firefox newer than $than, found $($left.Count)" }
    Copy-Item $left[0].Path $to -Recurse
    Write-Host "kept the background profile of Firefox $($left[0].Text)"
    $left[0]
}

# And back, into the place where the installed one looks for it.
function Restore-AgentProfile([string] $from, $saved) {
    $now = @(Get-AgentProfile)
    if ($now.Count -ne 1) { Stop-NotTested "expected one background profile after the install, found $($now.Count)" }
    Get-ChildItem $now[0].Path -Force | Remove-Item -Recurse -Force
    Get-ChildItem $from -Force | Copy-Item -Destination $now[0].Path -Recurse -Force
    $now = @(Get-AgentProfile)
    if ($now.Count -ne 1 -or $now[0].Text -ne $saved.Text) { Stop-NotTested 'the background profile could not be put back' }
    Write-Host "the background profile is that of Firefox $($now[0].Text) again"
}

function Remove-AgentProfiles {
    if (-not (Test-Path $profiles)) { return }
    foreach ($one in Get-AgentProfile) {
        Write-Host "removing the background profile $(Split-Path -Leaf $one.Path), last used by $($one.Text)"
    }
    # The uninstaller may still be at work in it.
    foreach ($attempt in 1..30) {
        Remove-Item $profiles -Recurse -Force -ErrorAction SilentlyContinue
        if (-not (Test-Path $profiles)) { return }
        Start-Sleep -Seconds 2
    }
    Stop-NotTested "$profiles came with this image and could not be removed"
}

# Not only the entry: the program itself, for those that come with the image.
function Assert-Files($installed, $wanted, [string] $when) {
    if ($packages) {
        $short = $wanted.Version.ToString(3)
        $found = @(Get-Listed | Where-Object { $_.Msi -and $_.Name -match $packages } | ForEach-Object { $_.Name })
        Write-Host "packages ${when}: $($found -join ', ')"
        $right = @($found | Where-Object { $_ -match "- $([regex]::Escape($short))( |$)" })
        if ($right.Count -eq 0 -or $right.Count -ne $found.Count) { throw "${when}: the packages are not those of $short" }
        return
    }
    $program = switch ($entry.source.type) {
        'mozilla' { "$($entry.source.product).exe" }
        'chrome'  { 'chrome.exe' }
        default   { return }
    }
    $file = Join-Path $installed.Folder $program
    $text = (Get-Item $file).VersionInfo.ProductVersion
    Write-Host "$file ${when}: $text"
    if ((ConvertTo-Version $text) -ne $wanted.Version) { throw "${when}: $file is $text instead of $($wanted.Text)" }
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
    Assert-Files $installed[0] $wanted $when
}

# What the installs so far have added to the list. Only these three: that is
# what the catalogue needs to recognise a program, and the log is public.
function Get-Mark($listed) { "$($listed.Key)|$($listed.Name)|$($listed.Text)|$($listed.Publisher)" }
function Show-NewEntries([string[]] $known) {
    $new = @(Get-Listed | Where-Object { (Get-Mark $_) -notin $known })
    Write-Host "new entries in the registry: $($new.Count)"
    foreach ($one in $new) {
        $what = "name '$($one.Name)', version '$($one.Text)', publisher '$($one.Publisher)'"
        Write-Host "  $($what -replace '\s+', ' ')"
    }
}

# --- Running things ---------------------------------------------------------

# Not `Start-Process -Wait`: that also waits for everything the installer
# started, and some installers start the program they installed.
function Invoke-Program([string] $file, [string[]] $arguments, [double] $minutes = 15) {
    $process = Start-Process -FilePath $file -ArgumentList $arguments -PassThru
    # Without this the exit code is gone once the process has ended.
    $null = $process.Handle
    if (-not $process.WaitForExit([int] ($minutes * 60000))) {
        Stop-Hanging $process
        throw "$file did not finish in $minutes minutes"
    }
    $process.ExitCode
}

# Says what a program that does not end is waiting for, then ends it and what it
# started. Nothing in here may hide that it did not end.
function Stop-Hanging($process) {
    try {
        $all = @(Get-CimInstance Win32_Process)
        # A number is used again once its process has ended: what is older than
        # its parent was not started by it.
        $own = @($all | Where-Object { $_.ProcessId -eq $process.Id })
        for ($i = 0; $i -lt $own.Count; $i++) {
            $parent = $own[$i]
            $own += @($all | Where-Object {
                $_.ParentProcessId -eq $parent.ProcessId -and $_.ProcessId -ne $parent.ProcessId -and
                    $_.CreationDate -ge $parent.CreationDate })
        }
        Write-Processes "$($process.Id) does not end; it and what it started" $own $all
        # A step in between may have ended, and what it started has no parent.
        $others = @($all | Where-Object {
            $_.CreationDate -ge $own[0].CreationDate -and $_.ProcessId -notin $own.ProcessId })
        Write-Processes 'started since then by others' $others $all
        # From the outside in, so that nobody goes on once its child is gone.
        foreach ($one in $own) { Stop-Process -Id $one.ProcessId -Force -ErrorAction SilentlyContinue }
    } catch {
        Write-Host "what it waits for could not be found out: $_"
        Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
    }
}

function Write-Processes([string] $what, $some, $all) {
    Write-Host "${what}: $(@($some).Count)"
    foreach ($process in $some) {
        $parent = $all | Where-Object { $_.ProcessId -eq $process.ParentProcessId } | Select-Object -First 1
        $by = if ($parent) { "$($parent.Name) ($($parent.ProcessId))" } else { 'a program that has ended' }
        $line = "$($process.CommandLine)" -replace '\s+', ' '
        if ($line.Length -gt 300) { $line = $line.Substring(0, 300) + '...' }
        Write-Host "  $($process.ProcessId) $($process.Name) since $($process.CreationDate.ToString('HH:mm:ss')), started by ${by}: $line"
        foreach ($window in Get-Windows $process.ProcessId) { Write-Host "    window: $window" }
    }
}

# The visible windows of a process: title, and the texts in it.
function Get-Windows([int] $id) {
    if (-not ('OpenWindows' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class OpenWindows {
    delegate bool Each(IntPtr window, IntPtr unused);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr unused);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Each each, IntPtr unused);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    // With a limit: a window that hangs must not take this script along.
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(
        IntPtr window, uint message, IntPtr size, StringBuilder text, uint flags, uint milliseconds, out IntPtr result);
    static string Text(IntPtr window) {
        var text = new StringBuilder(1024);
        IntPtr length;
        SendMessageTimeoutW(window, 0x000D, (IntPtr) text.Capacity, text, 2, 1000, out length);
        return text.ToString().Trim();
    }
    public static string[] Of(int id) {
        var found = new List<string>();
        EnumWindows((window, unused) => {
            uint owner;
            GetWindowThreadProcessId(window, out owner);
            if (owner != id || !IsWindowVisible(window)) return true;
            var texts = new List<string> { Text(window) };
            EnumChildWindows(window, (child, none) => {
                var text = Text(child);
                if (text != "" && texts.Count < 20) texts.Add(text);
                return true;
            }, IntPtr.Zero);
            found.Add(string.Join(" | ", texts));
            return true;
        }, IntPtr.Zero);
        return found.ToArray();
    }
}
'@
    }
    [OpenWindows]::Of($id)
}

# What runs from the programs in `$names`, and what started it.
function Show-Running([string] $when) {
    $all = @(Get-CimInstance Win32_Process)
    $own = @($all | Where-Object { [IO.Path]::GetFileNameWithoutExtension($_.Name) -in $names })
    Write-Processes "running $when" $own $all
}

function Install-Release($release, [string] $folder) {
    $file = Join-Path $folder $release.Asset.name
    $url = $release.Asset.browser_download_url
    & curl.exe -fsSL -A $agent --proto '=https' --retry 2 --max-time 600 -o $file $url
    if ($LASTEXITCODE) { throw "$url could not be downloaded: curl ended with $LASTEXITCODE" }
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
    if ($code -eq 1638) { Stop-NotTested "$($release.Asset.name) says that a newer version is still on this image" }
    if ($code -notin 0, 3010, 1641) { throw "$($release.Asset.name) ended with $code" }
}

# Runs `apply` and returns the outcome of the one package it was asked for.
function Invoke-Apply([string] $exe) {
    $text = & $exe --json apply --backend direct --only $ownId --yes | Out-String
    $code = $LASTEXITCODE
    Write-Host $text
    $entries = @(($text | ConvertFrom-Json).entries)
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

if ($Expect) {
    Assert-Installed ([pscustomobject]@{ Text = $Expect; Version = ConvertTo-Version $Expect }) 'afterwards'
    exit 0
}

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
if ($inWinget.ContainsKey($App)) { $usable += @(Find-WingetBefore $newest) }
$previous = $usable | Where-Object { $_.Version -lt $newest.Version } | Select-Object -First 1
if ($Fresh) {
    Write-Host "$App ($($entry.installer)): nothing -> $($newest.Text)"
} else {
    if (-not $previous) { throw "no earlier release of $App with an installer" }
    Write-Host "$App ($($entry.installer)): $($previous.Text) -> $($newest.Text)"
}
if ($PlanOnly) {
    foreach ($present in @(Get-InTheWay)) { Write-Host "  to be removed first: $($present.Name) $($present.Text)" }
    exit 0
}

# One after the other: removing a bundle removes its packages as well.
foreach ($round in 1..20) {
    $present = Get-InTheWay | Select-Object -First 1
    if (-not $present) { break }
    Remove-FromImage $present
}
$left = @(Get-InTheWay | ForEach-Object { "$($_.Name) $($_.Text)" })
if ($left.Count) { Stop-NotTested "this image still has $($left -join ', ')" }

$folder = Join-Path $env:RUNNER_TEMP "install-path-$App"
$null = New-Item -ItemType Directory -Force $folder
$savedIn = Join-Path $folder 'agent-profile'
if ($afterFirefox) { $saved = Save-AgentProfile $savedIn $newest.Version.Major }
if ((Get-Field $entry.source 'product') -eq 'firefox') { Remove-AgentProfiles }
$known = @(Get-Listed | ForEach-Object { Get-Mark $_ })
trap {
    try { if ($null -ne $known) { Show-NewEntries $known } } catch { Write-Host "the new entries could not be read: $_" }
    break
}
if ($Fresh -and $draft) {
    Install-Release $newest $folder
    # Some installers write their entry after they have returned.
    Start-Sleep -Seconds 20
    Show-NewEntries $known
    # Installed but not recognised is how Bruno and OpenShot went wrong.
    Assert-Installed $newest 'after its own installer'
    exit 0
}
if ($Fresh) {
    $text = & $Odysync --json install $App --yes | Out-String
    $code = $LASTEXITCODE
    Write-Host $text
    $entries = @(($text | ConvertFrom-Json).entries)
    if ($code -ne 0 -or $entries.Count -ne 1 -or $entries[0].outcome.status -ne 'updated') { throw "install ended with $code" }
    Assert-Installed $newest 'after odysync install'
    # A second time there is nothing left to do.
    $text = & $Odysync --json install $App --yes | Out-String
    if ($LASTEXITCODE -ne 0 -or @(($text | ConvertFrom-Json).entries).Count) { throw "a second install did something: $text" }
    exit 0
}
Install-Release $previous $folder
Assert-Installed $previous 'after installing the previous release'
if ($PreviousOnly) {
    Add-Content -Path $PreviousOnly -Value "$App=$($newest.Text)"
    exit 0
}

if ($afterFirefox) {
    # Without help the installer now waits for an answer until it is stopped.
    # Afterwards the profile belongs to the new version: the agent did run, and
    # the next update has nothing to ask any more.
    Restore-AgentProfile $savedIn $saved
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $result = Invoke-Apply $Odysync
    Write-Host "odysync apply took $([int] $watch.Elapsed.TotalSeconds) seconds"
    if ($result.Code -ne 0 -or $result.Outcome.status -ne 'updated') {
        throw "apply ended with $($result.Code), $($result.Outcome.status)"
    }
    Assert-Installed $newest 'after odysync apply'
    $now = @(Get-AgentProfile)
    if ($now.Count -ne 1 -or $now[0].Major -ne $newest.Version.Major) {
        throw "the background profile was last used by $($now.Text -join ', ') instead of $($newest.Text)"
    }
    Write-Host "$App went from $($previous.Text) to $($newest.Text) with a background profile of Firefox $($saved.Text)"
    exit 0
}

# These run once they are installed, RustDesk as a service, and Odysync does not
# replace a program that runs. Its user has to close it first, and so does this
# script. In the order in which they have to be stopped.
$runs = @{
    'rustdesk'  = @('RustDesk')
    'greenshot' = @('Greenshot')
    'ollama'    = @('ollama app', 'ollama')
    'plex'      = @('Plex')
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

$updaters = @(Get-Field $entry 'updaters' | Where-Object { $_ })

# Others may start themselves as well, which nobody knows beforehand. What runs
# has to be the reason for a refusal, and is closed then.
function Get-OwnFolder {
    $installed = @(Get-Installed)[0]
    # Without a folder of its own: where its icon or its uninstaller is.
    $file = [regex]::Match("$($installed.Icon)`n$($installed.Uninstall)", '(?im)^"?([a-z]:\\[^"\r\n]+?\.(exe|ico))').Groups[1].Value
    $folder = if ($installed.Folder) { $installed.Folder } elseif ($file) { Split-Path $file }
    # A folder that is not its own would say that half of Windows runs.
    if ($folder -and $folder.TrimEnd('\') -notin $env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:LOCALAPPDATA -and
        $folder -notlike "$env:SystemRoot*") { $folder.TrimEnd('\') + '\' }
}
function Get-OwnRunning([string] $folder) {
    @(Get-CimInstance Win32_Process | Where-Object {
        "$($_.ExecutablePath)".StartsWith($folder, [StringComparison]::OrdinalIgnoreCase) })
}
$own = if (-not $runs.ContainsKey($App) -and -not $updaters.Count) { Get-OwnFolder }
if ($own) {
    Start-Sleep -Seconds 5
    $running = @(Get-OwnRunning $own)
    if ($running.Count) {
        Write-Processes "$App started itself" $running @(Get-CimInstance Win32_Process)
        Assert-Refused (Invoke-Apply $Odysync) 'failed' 'is running' 'a running program'
        Assert-Installed $previous 'after the refused running program'
        foreach ($attempt in 1..6) {
            Get-CimInstance Win32_Service | Where-Object {
                $_.State -ne 'Stopped' -and "$($_.PathName)".Trim('"').StartsWith($own, [StringComparison]::OrdinalIgnoreCase)
            } | ForEach-Object { Stop-Service -Name $_.Name -Force -ErrorAction SilentlyContinue }
            foreach ($one in Get-OwnRunning $own) { Stop-Process -Id $one.ProcessId -Force -ErrorAction SilentlyContinue }
            Start-Sleep -Seconds 5
            $running = @(Get-OwnRunning $own)
            if (-not $running.Count) { break }
        }
        if ($running.Count) { throw "$App cannot be closed: $($running.Name -join ', ')" }
    }
}

# A program that brings its own updater is left to it while that one works.
function Get-Updaters {
    Get-Process | Where-Object {
        $path = $_.Path
        $path -and @($updaters | Where-Object { $path.IndexOf($_, [StringComparison]::OrdinalIgnoreCase) -ge 0 }).Count
    }
}
if ($updaters.Count) {
    # The real one comes and goes. This one only stands where it would be.
    $place = Join-Path $folder $updaters[0].Trim('\')
    $null = New-Item -ItemType Directory -Force $place
    $standIn = Join-Path $place 'updater.exe'
    Add-Type -OutputType ConsoleApplication -OutputAssembly $standIn `
        -TypeDefinition 'static class Updater { static void Main() { System.Threading.Thread.Sleep(3600000); } }'
    $null = Start-Process $standIn -WindowStyle Hidden
    Start-Sleep -Seconds 2
    if (-not @(Get-Updaters)) { throw 'the stand-in for the updater does not run, so the refusal proves nothing' }
    Assert-Refused (Invoke-Apply $Odysync) 'failed' 'is updating itself' 'its own updater at work'
    Assert-Installed $previous 'after the refused updater'
    foreach ($attempt in 1..6) {
        Get-Updaters | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 2
        if (-not @(Get-Updaters)) { break }
    }
    if (@(Get-Updaters)) { throw "the updater of $App cannot be stopped" }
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
    -not $_.blocked_by -and $ownId -in $_.candidate.id.native, (Get-Field $_.candidate.id 'alias') })
if ($left.Count) { throw "$App is still offered after the update" }
Write-Host "$App went from $($previous.Text) to $($newest.Text)"
