/**
 * Demo answers for every command, used when the UI runs outside Tauri.
 *
 * This is what the README screenshots show and what the component tests run
 * against, so it is kept realistic: real app names, plausible versions, the
 * same shapes the Rust side returns. It never runs inside the app: `bridge`
 * imports it only when there is no Tauri IPC.
 */
import { emitLocal } from "../events";
import type {
  ApplyRequest,
  ApplyResultDto,
  AutomationStatus,
  AutoReport,
  BackendDto,
  ChangeDto,
  CleanupItemDto,
  CleanupPartDto,
  CleanupResultDto,
  ComponentStatus,
  Config,
  DeviceProblem,
  DiskReadingDto,
  DriverBackupDto,
  DriverRestoreDto,
  HardwareInfoDto,
  HardwareReport,
  MakerSetup,
  StartTimes,
  OptionalDriver,
  OptionalDriversDto,
  BackgroundItem,
  BackgroundReport,
  Folder,
  FolderPlace,
  FolderReport,
  KeptVersion,
  KeptVersions,
  UndoOutlookDto,
  HealthReportDto,
  HistoryEntryDto,
  HoldRequest,
  InstalledPackageDto,
  InstalledProgramDto,
  OpenProgram,
  OpenProgramPhase,
  OpenProgramResult,
  UninstallResult,
  WaitingUpdate,
  DuplicateReport,
  LargeFileReport,
  Leftover,
  LeftoverReport,
  OrphansDto,
  PrivacyReport,
  PrivacySwitch,
  Said,
  ScanProgressEvent,
  SourceAnswer,
  ScanReport,
  ScanResult,
  StartupProgramDto,
  WindowsApp,
  Blocker,
  BlockingFound,
  InstallChoice,
  InstallPlan,
  FullDrive,
  InstallerReport,
} from "../types";

const GB = 1024 * 1024 * 1024;

/** The demo's dates, moved so that its "today" is the real one. */
const DEMO_NOW = Date.parse("2026-10-15T20:30:00Z");
const at = (time: string) => new Date(Date.parse(time) - DEMO_NOW + Date.now()).toISOString();
const MB = 1024 * 1024;

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

/**
 * What the demo has "done", so a one-click fix in the browser behaves like the
 * app: installed updates leave the list and cleaned categories measure zero.
 */
const applied = new Set<string>();
const cleaned = new Set<string>();
const schedules = new Set<string>();
/** Startup programs that were switched since, by name. */
const switched = new Map<string, boolean>();
let automation: AutomationStatus = {
  enabled: true,
  frequency: "daily",
  time: "12:00",
  quiet: true,
  paused_until: null,
  last_run: at("2026-10-15T10:04:12Z"),
  problems: [],
};
const autoReports: AutoReport[] = [
  {
    started: at("2026-10-15T10:00:00Z"),
    finished: at("2026-10-15T10:04:12Z"),
    end: "complete",
    dry_run: false,
    updated: [
      { name: "Telegram Desktop", from: "7.5.3", to: "7.5.4" },
      { name: "7-Zip", from: "26.02", to: "26.06" },
    ],
    waiting: [
      { name: "OBS Studio", reason: { id: "reason.tooNew", args: { version: "33.0", n: 2 } } },
      { name: "Git for Windows", reason: { id: "reason.admin" } },
      { name: "Firefox", reason: { id: "apply.running", args: { name: "Firefox" } } },
    ],
    failed: [],
    unreachable: [],
    reclaimed_bytes: 1_288_490_188,
    reboot_required: false,
  },
  {
    started: at("2026-10-14T10:00:00Z"),
    finished: at("2026-10-14T10:01:30Z"),
    end: "user-returned",
    dry_run: false,
    updated: [],
    waiting: [],
    failed: [],
    unreachable: [],
    reclaimed_bytes: 0,
    reboot_required: false,
  },
];
/** Held packages, as `backend:id`. */
const holds = new Set<string>();

/** What is running, so that it can be cancelled or refused like in the app. */
let applyRunning = false;
let applyCancelled = false;
let scanCancelled = false;

/** `?warn` shows what the demo otherwise has no reason to: things going wrong. */
const WARN = new URLSearchParams(window.location.search).has("warn");

/** A sentence the way the Rust side sends it, its English complete. */
function says(id: string, en: string, args: Said["args"] = {}): Said {
  return { id, args, en: en.replace(/\{(\w+)\}/g, (_, name: string) => String(args[name])) };
}
const NEEDS_ADMIN = says("reason.admin", "requires administrator privileges");

const weeksAgo = (weeks: number) => new Date(Date.now() - weeks * 7 * 24 * 3600_000).toISOString();

/** One reading a week, the latest today; the last few of them with a problem. */
const readings = (wear: (number | null)[], problems = 0): DiskReadingDto[] =>
  wear.map((wear_percent, i) => ({
    at: weeksAgo(wear.length - 1 - i),
    reported: i >= wear.length - problems ? "warning" : "good",
    wear_percent,
  }));

const health: HealthReportDto = {
  disks: [
    {
      name: "Example SSD 2TB",
      kind: "NVMe SSD",
      size_bytes: 2000 * GB,
      state: "good",
      summary: "Healthy.",
      said: says("disk.healthy", "Healthy."),
      temperature_c: 41,
      wear_percent: 3,
      power_on_hours: 4211,
      history: readings([1, 1, null, 2, 2, 2, null, 3, 3]),
    },
    {
      name: "WD_BLACK SN850X 4TB",
      kind: "NVMe SSD",
      size_bytes: 4000 * GB,
      state: "good",
      summary: "Healthy.",
      said: says("disk.healthy", "Healthy."),
      temperature_c: 46,
      wear_percent: 9,
      power_on_hours: 9873,
      history: readings([7, 7, 8, 8, 8, 9]),
    },
    {
      name: "Crucial MX500 1TB",
      kind: "SATA SSD",
      size_bytes: 1000 * GB,
      state: "warning",
      summary: "The disk reports first problems. Keep a current backup.",
      said: says("disk.warning", "The disk reports first problems. Keep a current backup."),
      temperature_c: 38,
      wear_percent: 71,
      power_on_hours: 31_240,
      history: readings([62, 63, 64, null, null, 66, 67, 68, 69, 70, 71], 3),
      worse: {
        since: weeksAgo(2),
        said: says("disk.worse.reported", "The disk reports problems it did not report before."),
      },
    },
  ],
  battery: null,
  notes: [],
};

const backends: BackendDto[] = [
  b("direct", "Direct from publisher", true, true, false, "verified by Odysync"),
  b("windows-update", "Windows Update (security & quality)", true, true, false, "verified by the Windows Update Agent"),
  b("windows-drivers", "Windows Update (Drivers)", true, true, false, "verified by the Windows Update Agent"),
  b("windows-defender-update", "Microsoft Defender definitions", true, true, false, "verified by the Windows Update Agent"),
  b("nvidia-gpu", "NVIDIA GPU Driver", true, true, false, "verified by Odysync"),
  b("windows-feature-update", "Windows feature upgrades", true, false, true, "verified by the Windows Update Agent"),
  b("winget", "winget", true, false, true, "verified by winget"),
  b("msstore", "Microsoft Store", true, false, true, "verified by the Microsoft Store"),
  b("chocolatey", "Chocolatey", false, true, false, "verified by Chocolatey"),
  b("scoop", "Scoop", false, true, false, "verified by Scoop"),
  b("pip", "Python pip", true, true, false, "verified by pip"),
  b("npm", "Node.js npm (global)", true, true, false, "verified by npm"),
  b("cargo", "Rust cargo", true, true, false, "verified by cargo"),
  { ...b("asus-armoury", "ASUS Armoury Crate", false, true, false, "verified by ASUS Armoury Crate"), unused: true },
  { ...b("vscode-extension", "VS Code extensions", false, true, false, "verified by VS Code"), unused: true },
];

function b(
  kind: string,
  name: string,
  available: boolean,
  enabled: boolean,
  opt_in: boolean,
  verification: string,
): BackendDto {
  return {
    kind,
    name,
    available,
    unused: false,
    enabled,
    opt_in,
    verification,
    verification_detail: `${verification}.`,
    attended: ["windows-drivers", "nvidia-gpu", "windows-feature-update"].includes(kind),
    developer: ["pip", "npm", "cargo"].includes(kind),
  };
}

const scan: ScanResult = {
  actionable: [
    { backend: "direct", id: "user:vscode", name: "Visual Studio Code", installed: "1.140.0", available: "1.142.0", size_bytes: null, released: weeksAgo(2 / 7), first_seen: null, exploited: [] },
    { backend: "direct", id: "user:telegram-desktop", name: "Telegram Desktop", installed: "7.2.4", available: "7.3.1", size_bytes: 59 * MB },
    { backend: "direct", id: "user:localsend", name: "LocalSend", installed: "1.17.0", available: "1.18.2", size_bytes: 18 * MB, released: null, first_seen: weeksAgo(5 / 7), exploited: [] },
    { backend: "direct", id: "user:notepad-plus-plus", name: "Notepad++", installed: "8.8.8", available: "8.9.9.1", size_bytes: 7 * MB, released: weeksAgo(9), first_seen: null, exploited: [{ cve: "CVE-2025-15556", source: "https://notepad-plus-plus.org/news/hijacked-incident-info-update/" }] },
    { backend: "pip", id: "requests", name: "requests", installed: "2.32.3", available: "2.33.1", size_bytes: null },
    { backend: "npm", id: "typescript", name: "typescript", installed: "6.0.3", available: "7.0.2", size_bytes: null },
  ],
  skipped: [
    { backend: "nvidia-gpu", id: "geforce-driver", name: "GeForce Game Ready Driver for NVIDIA Example Card", reason: "requires administrator privileges", said: NEEDS_ADMIN, installed: "616.92", available: "617.42" },
    { backend: "direct", id: "machine:git", name: "Git for Windows", reason: "requires administrator privileges", said: NEEDS_ADMIN, installed: "2.56.0", available: "2.56.0.2" },
    { backend: "direct", id: "machine:notepad-plus-plus", name: "Notepad++", reason: "requires administrator privileges", said: NEEDS_ADMIN, installed: "8.9.7", available: "8.9.8.1" },
    { backend: "windows-update", id: "kb5101650", name: "2026-10 Cumulative Update for Windows 11 Version 25H2 (KB5101650)", reason: "requires administrator privileges", said: NEEDS_ADMIN, installed: "0", available: "1" },
    { backend: "windows-defender-update", id: "kb2267602", name: "Security Intelligence Update for Microsoft Defender Antivirus (KB2267602)", reason: "requires administrator privileges", said: NEEDS_ADMIN, installed: "0", available: "1" },
  ],
  total: 12,
  failed_backends: [],
};

