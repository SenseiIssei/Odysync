# Removes a Windows app the way Odysync does it, on a machine that is thrown
# away afterwards.
#
#   1. makes two small apps with almost the same name, signs them with a
#      certificate made for that, and installs them;
#   2. has Odysync remove one of them (`a_real_app_is_removed`);
#   3. compares all packages of all users with those from before: that one is
#      gone, and nothing else has changed.
#
# With -PackOnly it only makes the packages, without signing or installing
# them. That changes nothing and works anywhere.
param([string] $PackOnly)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
if (-not $PackOnly -and -not $env:GITHUB_ACTIONS) {
    throw 'this changes the machine and only runs in CI'
}

$maker = 'CN=Odysync Test Maker'
$names = 'Odysync Test App', 'Odysync Test App Plus'
$work = if ($PackOnly) { $PackOnly } else { Join-Path $env:RUNNER_TEMP 'windows-app-test' }

function Find-Tool([string] $Name) {
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin\10.*\x64'
    $tool = Get-ChildItem (Join-Path $kits $Name) |
        Sort-Object { [version] $_.Directory.Parent.Name } | Select-Object -Last 1
    if (-not $tool) { throw "no $Name in $kits" }
    $tool.FullName
}

function Invoke-Tool([string] $Tool, [string[]] $Arguments) {
    $said = & $Tool $Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Tool ended with ${LASTEXITCODE}: $($said -join "`n")" }
}

# The smallest app Windows accepts. It is never started.
function New-App([string] $Name) {
    $id = $Name -replace ' ', ''
    $folder = Join-Path $work $id
    $null = New-Item -ItemType Directory -Force $folder
    Copy-Item "$env:SystemRoot\System32\where.exe" (Join-Path $folder 'app.exe')
    # A picture of one point.
    $picture = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=='
    [IO.File]::WriteAllBytes((Join-Path $folder 'logo.png'), [Convert]::FromBase64String($picture))
    [IO.File]::WriteAllText((Join-Path $folder 'AppxManifest.xml'), @"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
    xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
    xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
    IgnorableNamespaces="uap rescap">
  <Identity Name="$id" Publisher="$maker" Version="1.2.3.0" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>$Name</DisplayName>
    <PublisherDisplayName>Odysync Test Maker</PublisherDisplayName>
    <Logo>logo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.17763.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources><Resource Language="en-us" /></Resources>
  <Applications>
    <Application Id="App" Executable="app.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="$Name" Description="$Name" BackgroundColor="transparent"
          Square150x150Logo="logo.png" Square44x44Logo="logo.png" />
    </Application>
  </Applications>
  <Capabilities><rescap:Capability Name="runFullTrust" /></Capabilities>
</Package>
"@)
    $package = Join-Path $work "$id.msix"
    Invoke-Tool (Find-Tool 'makeappx.exe') 'pack', '/o', '/d', $folder, '/p', $package
    $package
}

# Name, version and state of every package, for whom it is installed included.
function Get-Packages {
    Get-AppxPackage -AllUsers | ForEach-Object {
        $users = ($_.PackageUserInformation | ForEach-Object { "$_" } | Sort-Object) -join ' '
        "$($_.PackageFullName) $($_.Status) $users"
    } | Sort-Object
}

$packages = $names | ForEach-Object { New-App $_ }
if ($PackOnly) { return $packages }

$certificate = New-SelfSignedCertificate -Type Custom -Subject $maker -KeyUsage DigitalSignature `
    -CertStoreLocation 'Cert:\CurrentUser\My' -NotAfter (Get-Date).AddDays(1) `
    -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}'
$public = Join-Path $work 'maker.cer'
$null = Export-Certificate -Cert $certificate -FilePath $public
$trusted = Import-Certificate -FilePath $public -CertStoreLocation 'Cert:\LocalMachine\TrustedPeople'
try {
    $signtool = Find-Tool 'signtool.exe'
    foreach ($package in $packages) {
        Invoke-Tool $signtool 'sign', '/fd', 'SHA256', '/sha1', $certificate.Thumbprint, $package
        Add-AppxPackage $package
    }
    $gone = (Get-AppxPackage 'OdysyncTestApp').PackageFullName
    if (-not $gone -or -not (Get-AppxPackage 'OdysyncTestAppPlus')) { throw 'the apps are not installed' }
    $before = @(Get-Packages)

    # What cargo says about its progress is no error.
    $ErrorActionPreference = 'Continue'
    cargo test --locked -p odysync-backends --lib -- --ignored --nocapture --exact `
        windows_apps::tests::a_real_app_is_removed
    $ended = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($ended -ne 0) { throw "the test ended with $ended" }

    $after = @(Get-Packages)
    $expected = @($before | Where-Object { -not $_.StartsWith("$gone ") })
    if ($expected.Count -ne $before.Count - 1) { throw "$gone is not in the list once" }
    $changes = @(Compare-Object $expected $after)
    if ($changes) {
        $changes | Format-Table -AutoSize -Wrap | Out-String | Write-Host
        throw 'other packages have changed'
    }
    Write-Host "$gone is gone, and the other $($after.Count) packages are as they were."
}
finally {
    Get-AppxPackage 'OdysyncTestApp*' | Remove-AppxPackage -ErrorAction Continue
    Remove-Item "Cert:\CurrentUser\My\$($certificate.Thumbprint)", $trusted.PSPath -ErrorAction Continue
}
