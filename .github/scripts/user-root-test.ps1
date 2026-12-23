# Checks that a signature counts only when the computer trusts its root, not
# just the current user.
#
#   1. a program signed under a root that only this user trusts is refused;
#   2. genuine programs on this machine keep their signature.
#
# Step 1 changes the certificate store, so it only runs on a machine that is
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

# The certificate is its own root, so there is no issuer to ask about it.
$certificate = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Odysync CI user root' `
    -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(1)
$program = Join-Path $env:RUNNER_TEMP 'user-signed.exe'
# Made here: a copy of one of Windows' programs is vouched for by a catalog,
# whatever else it is signed with.
Add-Type -TypeDefinition 'public static class Nothing { public static void Main() { } }' `
    -OutputAssembly $program -OutputType ConsoleApplication
[void] (Set-AuthenticodeSignature -LiteralPath $program -Certificate $certificate -HashAlgorithm SHA256)

. (Join-Path $PSScriptRoot 'user-root.ps1')
try {
    Add-UserRoot $certificate

    # In a process of its own, because each reads the stores once.
    # Without double quotes, which do not survive the way there.
    $found = powershell.exe -NoProfile -Command "`$s = Get-AuthenticodeSignature -LiteralPath '$program'; `$s.Status.ToString() + ' ' + `$s.SignerCertificate.Thumbprint"
    Write-Host "Windows says: $found"
    if ($found -ne "Valid $($certificate.Thumbprint)") {
        throw 'Windows does not accept the signature, so its refusal proves nothing'
    }

    $env:ODYSYNC_USER_SIGNED = $program
    # The test itself first makes sure that Windows accepts the signature.
    Invoke-Test 'a_root_only_the_user_trusts_is_not_enough' @('--ignored')
}
finally {
    Remove-Item -Path "Cert:\CurrentUser\My\$($certificate.Thumbprint)" -ErrorAction SilentlyContinue
}

$env:ODYSYNC_SIGNED = $env:ProgramFiles
Invoke-Test 'what_the_computer_trusts_keeps_its_signature' @()