if (WARN) {
  backends.push(b("dell-firmware", "Dell firmware", true, true, false, "verified by Dell"));
  scan.skipped = scan.skipped.filter((s) => s.backend !== "nvidia-gpu");
  scan.actionable.push(
    { backend: "nvidia-gpu", id: "geforce-driver", name: "GeForce Game Ready Driver for NVIDIA Example Card", installed: "616.92", available: "617.42", size_bytes: 890 * MB },
    { backend: "windows-drivers", id: "realtek-audio", name: "Realtek Audio Driver", installed: "6.0.9990.1", available: "6.0.9998.1", size_bytes: 64 * MB },
    { backend: "windows-drivers", id: "intel-wifi", name: "Intel Wi-Fi Driver", installed: "24.0.1.2", available: "24.10.0.4", size_bytes: 41 * MB },
    { backend: "dell-firmware", id: "bios", name: "Dell System BIOS", installed: "1.14.0", available: "1.16.2", size_bytes: 22 * MB },
  );
}

/** Why a driver update is refused in the `?warn` demo. */
const REFUSED: Record<string, Said> = {
  "geforce-driver": says("driverBackup.noSpace", "{name} was not installed: saving the current driver needs 2970 MB, and only 1229 MB are free", { name: "GeForce Game Ready Driver for NVIDIA Example Card", needed: Math.round(2.9 * GB), free: Math.round(1.2 * GB) }),
  "intel-wifi": says("driverBackup.deviceUnknown", "{name} was not installed: the device it is for was not found, so its current driver could not be saved", { name: "Intel Wi-Fi Driver" }),
};

const config: Config = {
  policy: { stable_only: true, require_known_versions: true, minimum_age: 3, exclude: [], holds: [] },
  disabled_backends: [],
  enabled_backends: [],
  profiles: [{ name: "Work tools", packages: ["vscode", "git", "nodejs"] }],
  restore_point: true,
  scan_interval_hours: 24,
  proxy_url: null,
  notifications: true,
  max_retries: 2,
  backend_timeout_secs: 120,
};

const DOWNLOADS = says("cleanup.part.downloads", "Downloaded packages. They are fetched again when needed.");
const IN_USE = says("cleanup.part.inUse", "Shown only: projects use these files directly.");

function part(id: string, name: string, bytes: number, over: Partial<CleanupPartDto>): CleanupPartDto {
  const said = over.said ?? says("cleanup.part.cache", "Cached content only; sign-ins and settings stay. It loads slower once.");
  return {
    id,
    name,
    bytes: Math.round(bytes),
    file_count: Math.round(bytes / 100_000),
    running: false,
    automatic: false,
    report_only: false,
    consequence: said.en,
    ...over,
    said,
  };
}

const cleanup: CleanupItemDto[] = [
  c("temp-files", "Temporary files", "Files applications left behind. A program still using one keeps it.", 3.4 * GB, 18_420, "regenerated", true),
  c("thumbnail-cache", "Thumbnail and icon caches", "Explorer rebuilds these on demand; folders browse slower once.", 92 * MB, 31, "regenerated", true),
  c("recent-items", "Recently opened files list", "Clears the recently-opened list in Explorer and file dialogs. The files themselves are not touched; pinned items stay.", 48_000, 74, "discardable", false),
  c("recycle-bin", "Recycle Bin", "Permanently deletes everything currently in the bin or trash.", 880 * MB, 212, "loses-capability", false),
  c("error-reports", "Windows error reports", "Queued crash reports that were never sent.", 41 * MB, 12, "discardable", false),
  c("crash-dumps", "Crash dumps", "Memory dumps from past crashes. Delete only if nobody is still diagnosing one.", 0, 0, "discardable", false),
  c("windows-update-cache", "Windows Update downloads", "Already-installed update payloads. Windows re-downloads if it needs them again.", 1.2 * GB, 640, "regenerated", true),
  c("delivery-optimization", "Delivery Optimization cache", "Peer-to-peer update cache. Rebuilds itself; other machines on the network may re-download from Microsoft instead.", 310 * MB, 44, "regenerated", true),
  {
    ...c("browser-cache", "Browser caches", "Cached page assets only, never cookies, logins or saved passwords. Sites load slower once.", 1520 * MB, 14_830, "regenerated", false),
    kept_bytes: 876 * MB,
    note: "Google Chrome, Microsoft Edge, Mozilla Firefox. A browser that is running is skipped.",
    said: [says("cleanup.note.browsers", "{names}. A browser that is running is skipped.", { names: "Google Chrome, Microsoft Edge, Mozilla Firefox" })],
    parts: [
      part("chrome", "Google Chrome", 876 * MB, { running: true }),
      part("edge", "Microsoft Edge", 1430 * MB, { automatic: true }),
      part("firefox", "Mozilla Firefox", 90 * MB, {}),
    ],
  },
  {
    ...c("app-caches", "Application caches", "Caches every application keeps for itself. Apps rebuild them, so each is slower the next time it starts.", 640 * MB, 5_120, "regenerated", false),
    parts: [
      part("discord", "Discord", 640 * MB, { automatic: true }),
      part("npm", "npm", 2.1 * GB, { said: DOWNLOADS }),
      part("nuget-packages", "NuGet packages", 3.8 * GB, { report_only: true, said: IN_USE }),
    ],
  },
  c("shader-cache", "GPU shader caches", "Compiled shaders for games and apps. They are rebuilt on demand, so games may stutter briefly the first time they run afterwards.", 12.6 * GB, 832, "regenerated", false),
  { ...c("component-store", "Superseded Windows components", "Superseded component versions. Windows updates installed before this point can no longer be uninstalled.", 0, 0, "loses-capability", false), note: "Size is only known once Windows analyses the component store, which takes several minutes.", said: [says("cleanup.note.componentStore", "Size is only known once Windows analyses the component store.")] },
  { ...c("previous-windows", "Previous Windows installation", "Removes the ability to roll back to the previous Windows version, permanently.", 0, 0, "loses-capability", false), report_only: true, said: [says("cleanup.note.previousWindows", "Reported only. Remove them with Settings, System, Storage, Temporary files.")] },
];

function c(
  id: string,
  label: string,
  consequence: string,
  bytes: number,
  file_count: number,
  reversibility: CleanupItemDto["reversibility"],
  selected_by_default: boolean,
): CleanupItemDto {
  return {
    id,
    label,
    consequence,
    bytes: Math.round(bytes),
    file_count,
    kept_bytes: 0,
    unreadable: 0,
    note: null,
    error: null,
    reversibility,
    selected_by_default,
    report_only: false,
    needs_confirmation: reversibility === "loses-capability",
  };
}

const components: ComponentStatus[] = [
  { id: "vc-redist-x64", name: "Visual C++ Redistributable (x64)", installed: "14.51.36247.0", latest: null, state: "installed", installable: true, note: "Installing fetches Microsoft's latest v14 runtime; it never replaces a newer one.", said: says("component.vcredist", "Installing fetches Microsoft's latest v14 runtime; it never replaces a newer one.") },
  { id: "vc-redist-x86", name: "Visual C++ Redistributable (x86)", installed: null, latest: null, state: "missing", installable: true, note: "Installing fetches Microsoft's latest v14 runtime; it never replaces a newer one.", said: says("component.vcredist", "Installing fetches Microsoft's latest v14 runtime; it never replaces a newer one.") },
  { id: "directx-legacy", name: "DirectX End-User Runtime (legacy D3DX, XInput 1.3)", installed: "June 2010", latest: "June 2010", state: "installed", installable: true, note: "Only older games need these libraries. Windows' own DirectX is not changed.", said: says("component.directx", "Only older games need these libraries. Windows' own DirectX is not changed.") },
  { id: "dotnet-windowsdesktop-8.0", name: ".NET Desktop Runtime 8.0", installed: "8.0.29", latest: "8.0.32", state: "outdated", installable: true, note: "Patches stay within .NET 8.0; Odysync never changes the major version.", said: says("component.dotnet", "Patches stay within .NET 8.0; Odysync never changes the major version.", { line: "8.0" }) },
  { id: "dotnet-runtime-6.0", name: ".NET Runtime 6.0", installed: "6.0.36", latest: "6.0.36", state: "out-of-support", installable: false, note: "Microsoft no longer fixes security issues in .NET 6.0. Apps that need it keep working; consider asking their developers about a newer version.", said: says("component.dotnetEol", "Microsoft no longer fixes security issues in .NET 6.0. Apps that need it keep working; consider asking their developers about a newer version.", { line: "6.0" }) },
];

const devices: DeviceProblem[] = [
  { name: "Unknown USB Device (Device Descriptor Request Failed)", class: "USB", deviceId: "USB\\VID_0000&PID_0002\\5&2A3F", code: 43, meaning: "Windows stopped the device because it reported a problem.", meaningSaid: says("device.stopped", "Windows stopped the device because it reported a problem."), suggestion: "For USB devices: try another port or cable. Otherwise update or reinstall the driver.", suggestionSaid: says("device.stopped.try", "For USB devices: try another port or cable. Otherwise update or reinstall the driver.") },
];

const driverBackups: DriverBackupDto[] = [
  { id: "2026-10-14T18-20-02Z", created_at: at("2026-10-14T18:20:02Z"), reason: "before installing Realtek Audio Driver", said: says("driverBackup.before", "before installing {name}", { name: "Realtek Audio Driver" }), automatic: true, package_count: 2, size_bytes: 64 * MB, complete: true },
  { id: "2026-10-12T19-04-11Z", created_at: at("2026-10-12T19:04:11Z"), reason: "taken from the Odysync app", package_count: 214, size_bytes: Math.round(4.6 * GB), complete: true },
];

const restoredDriver: DriverRestoreDto = {
  restored: ["oem12.inf"],
  already_current: ["oem31.inf"],
  failed: [],
  kept: [],
  unused: [],
  after_restart: [],
  reboot_required: false,
};

const keptDriver = (device: string, version: string, removable: string | null) => ({
  said: says("driverBackup.kept", "{device} still uses the other driver (version {version}); the saved one is back in the driver store", { device, version }),
  removable,
});

