# For the tests that need a root certificate only the current user trusts.
# Changes the certificate store, so it only runs on a machine that is thrown
# away afterwards.

if (-not ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted')) {
    throw 'This changes the certificate store. It only runs on a GitHub-hosted runner.'
}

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

function Add-UserRoot($certificate) {
    $file = Join-Path $env:RUNNER_TEMP 'user-root.cer'
    [void] (Export-Certificate -Cert $certificate -FilePath $file)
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
    if (Test-Path "Cert:\LocalMachine\Root\$($certificate.Thumbprint)") {
        # The user's view includes the computer's, never the other way round.
        throw 'the computer trusts the root as well, so this would prove nothing'
    }
}
