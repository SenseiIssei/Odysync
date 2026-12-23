# A driver for the tests: a device made up here, and packages for it with no
# code in them, only an INF and its catalogue. Trusts a certificate made on the
# spot, so it only runs on a machine that is thrown away afterwards.

if (-not ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted')) {
    throw 'This changes the driver store. It only runs on a GitHub-hosted runner.'
}

$hardwareId = 'ROOT\ODYSYNCTEST'
$work = Join-Path $env:RUNNER_TEMP 'odysync-driver'
$null = New-Item -ItemType Directory -Force $work

# Windows takes a package only from a publisher it trusts.
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Odysync driver test' `
    -CertStoreLocation Cert:\LocalMachine\My
$file = Join-Path $work 'test.cer'
$null = Export-Certificate -Cert $cert -FilePath $file
foreach ($store in 'Root', 'TrustedPublisher') {
    $null = Import-Certificate -FilePath $file -CertStoreLocation "Cert:\LocalMachine\$store"
}

function New-Package([string]$Version, [string]$Date) {
    $dir = Join-Path $work $Version
    $null = New-Item -ItemType Directory -Force $dir
    $inf = Join-Path $dir 'odysynctest.inf'
    @"
[Version]
Signature="`$WINDOWS NT`$"
Class=System
ClassGuid={4d36e97d-e325-11ce-bfc1-08002be10318}
Provider=%Maker%
CatalogFile=odysynctest.cat
DriverVer=$Date,$Version
PnpLockdown=1

[Manufacturer]
%Maker%=Models,NTamd64

[Models.NTamd64]
%Device%=Install,$hardwareId

[Install.NT]

[Install.NT.Services]
AddService=,0x00000002

[Strings]
Maker="Odysync driver test"
Device="Odysync test device"
"@ | Set-Content -Path $inf -Encoding ASCII

    $cat = Join-Path $dir 'odysynctest.cat'
    # The driver kit's own tool where the runner has it.
    $tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter Inf2Cat.exe `
        -ErrorAction SilentlyContinue | Select-Object -Last 1
    if ($tool) {
        & $tool.FullName "/driver:$dir" /os:10_X64 | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "Inf2Cat ended with $LASTEXITCODE" }
    } else {
        $null = New-FileCatalog -Path $inf -CatalogFilePath $cat -CatalogVersion 2.0
    }
    $signed = Set-AuthenticodeSignature -FilePath $cat -Certificate $cert -HashAlgorithm SHA256
    if ($signed.Status -ne 'Valid') { throw "The catalogue is not signed: $($signed.StatusMessage)" }
    $inf
}

# A device without hardware, as Device Manager's "add legacy hardware" makes it.
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

public static class TestDevice {
    [StructLayout(LayoutKind.Sequential)]
    struct Info { public int Size; public Guid Class; public int Instance; public IntPtr Reserved; }

    [DllImport("setupapi.dll", SetLastError = true)]
    static extern IntPtr SetupDiCreateDeviceInfoList(ref Guid cls, IntPtr parent);
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode, EntryPoint = "SetupDiCreateDeviceInfoW")]
    static extern bool Create(IntPtr set, string name, ref Guid cls, string description, IntPtr parent, int flags, ref Info info);
    [DllImport("setupapi.dll", SetLastError = true, EntryPoint = "SetupDiSetDeviceRegistryPropertyW")]
    static extern bool SetProperty(IntPtr set, ref Info info, int property, byte[] value, int size);
    [DllImport("setupapi.dll", SetLastError = true)]
    static extern bool SetupDiCallClassInstaller(int function, IntPtr set, ref Info info);
    [DllImport("setupapi.dll")]
    static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);

    static void Check(bool ok) { if (!ok) throw new Win32Exception(Marshal.GetLastWin32Error()); }

    public static void Add(string hardwareId) {
        Guid system = new Guid("4d36e97d-e325-11ce-bfc1-08002be10318");
        IntPtr set = SetupDiCreateDeviceInfoList(ref system, IntPtr.Zero);
        Check(set != new IntPtr(-1));
        try {
            Info info = new Info();
            info.Size = Marshal.SizeOf(typeof(Info));
            Check(Create(set, "ODYSYNCTEST", ref system, null, IntPtr.Zero, 1 /* generate id */, ref info));
            byte[] id = Encoding.Unicode.GetBytes(hardwareId + "\0\0");
            Check(SetProperty(set, ref info, 1 /* hardware id */, id, id.Length));
            Check(SetupDiCallClassInstaller(0x19 /* register device */, set, ref info));
        } finally { SetupDiDestroyDeviceInfoList(set); }
    }
}
'@