const NO_RECEIPT = { confirmed_version: null, receipt: null, taken_back: null };
const history: HistoryEntryDto[] = [
  { timestamp: at("2026-10-14T18:21:03Z"), package: "Visual Studio Code", backend: "direct", from_version: "1.139.1", to_version: "1.140.0", status: "updated", detail: "", id: "direct:user:vscode", confirmed_version: "1.140.0", taken_back: null, receipt: { url: "https://vscode.download.prss.microsoft.com/dbazure/download/stable/1f0a/VSCodeUserSetup-x64-1.140.0.exe", sha256: "7c1d9f0e5b2a48c6d3e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d", signer: "CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US" } },
  { timestamp: at("2026-10-12T19:06:44Z"), package: "Realtek Audio Driver", backend: "windows-drivers", from_version: "6.0.9990.1", to_version: "6.0.9998.1", status: "updated", detail: "", id: "windows-drivers:realtek", ...NO_RECEIPT },
  { timestamp: at("2026-10-12T19:05:02Z"), package: "2026-10 Cumulative Update (KB5101650)", backend: "windows-update", from_version: "0", to_version: "1", status: "updated", detail: "", id: "windows-update:KB5101650", ...NO_RECEIPT },
  { timestamp: at("2026-10-09T08:40:19Z"), package: "Node.js", backend: "direct", from_version: "24.17.0", to_version: "24.18.0", status: "updated", detail: "", id: "direct:machine:nodejs", confirmed_version: "24.18.0", taken_back: at("2026-10-10T07:15:00Z"), receipt: { url: "https://nodejs.org/dist/v24.18.0/node-v24.18.0-x64.msi", sha256: "0b9e8d7c6f5a4b3c2d1e0f9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d3e2f1a0b9c", signer: null } },
  { timestamp: at("2026-10-07T21:12:55Z"), package: "Telegram Desktop", backend: "direct", from_version: "7.2.3", to_version: "7.2.4", status: "failed", detail: "Telegram Desktop is running (Telegram.exe); close it and try again", id: "direct:user:telegram-desktop", ...NO_RECEIPT },
];

const hardware: HardwareInfoDto = {
  os: "Windows 11 Pro 25H2 (build 26200)",
  machine: "Example Board",
  cpu: "Example 16-Core Processor",
  cpu_threads: 32,
  memory_bytes: 64 * GB,
  gpus: [
    { name: "NVIDIA Example Card", vendor: "NVIDIA", driver_version: "32.0.16.1692" },
    { name: "AMD Example Graphics", vendor: "Advanced Micro Devices, Inc.", driver_version: "32.0.21042.62" },
  ],
  disks: [
    { mount: "C:", label: "System", filesystem: "NTFS", size_bytes: Math.round(1863 * GB), free_bytes: Math.round(612 * GB) },
    { mount: "D:", label: "Games", filesystem: "NTFS", size_bytes: Math.round(3726 * GB), free_bytes: Math.round(1410 * GB) },
  ],
};

const installed: InstalledPackageDto[] = [
  { backend: "direct", id: "user:vscode", name: "Visual Studio Code", version: "1.140.0" },
  { backend: "direct", id: "machine:git", name: "Git for Windows", version: "2.56.0" },
  { backend: "direct", id: "machine:github-cli", name: "GitHub CLI", version: "2.102.0" },
  { backend: "direct", id: "machine:nodejs", name: "Node.js", version: "24.22.0" },
  { backend: "direct", id: "machine:notepad-plus-plus", name: "Notepad++", version: "8.9.7" },
  { backend: "direct", id: "user:telegram-desktop", name: "Telegram Desktop", version: "7.2.4" },
  { backend: "pip", id: "requests", name: "requests", version: "2.32.3" },
  { backend: "npm", id: "typescript", name: "typescript", version: "6.0.3" },
];

const program = (
  name: string,
  version: string | null,
  publisher: string | null,
  size: number | null,
  installed_on: string | null,
  known: string | null = null,
  can_uninstall = true,
): InstalledProgramDto => ({
  key: name, name, version, publisher, size_bytes: size === null ? null : Math.round(size * MB), installed_on, can_uninstall, package: known,
});

/** `?programs=1000` shows the list with as many entries, 0 with none. */
const PROGRAMS = new URLSearchParams(window.location.search).get("programs");
let programs: InstalledProgramDto[] = [
  program("Visual Studio Code", "1.140.0", "Microsoft Corporation", 412, "2026-09-18", "direct:user:vscode"),
  program("Git for Windows", "2.56.0", "The Git Development Community", 338, "2026-08-02", "direct:machine:git"),
  program("GitHub CLI", "2.102.0", "GitHub, Inc.", 61, "2026-08-02", "direct:machine:github-cli"),
  program("Node.js", "24.22.0", "Node.js Foundation", 104, "2026-07-11", "direct:machine:nodejs"),
  program("Notepad++", "8.9.7", "Notepad++ Team", 17, null, "direct:machine:notepad-plus-plus"),
  program("Telegram Desktop", "7.2.4", "Telegram FZ-LLC", 187, "2026-10-01", "direct:user:telegram-desktop"),
  program("Adobe Photoshop 2026", "27.1.0", "Adobe Inc.", 4710, "2026-03-29"),
  program("Epson Scan 2", "6.7.61", "Seiko Epson Corporation", null, "2024-11-05"),
  { ...program("Example Game", null, "Example Studio", 8200, "2026-11-14"), updater: "steam", page: "https://example.com" },
  { ...program("Example Chat", "1.0.9", "Example Inc.", 140, "2026-10-02"), updater: "itself" },
  program("Old Photo Album", null, null, null, null),
  program("Microsoft Edge", "150.0.4012.62", "Microsoft Corporation", null, "2026-10-10", null, false),
];
if (PROGRAMS !== null) {
  const seed = programs;
  programs = Array.from({ length: Number(PROGRAMS) || 0 }, (_, i) => {
    const p = seed[i % seed.length];
    return i < seed.length ? p : { ...p, key: `${p.key}-${i}`, name: `${p.name} ${i}`, package: null };
  });
}

/** Every way an uninstaller can end, by name; anything else is gone. */
function uninstall(key: string): UninstallResult {
  switch (key) {
    case "Adobe Photoshop 2026":
      return { outcome: "still_there", detail: null };
    case "Epson Scan 2":
      return { outcome: "cancelled", detail: null };
    case "Old Photo Album":
      return { outcome: "failed", detail: says("uninstall.notStarted", "The uninstaller could not be started: {detail}", { detail: "C:\\Program Files (x86)\\Old Photo Album\\unins000.exe" }) };
    default:
      programs = programs.filter((p) => p.key !== key);
      return { outcome: "gone", detail: null };
  }
}

/** The first time the uninstaller is left open; at the second look it is done. */
const lookedAgain = new Set<string>();

/** Notepad++ leaves something of every kind, the others nothing. */
function findLeftovers(key: string): LeftoverReport {
  const program = programs.find((p) => p.key === key);
  if (program && !lookedAgain.has(key)) {
    lookedAgain.add(key);
    return {
      name: "", folders: [],
      problem: says("leftover.stillThere", "{name} is still in the list of programs, so nothing was searched.", { name: program.name }),
    };
  }
  const folder = (id: number, path: string, kind: Leftover["kind"], mb: number, files: number, over: Partial<Leftover> = {}): Leftover => ({
    id, path, kind, bytes: mb * MB, files, changed: at("2026-09-30T10:00:00Z"), cautions: [], stays: null, ...over,
  });
  return {
    name: key,
    problem: null,
    folders: key !== "Notepad++" ? [] : [
      folder(1, "C:\\Users\\demo\\AppData\\Roaming\\Notepad++", "data", 38, 214, {
        changed: at("2026-10-15T18:00:00Z"),
        cautions: [
          says("leftover.caution.own", "May contain your own files, such as saved games or documents."),
          says("leftover.caution.recent", "Something in it was changed today."),
        ],
      }),
      folder(2, "C:\\Program Files\\Notepad++", "program", 12, 31, {
        stays: says("leftover.stays.admin", "Only administrators can remove this folder. Start Odysync as administrator for it."),
      }),
      folder(3, "C:\\Users\\demo\\AppData\\Local\\Notepad++", "data", 4, 9),
    ].concat(new URLSearchParams(window.location.search).has("wallet") ? [
      folder(4, "C:\\Users\\demo\\Documents\\Notepad++", "data", 1, 3, {
        cautions: [says("leftover.caution.wallet", "May contain a digital wallet or keys. Without them, what they give access to is lost.")],
      }),
    ] : []),
  };
}

// ── New programs ─────────────────────────────────────────────────────────────

const choice = (id: string, name: string, over: Partial<InstallChoice> = {}): InstallChoice => ({
  id, name, homepage: `https://${id}.example`, installed: null, for_everyone: false, blocked: null, ...over,
});
let choices: InstallChoice[] = [
  choice("example-browser", "Example Browser", { for_everyone: true }),
  choice("example-editor", "Example Editor", { installed: "4.1.0" }),
  choice("example-mail", "Example Mail"),
  choice("example-paint", "Example Paint"),
  choice("example-player", "Example Player", { for_everyone: true }),
  choice("example-vault", "Example Vault", {
    blocked: says("install.noProof", "Nobody has checked yet how {name} behaves on a computer without it. Odysync only updates it.", { name: "Example Vault" }),
  }),
];

const planInstalls = (ids: string[]): InstallPlan[] =>
  ids.flatMap((id) => choices.filter((c) => c.id === id)).map(({ id, name, for_everyone }, i) => {
    const blocked = id === "example-paint"
      ? says("install.notForThisComputer", "The publisher of {name} offers no installer for this computer.", { name })
      : null;
    return { id, name, for_everyone, version: blocked ? null : `${i + 3}.2.1`, size_bytes: blocked || i === 1 ? null : (64 + i * 40) * MB, blocked };
  });

async function installPrograms(items: { id: string; version: string }[]) {
  for (const [i, { id }] of items.entries()) {
    const name = choices.find((c) => c.id === id)?.name ?? id;
    for (const phase of ["downloading", "installing"]) {
      emitLocal("apply-progress", { current: i + 1, total: items.length, package: name, phase, percent: null, downloaded: null, size: null });
      await wait(500);
    }
  }
  const name = (id: string) => choices.find((c) => c.id === id)?.name ?? id;
  const entries = items.map(({ id }) => ({ id, name: name(id), status: "updated", detail: "" }));
  for (const { id, version } of items) {
    history.unshift({
      ...history[0], timestamp: new Date().toISOString(), package: name(id), backend: "direct", from_version: "", to_version: version,
      status: "updated", detail: "", id: `direct:user:${id}`, confirmed_version: version, receipt: null, taken_back: null,
    });
  }
  choices = choices.map((c) => ({ ...c, installed: items.find((i) => i.id === c.id)?.version ?? c.installed }));
  emitLocal("apply-finished", null);
  return { updated: entries.length, failed: 0, skipped: 0, reboot_required: false, exit_code: 0, entries };
}

