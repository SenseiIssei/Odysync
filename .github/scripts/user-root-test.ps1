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

# Windows ignores a root that is only written into the user's part of the
# registry. It asks in a window first, and here nobody is there to answer.
Add-Type -Namespace Odysync -Name Window -MemberDefinition @'
[DllImport("user32.dll")]
public static extern bool EnumWindows(EnumProc callback, IntPtr parameter);
public delegate bool EnumProc(IntPtr window, IntPtr parameter);
[DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern int GetClassNameW(IntPtr window, System.Text.StringBuilder name, int size);
[DllImport("user32.dll")]
public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);

/// Answers "yes" in the dialogs of one process, and says how many there were.
public static int SayYes(uint owner) {
    int answered = 0;
    EnumWindows((window, unused) => {
        uint process;
        GetWindowThreadProcessId(window, out process);
        var name = new System.Text.StringBuilder(64);
        GetClassNameW(window, name, name.Capacity);
        if (process == owner && name.ToString() == "#32770") {
            PostMessageW(window, 0x0111 /* WM_COMMAND */, (IntPtr)6 /* IDYES */, IntPtr.Zero);
            answered++;
        }
        return true;
    }, IntPtr.Zero);
    return answered;
}
'@
$file = Join-Path $env:RUNNER_TEMP 'user-root.cer'
[void] (Export-Certificate -Cert $certificate -FilePath $file)
try {
    $adding = Start-Process -FilePath (Join-Path $env:SystemRoot 'System32\certutil.exe') -PassThru `
        -ArgumentList '-user', '-addstore', 'Root', "`"$file`""
    $null = $adding.Handle
    $answered = 0
    foreach ($attempt in 1..60) {
        if ($adding.WaitForExit(500)) { break }
        $answered += [Odysync.Window]::SayYes($adding.Id)
    }
    if (-not $adding.HasExited) { $adding.Kill(); throw "certutil still waits, $answered dialogs answered" }
    Write-Host "certutil ended with $($adding.ExitCode), $answered dialogs answered"

    # In a process of its own, because each reads the stores once.
    # Without double quotes, which do not survive the way there.
    $found = powershell.exe -NoProfile -Command "`$s = Get-AuthenticodeSignature -LiteralPath '$program'; `$s.Status.ToString() + ' ' + `$s.SignerCertificate.Thumbprint"
    Write-Host "Windows says: $found"
    if ($found -ne "Valid $($certificate.Thumbprint)") {
        throw 'Windows does not accept the signature, so its refusal proves nothing'
    }
    if (Test-Path "Cert:\LocalMachine\Root\$($certificate.Thumbprint)") {
        # The user's view includes the computer's, never the other way round.
        throw 'the computer trusts the root as well, so this would prove nothing'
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
