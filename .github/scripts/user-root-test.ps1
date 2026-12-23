# Checks that a signature counts only when the computer trusts its root, not
# just the current user.
#
#   1. genuine programs on this machine keep their signature;
#   2. a program signed under a root that only this user trusts is refused.
#
# Step 2 changes the certificate store, so it only runs on a machine that is
# thrown away afterwards.

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

if (-not ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted')) {
    throw 'This changes the certificate store. It only runs on a GitHub-hosted runner.'
}

function Invoke-Test([string] $name, [string[]] $options) {
    $lines = @(cargo test --locked -p odysync-verify --lib -- --exact "authenticode::tests::$name" --nocapture @options)
    $code = $LASTEXITCODE
    $lines | Write-Host
    if ($code -ne 0) { throw "$name failed" }
    # A name that matches nothing would pass as well.
    if (-not ($lines -match '^test result: ok\. 1 passed')) { throw "$name did not run" }
}

$env:ODYSYNC_SIGNED = $env:ProgramFiles
Invoke-Test 'what_the_computer_trusts_keeps_its_signature' @()

# The certificate is its own root, so there is no issuer to ask about it.
$certificate = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Odysync CI user root' `
    -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(1)
$program = Join-Path $env:RUNNER_TEMP 'user-signed.exe'
Copy-Item (Join-Path $env:SystemRoot 'System32\where.exe') $program
$place = "HKCU:\Software\Microsoft\SystemCertificates\Root\Certificates\$($certificate.Thumbprint)"
try {
    [void] (Set-AuthenticodeSignature -LiteralPath $program -Certificate $certificate -HashAlgorithm SHA256)
    [void] (New-Item -Path $place -Force)
    [void] (New-ItemProperty -Path $place -Name Blob -PropertyType Binary `
        -Value $certificate.Export('SerializedCert'))
    if (Test-Path "Cert:\LocalMachine\Root\$($certificate.Thumbprint)") {
        # The user's view includes the computer's, never the other way round.
        throw 'the computer trusts the root as well, so this would prove nothing'
    }

    $env:ODYSYNC_USER_SIGNED = $program
    # The test itself first makes sure that Windows accepts the signature.
    Invoke-Test 'a_root_only_the_user_trusts_is_not_enough' @('--ignored')
}
finally {
    Remove-Item -Path $place -Recurse -ErrorAction SilentlyContinue
    Remove-Item -Path "Cert:\CurrentUser\My\$($certificate.Thumbprint)" -ErrorAction SilentlyContinue
}