// ── Files in use ─────────────────────────────────────────────────────────────

const blocker = (number: number, name: string, over: Partial<Blocker> = {}): Blocker => ({
  number, name, exe: `C:\\Program Files\\${name}\\${name.replaceAll(" ", "")}.exe`, kind: "program",
  processes: 1, files: [], file_count: 1, can_close: true, why: null, ...over,
});
let blockers: Blocker[] = [];
let blockingStopped = false;

function whoBlocks(path: string): BlockingFound {
  const folder = !/\.\w+$/.test(path);
  return { path, folder, checked: folder ? 1840 : 1, unchecked: folder ? 3 : 0, complete: !blockingStopped, programs: blockers };
}

/** The writer closes, the player asks about something and stays. */
function closeBlockers(numbers: number[]) {
  const results = blockers.filter((b) => numbers.includes(b.number)).map((b) => {
    const closed = b.name !== "Example Player" && !blockingStopped;
    const why = says("blocked.staysOpen", "{name} stayed open, perhaps because of unsaved work.", { name: b.name });
    return { number: b.number, name: b.name, closed, why: closed ? null : why };
  });
  const gone = new Set(results.filter((r) => r.closed).map((r) => r.number));
  // Every search numbers anew.
  blockers = blockers.filter((b) => !gone.has(b.number)).map((b) => ({ ...b, number: b.number + 10 }));
  return results;
}

// ── Windows apps ─────────────────────────────────────────────────────────────

const windowsApp = (name: string, publisher: string | null, version: string, installed_on: string | null, from_store = true): WindowsApp => ({
  key: `app:${name}`, name, publisher, version, installed_on, from_store,
});
let windowsApps: WindowsApp[] = [
  windowsApp("Example Chess", "Example Games", "4.2.0.0", "2026-08-19"),
  windowsApp("Example Notes", "Example Software", "11.2609.1.0", "2026-09-22"),
  windowsApp("Example Remote Control", null, "2.0.7.0", null, false),
  windowsApp("Weather", "Microsoft Corporation", "4.54.63029.0", "2026-10-02"),
];

/** The chess cannot be removed, and the remote control stays; the others go. */
function removeWindowsApp(key: string): UninstallResult {
  if (key === "app:Example Chess") {
    return { outcome: "failed", detail: says("app.notRemoved", "Windows did not remove the app: {detail}", { detail: "0x80073CFA" }) };
  }
  if (key === "app:Example Remote Control") return { outcome: "still_there", detail: null };
  windowsApps = windowsApps.filter((a) => a.key !== key);
  return { outcome: "gone", detail: null };
}

// ── Privacy ──────────────────────────────────────────────────────────────────

/** `?warn` runs as administrator, where two can be switched. `?home` is Windows Home. */
const HOME = new URLSearchParams(window.location.search).has("home");
const protectedNow = new Set<PrivacySwitch["id"]>(["tailored_experiences"]);
const PRIVACY_CHANGES: Record<PrivacySwitch["id"], Said> = {
  advertising_id: says("change.privacyAdvertising", "Privacy: advertising ID switched off"),
  tailored_experiences: says("change.privacyExperiences", "Privacy: tailored experiences switched off"),
  diagnostic_data: says("change.privacyDiagnostics", "Privacy: only required diagnostic data"),
};

function privacy(): PrivacyReport {
  const why = (id: PrivacySwitch["id"]) =>
    HOME
      ? says("privacy.home", "Microsoft does not list this for Windows Home. Use the settings of Windows.")
      : !WARN
        ? says("privacy.needsAdmin", "This needs administrator rights.")
        : id === "tailored_experiences"
          ? says("privacy.setElsewhere", "This was already set, but not by Odysync, so it stays.")
          : null;
  return {
    supported: true,
    switches: (["advertising_id", "tailored_experiences", "diagnostic_data"] as const).map((id) => ({
      id, on: protectedNow.has(id), can_switch: why(id) === null, needs_admin: !WARN && !HOME, why: why(id),
    })),
  };
}

function setPrivacy(id: PrivacySwitch["id"], on: boolean) {
  const said = PRIVACY_CHANGES[id];
  if (on) {
    protectedNow.add(id);
    changes.unshift({ id: `privacy-${id}-${changes.length}`, at: new Date().toISOString(), title: said.en, said, undoable: true, undone: false, changed_since: false });
  } else {
    protectedNow.delete(id);
    for (const c of changes) if (c.said.id === said.id) Object.assign(c, { undoable: false, undone: true });
  }
}

// ── Open programs ────────────────────────────────────────────────────────────

/** With `?open` these are open when their update is due. */
const open = new Set(
  new URLSearchParams(window.location.search).has("open")
    ? ["direct:user:vscode", "direct:user:telegram-desktop", "direct:user:localsend"]
    : [],
);
let waitingUpdates: WaitingUpdate[] = [];
const updateOf = (id: string) => {
  const update = scan.actionable.find((u) => `${u.backend}:${u.id}` === id);
  if (!update) throw says("openProgram.unknownUpdate", "This update is no longer known. Check for updates again.");
  return update;
};

/** VS Code asks about unsaved work the first time; LocalSend has no window. */
function openProgram(id: string): OpenProgram {
  const { name } = updateOf(id);
  const windowless = id === "direct:user:localsend";
  const running = open.has(id);
  return {
    id, name, running,
    can_close: running && !windowless,
    can_wait: running,
    restarts: id === "direct:user:telegram-desktop",
    why: running && windowless
      ? says("openProgram.noWindow", "{name} has no window Odysync could ask to close. Close it yourself.", { name })
      : null,
  };
}

let unsaved = true;
async function closeAndUpdate(id: string): Promise<OpenProgramResult> {
  if (applyRunning) throw "apply-running";
  const { name } = updateOf(id);
  const end = (outcome: OpenProgramResult["outcome"], said: Said | null = null): OpenProgramResult => ({
    id, name, outcome, said, reboot_required: false, restarted: false,
  });
  const phase = (now: OpenProgramPhase["phase"]) => emitLocal("open-program-phase", { id, phase: now });
  if (open.has(id)) {
    applyRunning = true;
    applyCancelled = false;
    phase("closing");
    for (let i = 0; i < 12 && !applyCancelled; i++) await wait(100);
    applyRunning = false;
    const asks = id === "direct:user:vscode" && unsaved;
    if (asks || applyCancelled) {
      if (!applyCancelled) unsaved = false;
      return end("stays_open", says("openProgram.staysOpen", "{name} stayed open, perhaps because of unsaved work. Nothing was installed.", { name }));
    }
    open.delete(id);
  }
  phase("updating");
  await runApply({ updates: [updateOf(id)], dry_run: false, restore_point: false });
  if (!applied.has(id)) return end("skipped", says("reason.cancelled", "cancelled"));
  const again = id === "direct:user:telegram-desktop";
  if (again) phase("restarting");
  return { ...end("updated"), restarted: again };
}

/** In the demo everybody closes their programs after eight seconds. */
function waitAndUpdate(id: string): WaitingUpdate[] {
  const u = updateOf(id);
  if (!waitingUpdates.some((w) => w.id === id)) {
    waitingUpdates = [...waitingUpdates, { id, name: u.name, from: u.installed ?? "", to: u.available, since: new Date().toISOString() }];
    setTimeout(() => {
      if (!waitingUpdates.some((w) => w.id === id)) return;
      open.delete(id);
      waitingUpdates = waitingUpdates.filter((w) => w.id !== id);
      emitLocal("waiting-updates", waitingUpdates);
      void closeAndUpdate(id).then((r) => emitLocal("waiting-update-done", r));
    }, 8000);
  }
  return waitingUpdates;
}

const PROTECTS = says("startup.caution.protection", "Belongs to a virus scanner. Turned off, it may no longer warn you.");
const DEVICE = says("startup.caution.device", "Belongs to a device. Turned off, its extra keys or settings may stop working.");

const startup: StartupProgramDto[] = [
  st("Discord", "\"C:\\Users\\demo\\AppData\\Local\\Discord\\Update.exe\" --processStart Discord.exe", "Discord Inc.", [4300, 210, 412]),
  st("Logi Options+", "\"C:\\Program Files\\LogiOptionsPlus\\logioptionsplus_agent.exe\"", "Logitech", [1900, 96, 148], { needs_admin: true, location: "HKLM\\Run", caution: DEVICE }),
  st("Odysync", "\"C:\\Program Files\\Odysync\\odysync-gui.exe\" --minimized", "SenseiIssei", [310, 24, 38]),
  st("OneDrive", "\"C:\\Program Files\\Microsoft OneDrive\\OneDrive.exe\" /background", "Microsoft Corporation", [2600, 131, 186]),
  st("SecurityHealth", "C:\\Windows\\System32\\SecurityHealthSystray.exe", "Microsoft Corporation", [90, 6, 9], { label: "Windows Security", needs_admin: true, location: "HKLM\\Run", caution: PROTECTS }),
  st("Spotify.lnk", "C:\\Users\\demo\\AppData\\Roaming\\Spotify\\Spotify.exe", "Spotify AB", null, { label: "Spotify", source: "folder", location: "Startup folder" }),
  st("Steam", "\"C:\\Program Files (x86)\\Steam\\steam.exe\" -silent", "Valve Corp.", null, { enabled: false }),
];

/** `cost` is processor time in milliseconds, then read and used memory in MB. */
function st(
  name: string,
  command: string,
  publisher: string,
  cost: [number, number, number] | null,
  over: Partial<StartupProgramDto> = {},
): StartupProgramDto {
  return {
    name,
    command,
    location: "HKCU\\Run",
    enabled: true,
    source: "run",
    needs_admin: false,
    publisher,
    measured: cost && {
      cpu_ms: cost[0],
      read_bytes: cost[1] * MB,
      private_bytes: cost[2] * MB,
      samples: 5,
    },
    caution: null,
    ...over,
  };
}

const wasSwitched = (id: string, name: string, enable: boolean, time: string): ChangeDto => {
  const said = enable
    ? says("change.startupOn", "{name} starts when you sign in", { name })
    : says("change.startupOff", "{name} no longer starts when you sign in", { name });
  return { id, at: time, title: said.en, said, undoable: true, undone: false, changed_since: false };
};
const changes: ChangeDto[] = [
  wasSwitched("2", "Steam", false, at("2026-10-14T18:02:00Z")),
  { ...wasSwitched("1", "OneDrive", false, at("2026-10-09T09:12:00Z")), undoable: false, changed_since: true },
];

/** Switch a program and write it down; what was written before is outdated. */
function toggleStartup(name: string, enable: boolean) {
  switched.set(name, enable);
  const label = startup.find((p) => p.name === name)?.label ?? name;
  for (const c of changes) {
    if (c.undoable && c.said.args.name === label) Object.assign(c, { undoable: false, changed_since: true });
  }
  changes.unshift(wasSwitched(String(changes.length + 1), label, enable, new Date().toISOString()));
}

function undo(id: string) {
  const change = changes.find((c) => c.id === id);
  if (!change) throw `there is no change ${id}`;
  Object.assign(change, { undoable: false, changed_since: false, undone: true });
  for (const [key, said] of Object.entries(PRIVACY_CHANGES)) {
    if (said.id === change.said.id) protectedNow.delete(key as PrivacySwitch["id"]);
  }
  const program = startup.find((p) => (p.label ?? p.name) === change.said.args.name);
  if (program) switched.set(program.name, change.said.id === "change.startupOff");
}

/** Take leftovers away and write each down, like the real one. `?warn` refuses the first. */
function removeOrphans(ids: number[]) {
  return ids.map((id, i) => {
    const shortcut = orphans.shortcuts.find((s) => s.id === id);
    const name = (shortcut ?? orphans.programs.find((p) => p.id === id))?.name;
    if (name === undefined || (WARN && i === 0))
      return {
        id,
        stays: says("orphan.stays", "This is no longer the way the search found it, so it stays. Search again."),
      };
    const said = shortcut
      ? says("change.shortcutRemoved", "{name}: broken shortcut removed", { name })
      : says("change.entryRemoved", "{name}: leftover entry in the list of programs removed", { name });
    changes.unshift({
      id: String(changes.length + 1),
      at: new Date().toISOString(),
      title: said.en,
      said,
      undoable: true,
      undone: false,
      changed_since: false,
    });
    return { id, stays: null };
  });
}

const security: ScanReport = {
  scannedAt: at("2026-10-15T20:14:02Z"),
  sections: [
    { name: "Microsoft Defender", ok: true, error: null, durationMs: 840 },
    { name: "Persistence", ok: true, error: null, durationMs: 2210 },
    { name: "Network", ok: true, error: null, durationMs: 610 },
    { name: "Posture", ok: true, error: null, durationMs: 390 },
  ],
  findings: [
    { id: "posture.smb1", severity: "medium", category: "posture", title: "SMBv1 client is enabled", detail: "SMBv1 is obsolete and was the vector for WannaCry. Nothing on a modern network needs it.", evidence: ["Get-WindowsOptionalFeature SMB1Protocol-Client: Enabled"], remediation: { kind: "manual", instructions: "Turn Windows features on or off → uncheck SMB 1.0/CIFS File Sharing Support." } },
    { id: "posture.uac-dimming", severity: "low", category: "posture", title: "UAC prompts do not use the secure desktop", detail: "Other programs can draw over an elevation prompt while it is shown.", evidence: ["PromptOnSecureDesktop = 0"], remediation: null },
  ],
};

const programFile = says(
  "trash.refused.program",
  "The file belongs to a program. Free the space in that program.",
);
const largeFiles: LargeFileReport = {
  scanned: 861_591,
  truncated: false,
  can_trash: true,
  files: [
    { id: null, path: "C:\\Users\\demo\\AppData\\Local\\Docker\\wsl\\disk\\docker_data.vhdx", bytes: Math.round(32.6 * GB), modified: null, stays: programFile },
    { id: 1, path: "C:\\Users\\demo\\Videos\\Captures\\Recording 2026-09-30.mp4", bytes: Math.round(6.2 * GB), modified: "2026-09-30T19:12:00Z", stays: null },
    { id: 2, path: "C:\\Users\\demo\\Downloads\\ubuntu-26.04-desktop-amd64.iso", bytes: Math.round(5.8 * GB), modified: "2026-05-02T08:30:00Z", stays: null },
    { id: null, path: "C:\\Users\\demo\\AppData\\Local\\pip\\cache\\http-v2\\d\\3\\c\\e\\5\\d3ce5426f3.body", bytes: Math.round(2.9 * GB), modified: null, stays: programFile },
  ],
};

const installers: InstallerReport = {
  folder: "C:\\Users\\demo\\Downloads",
  older_than_days: 30,
  total_bytes: 503 * MB,
  truncated: false,
  can_trash: true,
  files: [
    { id: 51, path: "C:\\Users\\demo\\Downloads\\ExampleOffice-Setup.exe", bytes: 412 * MB, modified: "2026-04-11T10:00:00Z", stays: null },
    { id: 52, path: "C:\\Users\\demo\\Downloads\\example-player-3.1.msi", bytes: 59 * MB, modified: "2026-07-02T10:00:00Z", stays: null },
    { id: 53, path: "C:\\Users\\demo\\Downloads\\ExampleMailInstaller.exe", bytes: 32 * MB, modified: "2026-08-16T10:00:00Z", stays: null },
  ],
};

/** `?full` has a drive of every kind. */
const fullDrives: FullDrive[] = new URLSearchParams(window.location.search).has("full")
  ? [
      { path: "C:\\", system: true, level: "critical", free_bytes: Math.round(3.8 * GB), total_bytes: 476 * GB },
      { path: "D:\\", system: false, level: "low", free_bytes: 17 * GB, total_bytes: 1863 * GB },
    ]
  : [];
if (fullDrives.length > 0) autoReports[0].full_drives = fullDrives;

/** `?warn` adds enough of them to scroll through. */
const manyDuplicates: DuplicateReport["groups"] = Array.from({ length: WARN ? 300 : 0 }, (_, i) => ({
  bytes: (400 - i) * 1024 * 1024,
  files: [0, 1].map((copy) => ({
    id: 100 + i * 2 + copy,
    path: `C:\\Users\\demo\\${copy ? "Desktop\\Backup" : "Pictures"}\\Clip ${i + 1}.mp4`,
    modified: "2026-03-14T10:00:00Z",
  })),
}));

/** Counts up with every stop, so that what is under way sees it. */
let filesStopped = 0;

const duplicateFiles: DuplicateReport = {
  scanned: 4_212,
  truncated: false,
  can_trash: true,
  spare_bytes: Math.round(7.4 * GB),
  groups: [
    {
      bytes: Math.round(5.8 * GB),
      files: [
        { id: 11, path: "C:\\Users\\demo\\Downloads\\ubuntu-26.04-desktop-amd64.iso", modified: "2026-05-02T08:30:00Z" },
        { id: 12, path: "C:\\Users\\demo\\Documents\\Images\\ubuntu-26.04-desktop-amd64.iso", modified: "2026-05-04T17:05:00Z" },
      ],
    },
    {
      bytes: Math.round(0.8 * GB),
      files: [
        { id: 13, path: "C:\\Users\\demo\\Pictures\\2025\\Summer.mp4", modified: "2025-08-11T10:00:00Z" },
        { id: 14, path: "C:\\Users\\demo\\Desktop\\Summer.mp4", modified: "2025-08-19T10:00:00Z" },
        { id: 15, path: "C:\\Users\\demo\\Downloads\\Summer (1).mp4", modified: "2025-09-01T10:00:00Z" },
      ],
    },
  ],
};

const orphans: OrphansDto = {
  shortcuts_seen: 184,
  programs_seen: 212,
  shortcuts: [
    { id: 20, name: "Notes", path: "C:\\Users\\demo\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Notes.lnk", target: "C:\\Users\\demo\\AppData\\Local\\Programs\\Notes\\notes.exe", needs_admin: false },
    { id: 21, name: "Old Racer", path: "C:\\Users\\demo\\Desktop\\Old Racer.lnk", target: "C:\\Games\\Old Racer\\racer.exe", needs_admin: false },
    { id: 22, name: "Uninstall Old Racer", path: "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Old Racer\\Uninstall Old Racer.lnk", target: "C:\\Games\\Old Racer\\uninstall.exe", needs_admin: true },
  ],
  programs: [
    { id: 23, name: "Old Racer", version: "1.4", publisher: "Demo Games", folder: "C:\\Games\\Old Racer", needs_admin: false },
  ],
};

/** A scan that takes a moment and reports every source, like the real one. */
/** `?slow` takes its time, to look at the page while it checks. */
const SCAN_MS = new URLSearchParams(window.location.search).has("slow") ? 20_000 : 500;

/** A folder of the demo: its size in GB, and what lies in it. */
function dir(path: string, name: string, gb: number, inside: Folder[] = [], own = inside.length ? 0 : gb): Folder {
  return {
    path, name, bytes: Math.round(gb * GB), own_bytes: Math.round(own * GB),
    files: Math.round(gb * 1900), folders: inside,
  };
}
const SPACE = dir("C:\\", "C:\\", 1204, [
  dir("C:\\Users", "Users", 612, [
    dir("C:\\Users\\demo", "demo", 610, [
      dir("C:\\Users\\demo\\Videos", "Videos", 288, [], 288),
      dir("C:\\Users\\demo\\AppData", "AppData", 174, [
        dir("C:\\Users\\demo\\AppData\\Local", "Local", 151, [], 3),
        dir("C:\\Users\\demo\\AppData\\Roaming", "Roaming", 23, [], 0.4),
      ]),
      dir("C:\\Users\\demo\\Documents", "Documents", 61, [], 12),
      dir("C:\\Users\\demo\\Downloads", "Downloads", 44, [], 41),
    ], 1.2),
    dir("C:\\Users\\Public", "Public", 0.8),
  ]),
  dir("C:\\Program Files", "Program Files", 318, [
    dir("C:\\Program Files\\Epic Games", "Epic Games", 203, [], 0),
    dir("C:\\Program Files\\Adobe", "Adobe", 38, [], 0),
  ]),
  dir("C:\\Windows", "Windows", 41, [dir("C:\\Windows\\WinSxS", "WinSxS", 14, [], 0)], 0.6),
  dir("C:\\ProgramData", "ProgramData", 27, [], 0),
], 52);
const folderAt = (path: string, from: Folder = SPACE): Folder | null =>
  from.path === path ? from : from.folders.reduce<Folder | null>((f, x) => f ?? folderAt(path, x), null);

let foldersRun = 0;
async function runFolders(path: string): Promise<FolderReport> {
  const run = ++foldersRun;
  const found = folderAt(path) ?? dir(path, path, 40, [dir(`${path}\\Archive`, "Archive", 30)], 4);
  // Asked for a folder of its own, everything in it is large enough to be listed.
  const root = found.folders.length > 0 ? found : {
    ...found,
    folders: ["Data", "Cache", "Backup"].map((name, i) =>
      dir(`${path}\\${name}`, name, ((found.bytes - found.own_bytes) / GB) * [0.6, 0.3, 0.1][i])),
  };
  for (let part = 1; part <= 8 && run === foldersRun; part++) {
    await wait(SCAN_MS / 8);
    emitLocal("folders-progress", { files: Math.round((root.files * part) / 8), bytes: (root.bytes * part) / 8 });
  }
  return {
    root, used_bytes: path === SPACE.path ? Math.round(1251 * GB) : null,
    unreadable: path === SPACE.path ? 12 : 0, truncated: run !== foldersRun, problem: null,
  };
}

const service = (name: string, publisher: string | null, program: string, mb: number | null, more: Partial<BackgroundItem> = {}): BackgroundItem => ({
  kind: "service", name, path: name, when: "boot", program, publisher, running: mb !== null,
  memory_bytes: mb === null ? null : mb * MB, ...more,
});
const background: BackgroundReport = {
  items: [
    service("Docker Desktop Service", "Docker Inc", "C:\\Program Files\\Docker\\Docker\\com.docker.service", 46),
    service("NVIDIA Display Container LS", "NVIDIA Corporation", "C:\\Windows\\System32\\DriverStore\\FileRepository\\nv_dispi.inf_amd64\\Display.NvContainer\\NVDisplay.Container.exe", 38),
    service("Steam Client Service", "Valve Corporation", "C:\\Program Files (x86)\\Common Files\\Steam\\steamservice.exe", 9, { when: "delayed" }),
    service("GoogleUpdaterTaskUser", "Google LLC", "C:\\Users\\demo\\AppData\\Local\\Google\\GoogleUpdater\\updater.exe", null, { kind: "task", when: "sign_in", path: "\\GoogleUser\\GoogleUpdaterTaskUser" }),
    service("Backup at sign-in", null, "D:\\Tools\\backup.cmd", null, { kind: "task", when: "sign_in", path: "\\Backup at sign-in" }),
  ],
  hidden: 71, supported: true, problem: null,
};

const WAY = {
  odysync: says("hardware.way.odysync", "Odysync looks for newer versions itself."),
  windows: says("hardware.way.windows", "Part of Windows. Updates come with Windows Update."),
  windowsUpdate: says("hardware.way.windowsUpdate", "Windows Update offers a driver if the manufacturer submits it there. The manufacturer may have a newer one."),
  firmware: says("hardware.way.firmware", "Only the manufacturer has firmware for this. Odysync shows the version but does not install firmware."),
  board: says("hardware.way.board", "A mainboard has no version of its own. Its firmware is listed separately."),
  none: says("hardware.way.none", "Odysync knows no official way to update this."),
};
const parts: HardwareReport = {
  items: [
    { id: "firmware", kind: "firmware", name: "Example Board", manufacturer: "ASUS", count: 1, version: "1.20", version_of: "firmware", driver_by: null, date: "2026-08-14", update: { way: "maker", source: null, url: "https://www.asus.com/support/download-center/", programs: [{ name: "Armoury Crate", package: "Asus.ArmouryCrate" }], said: WAY.firmware } },
    { id: "board", kind: "mainboard", name: "Example Board", manufacturer: "ASUS", count: 1, version: null, version_of: null, driver_by: null, date: null, update: { way: "none", source: null, url: "https://www.asus.com/support/download-center/", programs: [], said: WAY.board } },
    { id: "pci:10de:0001", kind: "graphics", name: "NVIDIA Example Card", manufacturer: "NVIDIA", count: 1, version: "616.92", version_of: "driver", driver_by: "NVIDIA", date: "2026-10-06", update: { way: "odysync", source: "nvidia-gpu", url: "https://www.nvidia.com/drivers", programs: [], said: WAY.odysync } },
    { id: "pci:1002:0002", kind: "graphics", name: "AMD Example Graphics", manufacturer: "AMD", count: 1, version: "32.0.21042.62", version_of: "driver", driver_by: "AMD", date: "2026-07-22", update: { way: "windows_update", source: null, url: "https://www.amd.com/en/support/download/drivers.html", programs: [], said: WAY.windowsUpdate } },
    { id: "pci:1022:0006", kind: "chipset", name: "AMD USB 3.2 eXtensible Host Controller", manufacturer: "AMD", count: 3, version: "10.0.26100.1", version_of: "driver", driver_by: "Microsoft", date: null, update: { way: "system", source: null, url: null, programs: [], said: WAY.windows } },
    { id: "pci:14c3:0003", kind: "network", name: "Example Wi-Fi 7 Adapter", manufacturer: "MediaTek", count: 1, version: "5.5.0.3548", version_of: "driver", driver_by: "MediaTek", date: "2026-05-19", update: { way: "windows_update", source: null, url: "https://www.asus.com/support/download-center/", programs: [], said: WAY.windowsUpdate } },
    { id: "hda:10ec:0004", kind: "sound", name: "Example USB Audio", manufacturer: "Realtek", count: 1, version: "6.0.9998.1", version_of: "driver", driver_by: "Realtek", date: "2026-09-02", update: { way: "windows_update", source: null, url: null, programs: [], said: WAY.windowsUpdate } },
    { id: "drive:example", kind: "drive", name: "Example SSD 2TB", manufacturer: "Samsung", count: 2, version: "1.0.4", version_of: "firmware", driver_by: null, date: null, update: { way: "maker", source: null, url: "https://semiconductor.samsung.com/consumer-storage/support/tools/", programs: [], said: WAY.firmware } },
    { id: "drive:noname", kind: "drive", name: "USB Flash Disk", manufacturer: null, count: 1, version: null, version_of: "firmware", driver_by: null, date: null, update: { way: "none", source: null, url: null, programs: [], said: WAY.none } },
    { id: "usb:046d:0005", kind: "usb", name: "Example Mouse Receiver", manufacturer: "Logitech", count: 1, version: "10.0.26100.1", version_of: "driver", driver_by: "Microsoft", date: null, update: { way: "system", source: null, url: "https://support.logi.com", programs: [{ name: "Logi Options+", package: "Logitech.OptionsPlus" }, { name: "Logitech G HUB", package: "Logitech.GHUB" }], said: WAY.windows } },
    { id: "usb:1234:5678", kind: "usb", name: "USB Keyboard", manufacturer: null, count: 2, version: "10.0.26100.1", version_of: "driver", driver_by: "Microsoft", date: null, update: { way: "system", source: null, url: null, programs: [], said: WAY.windows } },
  ],
  notes: [],
};

const optionalDrivers: OptionalDriver[] = [
  {
    id: "opt-1", name: "Logitech - Mouse - 2023.4.12.0", provider: "Logitech", version: "2023.4.12.0", date: "2023-04-12", nature: "driver",
    devices: [{ name: "Example Mouse Receiver", connected: true, version: "10.0.26100.1", date: "2024-03-30" }],
    older: true, installable: true, said: says("optionalDrivers.ready", "Windows installs this driver only if you choose it. Odysync saves the current driver first."),
  },
  {
    id: "opt-2", name: "Brother - Printer - 1.9.0.0", provider: "Brother", version: "1.9.0.0", date: "2025-11-03", nature: "driver",
    devices: [], older: null, installable: false, said: says("optionalDrivers.noDevice", "The device for this driver was not found. Its current driver could not be saved, so Odysync does not install this one."),
  },
  {
    id: "opt-3", name: "ASUS - Firmware - 1.21", provider: "ASUS", version: "1.21", date: "2026-11-20", nature: "firmware",
    devices: [{ name: "System Firmware", connected: true, version: "1.20", date: "2026-08-14" }],
    older: false, installable: false, said: says("optionalDrivers.firmware", "This is firmware. Odysync shows it but does not install it. You find it in the settings of Windows Update."),
  },
];

const bootTimes: StartTimes = {
  supported: true,
  starts: [
    { at: at("2026-10-14T07:20:41Z"), kind: "fast", windows_ms: null, sign_in_ms: 1950, startup_ms: 27390 },
    { at: at("2026-10-12T10:54:50Z"), kind: "full", windows_ms: 19240, sign_in_ms: 1780, startup_ms: 18040 },
    { at: at("2026-10-05T19:52:06Z"), kind: "full", windows_ms: 20002, sign_in_ms: null, startup_ms: null },
  ],
  full: { starts: 19, windows_ms: 20927, sign_in_ms: 2083, startup_ms: 20363 },
  fast: { starts: 11, windows_ms: null, sign_in_ms: 1950, startup_ms: 25943 },
  unreadable: null,
};

const inDays = (days: number) => new Date(Date.now() + days * 24 * 3600_000).toISOString();
let kept: KeptVersion[] = [
  { id: "direct:user:vscode", name: "Visual Studio Code", from: "1.139.1", to: "1.140.0", kept_at: inDays(-2), until: inDays(5), bytes: 412 * MB, can: true, why: null },
  { id: "direct:user:localsend", name: "LocalSend", from: "1.16.1", to: "1.17.0", kept_at: inDays(-6), until: inDays(1), bytes: 64 * MB, can: false, why: says("undo.changed", "{name} has changed since the update, so it cannot be taken back.", { name: "LocalSend" }) },
];
const keptNow = (): KeptVersions => ({
  entries: kept, bytes: kept.reduce((sum, k) => sum + k.bytes, 0), limit_bytes: 2 * GB, days: 7,
});

async function runScan(): Promise<ScanResult> {
  const sources = backends.filter((s) => s.available && s.enabled);
  const total = sources.length;
  const failed: ScanResult["failed_backends"] = [];
  const answered = new Set<string>();
  const report = (s: BackendDto, state: ScanProgressEvent["state"], found: number) => {
    const event: ScanProgressEvent = {
      backend: s.kind,
      name: s.name,
      state,
      found,
      done: answered.size,
      total,
    };
    emitLocal("scan-progress", event);
  };
  const left = scan.actionable.filter(
    (u) => !applied.has(`${u.backend}:${u.id}`) && !holds.has(`${u.backend}:${u.id}`),
  );

  scanCancelled = false;
  for (const s of sources) report(s, "started", 0);
  for (const s of sources) {
    await wait(SCAN_MS / total);
    if (scanCancelled) break;
    answered.add(s.kind);
    const of = (u: { backend: string }) => u.backend === s.kind;
    report(s, "done", left.filter(of).length);
    const answer: SourceAnswer = {
      backend: s.kind, name: s.name, origin: "checked", checked_at: Date.now(),
      actionable: left.filter(of), skipped: scan.skipped.filter(of), error: null,
    };
    emitLocal("scan-source", answer);
  }
  for (const s of sources) {
    if (!answered.has(s.kind)) failed.push({ backend: s.kind, error: "cancelled" });
  }

  const actionable = left.filter((u) => answered.has(u.backend));
  const held = scan.actionable
    .filter((u) => answered.has(u.backend) && holds.has(`${u.backend}:${u.id}`))
    .map((u) => ({ ...u, reason: "held by policy", said: says("reason.held", "held by policy") }));
  const skipped = [...held, ...scan.skipped.filter((s) => answered.has(s.backend))];
  return { actionable, skipped, total: actionable.length + skipped.length, failed_backends: failed, exploited_checked: "2026-12-23" };
}

async function runApply(request: ApplyRequest | undefined): Promise<ApplyResultDto> {
  if (applyRunning) throw "apply-running";
  const updates = request?.updates ?? [];
  applyRunning = true;
  applyCancelled = false;
  const entries: ApplyResultDto["entries"] = [];
  // Half of the bar is the downloads, as far as there are any.
  let downloaded = request?.dry_run ? updates.length : 0;
  const progress = (name: string, phase: string, bytes?: number, total_bytes?: number | null) =>
    emitLocal("apply-progress", {
      package: name,
      current: entries.length,
      total: updates.length,
      phase,
      percent:
        phase === "done" ? 100 : Math.round(((downloaded + entries.length) / (2 * updates.length)) * 100),
      bytes: bytes ?? null,
      total_bytes: total_bytes ?? null,
    });
  try {
    for (const [i, u] of updates.entries()) {
      if (request?.dry_run || applyCancelled) break;
      // Not every server says how much there is to come.
      const size = (38 + 47 * i) * MB;
      for (let part = 0; part <= 8 && !applyCancelled; part++) {
        downloaded = i + part / 8;
        progress(u.name, "downloading", (size * part) / 8, i === 1 ? null : size);
        await wait(1600 / updates.length / 8);
      }
    }
    for (const u of updates) {
      if (applyCancelled) {
        entries.push({ name: u.name, status: "skipped", detail: "cancelled", said: says("reason.cancelled", "cancelled") });
        continue;
      }
      progress(u.name, "installing");
      await wait(1600 / updates.length);
      if (!request?.dry_run && Object.hasOwn(REFUSED, u.id)) {
        entries.push({ name: u.name, status: "failed", detail: REFUSED[u.id].en, said: REFUSED[u.id] });
        continue;
      }
      const id = `${u.backend}:${u.id}`;
      if (!request?.dry_run && open.has(id)) {
        const said = says("apply.running", "{name} is running; close it and try again", { name: u.name });
        entries.push({ id, name: u.name, status: "failed", detail: said.en, said });
        continue;
      }
      if (!request?.dry_run) applied.add(id);
      entries.push({ id, name: u.name, status: "updated", detail: "" });
    }
    progress("", "done");
  } finally {
    applyRunning = false;
  }
  if (!request?.dry_run) emitLocal("apply-finished", null);
  const skipped = entries.filter((e) => e.status === "skipped").length;
  const failed = entries.filter((e) => e.status === "failed").length;
  return {
    updated: entries.length - skipped - failed,
    failed,
    skipped,
    reboot_required: false,
    exit_code: 0,
    entries,
  };
}

/** Answer one command the way the Rust side would. */
export async function demoInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  await wait(120);
  const answer = (value: unknown) => value as T;

  switch (command) {
    case "get_system_info":
      return answer({ os: "Windows", platform: "windows", elevated: WARN, version: "3.8.1", config_error: null });
    case "scan":
      return answer(await runScan());
    case "cancel_scan":
      scanCancelled = true;
      return answer(undefined);
    case "list_backends":
    case "refresh_backends":
      return answer(backends);
    case "get_config":
      return answer({
        ...config,
        policy: {
          ...config.policy,
          holds: [...holds].map((p) => ({ package: p, pin: null, note: null })),
        },
      });
    case "hold": {
      const request = args?.request as HoldRequest;
      holds.add(`${request.backend}:${request.id}`);
      return answer(undefined);
    }
    case "unhold": {
      const request = args?.request as HoldRequest;
      holds.delete(request.backend ? `${request.backend}:${request.id}` : request.id);
      return answer(undefined);
    }
    case "quit_app":
      if (applyRunning && !args?.force) throw "apply-running";
      return answer(undefined);
    case "restart_as_admin":
      if (applyRunning) throw "apply-running";
      throw "Restarting as administrator is not available in the browser demo.";
    case "save_config":
    case "set_language":
    case "report_frontend_error":
    case "create_profile":
    case "delete_profile":
    case "enable_autostart":
    case "disable_autostart":
    case "clear_update_history":
    case "reveal_path":
      return answer(undefined);
    case "open_paypal":
      window.open("https://paypal.me/DevMercySF", "_blank", "noopener");
      return answer(undefined);
    case "open_kofi":
      window.open("https://ko-fi.com/senseiissei", "_blank", "noopener");
      return answer(undefined);
    case "apply":
      return answer(await runApply(args?.request as ApplyRequest | undefined));
    case "cancel_apply":
      applyCancelled = true;
      return answer(undefined);
    case "get_update_history":
      return answer(history);
    case "get_hardware_info":
      return answer(hardware);
    case "list_installed_packages":
      return answer(PROGRAMS === "0" ? [] : installed);
    case "installed_details":
      return answer(programs);
    case "uninstall_program":
      await wait(1500);
      return answer(uninstall((args as { key: string }).key));
    case "find_leftovers":
      await wait(500);
      return answer(findLeftovers((args as { key: string }).key));
    case "trash_leftovers": {
      const found = findLeftovers("Notepad++").folders;
      return answer(
        (args as { ids: number[] }).ids.map((id) => ({
          id,
          bytes: found.find((f) => f.id === id)?.bytes ?? 0,
          stays: WARN ? says("leftover.stays.changed", "This folder is no longer what the search found, so it stays. Search again.") : null,
        })),
      );
    }
    case "installable_programs":
      return answer(choices);
    case "plan_installs":
      await wait(700);
      return answer(planInstalls((args as { ids: string[] }).ids));
    case "install_programs":
      return answer(await installPrograms((args as { items: { id: string; version: string }[] }).items));
    case "export_program_list": {
      const there = choices.filter((c) => c.installed !== null).map((c) => c.id);
      return answer({ file_name: "odysync-programs.json", text: JSON.stringify({ odysync_programs: 1, programs: there }), count: there.length });
    }
    case "read_program_list": {
      const refused = says("programList.notAList", "This file is not a list of programs from Odysync.");
      let listed: unknown;
      try {
        listed = (JSON.parse((args as { text: string }).text) as { programs?: unknown }).programs;
      } catch {
        throw refused;
      }
      if (!Array.isArray(listed)) throw refused;
      const ids = choices.map((c) => c.id).filter((id) => listed.includes(id));
      return answer({ ids, unknown: listed.length - ids.length });
    }
    case "blocking_pick":
      return answer(args?.folder ? "C:\\Users\\demo\\Documents\\Project" : "C:\\Users\\demo\\Documents\\Letter.docx");
    case "blocking_find": {
      const path = (args as { path: string }).path;
      blockingStopped = false;
      const file = (name: string) => `C:\\Users\\demo\\Documents\\Project\\${name}`;
      blockers = path.endsWith(".docx")
        ? [blocker(1, "Example Writer")]
        : [
            blocker(1, "Example Writer", { processes: 2, files: ["Plan.docx", "Budget.xlsx", "Notes.txt", "Old/Plan 1.docx", "Old/Plan 2.docx"].map((n) => file(n.replace("/", "\\"))), file_count: 9 }),
            blocker(2, "Example Player", { files: [file("Intro.mp4")] }),
            blocker(3, "Windows Explorer", { exe: "C:\\Windows\\explorer.exe", kind: "explorer", files: ["C:\\Users\\demo\\Documents\\Project"], can_close: false, why: says("blocked.explorer", "Windows Explorer uses it. Close its window, or choose another folder there.") }),
            blocker(4, "Example Sync", { kind: "service", files: [file("Plan.docx")], can_close: false, why: says("blocked.service", "{name} is a service. Odysync does not stop services.", { name: "Example Sync" }) }),
          ];
      for (let i = 0; i < 10 && !blockingStopped; i++) await wait(90);
      return answer(whoBlocks(path));
    }
    case "blocking_close": {
      const before = blockers.length > 1 ? "C:\\Users\\demo\\Documents\\Project" : "C:\\Users\\demo\\Documents\\Letter.docx";
      blockingStopped = false;
      for (let i = 0; i < 10 && !blockingStopped; i++) await wait(150);
      const results = closeBlockers((args as { numbers: number[] }).numbers);
      blockingStopped = false;
      return answer({ results, now: whoBlocks(before) });
    }
    case "blocking_cancel":
      blockingStopped = true;
      return answer(undefined);
    case "windows_apps":
      await wait(400);
      return answer(windowsApps);
    case "remove_windows_app":
      await wait(1200);
      return answer(removeWindowsApp((args as { key: string }).key));
    case "privacy_switches":
      return answer(privacy());
    case "set_privacy_switch": {
      const { id, on } = args as { id: PrivacySwitch["id"]; on: boolean };
      setPrivacy(id, on);
      return answer(privacy());
    }
    case "open_privacy_settings":
    case "open_program_page":
      return answer(undefined);
    case "open_program":
      return answer(openProgram((args as { id: string }).id));
    case "close_and_update":
      return answer(await closeAndUpdate((args as { id: string }).id));
    case "wait_and_update":
      return answer(waitAndUpdate((args as { id: string }).id));
    case "waiting_updates":
      return answer(waitingUpdates);
    case "stop_waiting":
      waitingUpdates = waitingUpdates.filter((w) => w.id !== (args as { id: string }).id);
      return answer(waitingUpdates);
    case "get_logs":
      return answer([
        { level: "INFO", message: "scan complete backend=direct count=6", timestamp: at("2026-10-15T20:12:44Z") },
        { level: "INFO", message: "installer signature verified app=vscode subject=CN=Microsoft Corporation", timestamp: at("2026-10-15T20:13:31Z") },
        { level: "WARN", message: "could not read the latest release app=obs-studio error=timeout", timestamp: at("2026-10-15T20:12:44Z") },
      ]);
    case "open_log_folder":
      return answer("C:\\Users\\demo\\AppData\\Roaming\\SenseiIssei\\Odysync\\data\\logs");
    case "list_profiles":
      return answer(config.profiles);
    case "get_offline_cache_status":
      return answer({ entry_count: 0, cache_size_bytes: 0 });
    case "list_offline_cache":
      return answer([]);
    case "list_startup_programs":
      return answer(startup.map((p) => ({ ...p, enabled: switched.get(p.name) ?? p.enabled })));
    case "toggle_startup_program":
      toggleStartup(String(args?.name), args?.enable === true);
      return answer(undefined);
    case "list_changes":
      return answer(changes.map((c) => ({ ...c })));
    case "undo_change":
      undo(String(args?.id));
      return answer(undefined);
    case "list_backups":
      return answer([
        { name: "Odysync: before applying 4 updates", created_at: at("2026-10-12T19:03:40Z"), sequence_number: 41, backup_type: "APPLICATION_INSTALL" },
      ]);
    case "is_system_protection_enabled":
      return answer(true);
    case "get_autostart":
      return answer({ enabled: true, minimized: true });
    case "security_scan":
      await wait(700);
      return answer(security);
    case "get_defender_status":
      return answer({
        real_time_protection: true,
        tamper_protection: true,
        antivirus_enabled: true,
        signature_age_days: 0,
        signature_version: "1.441.212.0",
        last_quick_scan: at("2026-10-15T07:02:11Z"),
        last_full_scan: at("2026-10-01T03:12:40Z"),
      });
    case "automation_status":
      return answer(automation);
    case "automation_set":
      automation = { ...automation, ...(args as Partial<AutomationStatus>) };
      return answer(automation);
    case "automation_pause":
      automation = { ...automation, paused_until: (args?.until as string | null) ?? null };
      return answer(automation);
    case "automation_reports":
      return answer(autoReports);
    case "automation_run_now":
      await wait(1500);
      return answer(autoReports[0]);
    case "check_schedule":
      return answer(schedules.has(String(args?.taskName ?? args?.task_name ?? "")));
    case "create_schedule": {
      const request = args?.request as { task_name: string | null } | undefined;
      const name = request?.task_name ?? "Odysync";
      schedules.add(name);
      return answer(name);
    }
    case "remove_schedule": {
      const name = String(args?.taskName ?? args?.task_name ?? "");
      return answer(schedules.delete(name));
    }
    case "device_health":
      await wait(300);
      return answer(health);
    case "cleanup_scan":
      await wait(400);
      return answer(
        cleanup.map((item) =>
          item.parts
            ? { ...item, parts: item.parts.filter((p) => !cleaned.has(p.id)) }
            : cleaned.has(item.id)
              ? { ...item, bytes: 0, file_count: 0 }
              : item,
        ),
      );
    case "cleanup_run": {
      const ids = (args?.categories as string[]) ?? [];
      const picked = (args?.parts as string[] | undefined) ?? [];
      await wait(900);
      const inUse = says("cleanup.skip.inUse", "{path}: in use or protected, left as it is ({detail})", {
        path: "C:\\Users\\demo\\AppData\\Local\\Temp\\setup.log",
        detail: "Access is denied.",
      });
      const results: CleanupResultDto[] = cleanup
        .filter((item) => ids.includes(item.id))
        .map((item) => {
          const parts = item.parts?.filter((p) => picked.includes(p.id));
          const gone = parts ?? [item];
          const stays = item.id === "temp-files" ? [inUse] : [];
          return {
            id: item.id,
            label: item.label,
            removed_bytes: gone.reduce((n, x) => n + x.bytes, 0),
            removed_files: gone.reduce((n, x) => n + x.file_count, 0),
            skipped: stays.map((x) => x.en),
            skipped_said: stays,
          };
        });
      for (const id of [...ids, ...picked]) cleaned.add(id);
      return answer(results);
    }
    case "hardware":
      return answer(parts);
    case "install_maker_program":
      await wait(1500);
      return answer("done" satisfies MakerSetup);
    case "open_installed_page":
    case "open_hardware_page":
      return answer(null);
    case "optional_drivers":
      await wait(1200);
      return answer({ items: optionalDrivers.filter((d) => !applied.has(d.id)), notes: [] } satisfies OptionalDriversDto);
    case "install_optional_driver": {
      const driver = optionalDrivers.find((d) => d.id === (args as { id: string }).id);
      if (!driver) throw says("optionalDrivers.gone", "Windows Update no longer offers this driver. Look for optional drivers again.");
      const done = await runApply({
        updates: [{ backend: "windows-drivers", id: driver.id, name: driver.name, installed: "", available: driver.version ?? "", size_bytes: null }],
        dry_run: false,
        restore_point: true,
      });
      if (done.updated > 0) applied.add(driver.id);
      return answer(done);
    }
    case "folder_places":
      return answer([
        { path: "C:\\", kind: "drive", total_bytes: 1863 * GB, free_bytes: 612 * GB },
        { path: "D:\\", kind: "drive", total_bytes: 3726 * GB, free_bytes: 1410 * GB },
        { path: "C:\\Users\\demo", kind: "home", total_bytes: null, free_bytes: null },
      ] satisfies FolderPlace[]);
    case "folder_sizes":
      return answer(await runFolders((args as { path: string }).path));
    case "stop_folder_sizes":
      foldersRun++;
      return answer(null);
    case "boot_times":
      return answer(bootTimes);
    case "background_items":
      return answer(background);
    case "undo_outlook":
      return answer(
        (args as { ids: string[] }).ids.map((id): UndoOutlookDto => {
          const can = id !== "direct:user:telegram-desktop";
          return { id, can, why: can ? null : says("undo.notTried", "Taking updates of {name} back has not been tried, so Odysync does not offer it.", { name: "Telegram Desktop" }) };
        }),
      );
    case "kept_versions":
      return answer(keptNow());
    case "undo_update":
    case "forget_kept_version": {
      const { id } = args as { id: string };
      const entry = kept.find((k) => k.id === id);
      if (!entry) throw says("undo.nothingKept", "The old version is no longer kept.");
      kept = kept.filter((k) => k !== entry);
      if (command === "forget_kept_version") return answer(keptNow());
      await wait(1200);
      const undone = history.find((h) => h.id === id && h.to_version === entry.to);
      if (undone) undone.taken_back = new Date().toISOString();
      emitLocal("apply-finished", null);
      return answer({ id, name: entry.name, from: entry.to, to: entry.from });
    }
    case "large_files":
      await wait(600);
      return answer(largeFiles);
    case "full_drives":
      return answer(fullDrives);
    case "old_installers": {
      const before = filesStopped;
      for (let i = 0; i < 6 && filesStopped === before; i++) await wait(150);
      return answer(filesStopped === before ? installers : { ...installers, truncated: true, files: installers.files.slice(0, 1) });
    }
    case "duplicate_files": {
      const total = 14 * GB;
      const before = filesStopped;
      for (const part of [0, 0.3, 0.7, 1]) {
        if (filesStopped !== before)
          return answer({
            ...duplicateFiles,
            truncated: true,
            groups: duplicateFiles.groups.slice(0, 1),
            spare_bytes: duplicateFiles.groups[0].bytes,
          });
        emitLocal("duplicates-progress", { done: part * total, total });
        await wait(400);
      }
      return answer({
        ...duplicateFiles,
        groups: [...duplicateFiles.groups, ...manyDuplicates],
        spare_bytes: manyDuplicates.reduce((sum, g) => sum + g.bytes, duplicateFiles.spare_bytes),
      });
    }
    case "stop_files":
      filesStopped++;
      return answer(null);
    case "find_orphans":
      await wait(500);
      return answer(orphans);
    case "remove_orphans": {
      await wait(300);
      return answer(removeOrphans((args as { ids: number[] }).ids));
    }
    case "trash_files": {
      const { ids } = args as { ids: number[] };
      const before = filesStopped;
      const sizes = new Map<number | null, number>([
        ...[...largeFiles.files, ...installers.files].map((f) => [f.id, f.bytes] as const),
        ...[...duplicateFiles.groups, ...manyDuplicates].flatMap((g) =>
          g.files.map((f) => [f.id, g.bytes] as const),
        ),
      ]);
      const moved = [];
      for (const [i, id] of ids.entries()) {
        await wait(500);
        const stays =
          filesStopped !== before
            ? says("trash.stopped", "Stopped before this file was moved.")
            : WARN && i === 0
              ? says("trash.refused.inUse", "A program is using the file, so it stays.")
              : null;
        moved.push({ id, bytes: sizes.get(id) ?? 0, stays });
      }
      return answer(moved);
    }
    case "run_maintenance":
      await wait(900);
      return answer({
        kind: "system_health",
        success: true,
        summary: "DISM: finished\nSFC: finished",
        said: ["DISM", "SFC"].map((tool) => says("maintenance.step.ok", "{tool}: finished", { tool })),
      });
    case "disk_optimization_plan":
      return answer([
        { drive: "C:", media_type: "SSD", operation: "Retrim" },
        { drive: "D:", media_type: "HDD", operation: "Defrag" },
        {
          drive: "E:",
          media_type: "Unspecified",
          operation: "None",
          said: says("disk.unknownType", "Windows does not say whether {drive} is an SSD or a hard disk, so it is left alone.", { drive: "E:" }),
        },
      ]);
    case "disk_optimization_schedule":
      if (WARN) {
        return answer({
          state: "warning",
          said: says("disk.schedule.late", "Windows is set to optimize the drives by itself, but has not done it for more than a month."),
          last_run: weeksAgo(7),
        });
      }
      return answer({
        state: "good",
        said: says("disk.schedule.on", "Windows optimizes the drives by itself, about once a week."),
        last_run: new Date(Date.now() - 2 * 24 * 3600_000).toISOString(),
      });
    case "components_status":
      return answer(components);
    case "component_install":
      return answer(`${String(args?.id)} installed`);
    case "device_problems":
      return answer(devices);
    case "driver_backups":
      return answer(driverBackups);
    case "driver_backup_restore":
      await wait(900);
      return answer(
        WARN
          ? {
              ...restoredDriver,
              restored: [],
              already_current: [],
              kept: [
                keptDriver("Realtek High Definition Audio", "6.0.9998.1", "oem60.inf"),
                keptDriver("Intel(R) Wi-Fi 7 BE200", "24.10.0.4", null),
              ],
              unused: ["oem44.inf"],
            }
          : restoredDriver,
      );
    case "driver_backup_remove_newer":
      await wait(900);
      if (args?.package !== "oem60.inf") {
        throw says("driverBackup.notRemoved", "{package} was not removed: the saved driver is not ready to take its place", { package: String(args?.package) });
      }
      return answer(restoredDriver);
    default:
      throw new Error(`"${command}" is not available in the browser demo`);
  }
}
