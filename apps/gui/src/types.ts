/**
 * Wire types shared with the Tauri command layer.
 *
 * These mirror the DTOs in `src-tauri/src/commands.rs` exactly. They are NOT
 * the core Rust types: `odysync_core::Config` serializes as kebab-case, so the
 * command layer exposes an explicit snake_case DTO instead. Keep both sides in
 * step — a mismatch here shows up as silently `undefined` fields, not an error.
 */

export interface UpdateDto {
  backend: string;
  id: string;
  name: string;
  installed: string;
  available: string;
  size_bytes: number | null;
}

export interface SkippedDto {
  backend: string;
  id: string;
  name: string;
  /** In English, for the log; `said` is what is shown. */
  reason: string;
  said?: Said;
  installed: string;
  available: string;
}

export interface BackendErrorDto {
  backend: string;
  error: string;
  said?: Said;
}

/** One source's step in a running scan, from the `scan-progress` event. */
export interface ScanProgressEvent {
  backend: string;
  name: string;
  state: "started" | "done" | "failed";
  /** Updates this source reported. */
  found: number;
  /** Sources finished so far, out of `total`. */
  done: number;
  total: number;
}

/** From the `apply-progress` event. */
export interface ApplyProgress {
  package: string;
  current: number;
  total: number;
  /** "downloading", then "installing", and "done" once at the end. */
  phase: string;
  /** 0 to 100 of the whole run, downloads included. */
  percent: number | null;
  /** Of the download that is running, `total_bytes` if the server says it. */
  bytes?: number | null;
  total_bytes?: number | null;
}

export interface ScanResult {
  actionable: UpdateDto[];
  skipped: SkippedDto[];
  total: number;
  failed_backends: BackendErrorDto[];
}

export interface BackendDto {
  kind: string;
  name: string;
  available: boolean;
  enabled: boolean;
  /** Off until switched on: winget and what depends on it, feature upgrades. */
  opt_in: boolean;
  /** e.g. "verified by Odysync", "verified by winget". */
  verification: string;
  verification_detail: string;
  /** Drivers, firmware, OS upgrades: never part of one-click or automatic care. */
  attended: boolean;
  /** pip, npm, cargo and other developer packages: updated on request only. */
  developer: boolean;
}

export interface SystemInfoDto {
  os: string;
  /** "windows" | "macos" | "linux" */
  platform: string;
  elevated: boolean;
  version: string;
  config_error: string | null;
}

/** Stable outcome discriminants emitted by the command layer. */
export type ApplyStatus =
  | "updated"
  | "did-not-converge"
  | "verification-failed"
  | "failed"
  | "skipped";

export interface ApplyEntryDto {
  /** The id of the update, `backend:id`. */
  id?: string;
  name: string;
  status: ApplyStatus;
  detail: string;
  /** `detail`, translatable; null for an update that was installed. */
  said?: Said | null;
}

export interface ApplyResultDto {
  updated: number;
  failed: number;
  skipped: number;
  reboot_required: boolean;
  exit_code: number;
  entries: ApplyEntryDto[];
}

export interface ApplyRequest {
  updates: UpdateDto[];
  dry_run: boolean;
  restore_point: boolean;
}

export interface HoldRequest {
  backend: string;
  id: string;
}

export interface ScheduleRequest {
  frequency: string;
  time: string;
  task_name: string | null;
  /** Run automatic care (updates plus the safe cleanup) instead of updates alone. */
  care?: boolean;
}

// ── Automatic care ──────────────────────────────────────────────────────────

export type AutomationFrequency = "daily" | "weekly";

/** Also the payload of the `automation-changed` event. */
export interface AutomationStatus {
  enabled: boolean;
  frequency: AutomationFrequency;
  /** "12:00", local time. */
  time: string;
  /**
   * Reports, pause and "care now" exist. False on macOS and Linux and in a
   * development build: then show only the switch, the time and how often.
   */
  quiet: boolean;
  /** RFC 3339, or null when it is not paused. */
  paused_until: string | null;
  last_run: string | null;
  /** What needs a look, such as an old schedule that could not be updated. */
  problems: Said[];
}

/** An id with its values, without a sentence: the report outlives a change of language. */
export interface Reason {
  id: string;
  args?: Record<string, unknown>;
}

export interface AutoReport {
  started: string;
  finished: string;
  /** "complete", or why the run ended early or did not begin. */
  end:
    | "complete"
    | "paused"
    | "battery"
    | "fullscreen"
    | "metered"
    | "user-returned"
    | "busy"
    | "offline"
    | "settings-unreadable";
  dry_run: boolean;
  updated: { name: string; from: string; to: string }[];
  /** Nothing went wrong, it is just not their turn. */
  waiting: { name: string; reason: Reason }[];
  failed: { name: string; reason: Reason }[];
  /** Sources that could not be asked. */
  unreachable: { name: string; reason: Reason }[];
  reclaimed_bytes: number;
  reboot_required: boolean;
}

// ── Hardware health ─────────────────────────────────────────────────────────

export type HealthState = "good" | "warning" | "bad" | "unknown";

export interface DiskHealthDto {
  name: string;
  kind: string;
  size_bytes: number;
  state: HealthState;
  summary: string;
  said?: Said;
  temperature_c: number | null;
  wear_percent: number | null;
  power_on_hours: number | null;
  /** Earlier readings, the latest last: one a week and one at every change. */
  history?: DiskReadingDto[];
  /** Set while the disk is worse off than it was before. */
  worse?: { since: string; said: Said } | null;
}

export interface DiskReadingDto {
  at: string;
  /** The disk's own verdict, whatever its wear and temperature. */
  reported: HealthState;
  /** Null when it was read without administrator rights. */
  wear_percent: number | null;
}

export interface BatteryHealthDto {
  state: HealthState;
  summary: string;
  said?: Said;
  capacity_percent: number | null;
  design_capacity: number | null;
  full_capacity: number | null;
  capacity_unit: string;
  cycle_count: number | null;
}

export interface HealthReportDto {
  disks: DiskHealthDto[];
  battery: BatteryHealthDto | null;
  notes: string[];
  notes_said?: Said[];
}

export interface Hold {
  package: string;
  pin: string | null;
  note: string | null;
}

export interface PolicyConfig {
  stable_only: boolean;
  require_known_versions: boolean;
  exclude: string[];
  /** Read-only: managed through the hold/unhold commands, never written back. */
  holds: Hold[];
}

export interface Config {
  policy: PolicyConfig;
  disabled_backends: string[];
  /** Opt-in backends the user has switched on. */
  enabled_backends: string[];
  /** Read-only: managed through the profile commands. */
  profiles: ProfileDto[];
  restore_point: boolean;
  scan_interval_hours: number;
  proxy_url: string | null;
  notifications: boolean;
  max_retries: number;
  backend_timeout_secs: number;
  /** The chosen language, null for the system's. Read-only: see saveLanguage. */
  language?: string | null;
}

export interface HistoryEntryDto {
  timestamp: string;
  package: string;
  backend: string;
  from_version: string;
  to_version: string;
  status: ApplyStatus;
  detail: string;
}

export interface GpuInfoDto {
  name: string;
  vendor: string;
  driver_version: string | null;
}

export interface DiskInfoDto {
  /** Drive letter or mount point. */
  mount: string;
  label: string | null;
  filesystem: string;
  size_bytes: number;
  free_bytes: number;
}

/** Mirrors `SystemReport` in `odysync_backends::system_info`. */
export interface HardwareInfoDto {
  os: string;
  machine: string | null;
  cpu: string;
  cpu_threads: number;
  memory_bytes: number;
  gpus: GpuInfoDto[];
  disks: DiskInfoDto[];
}

export interface InstalledPackageDto {
  backend: string;
  id: string;
  name: string;
  version: string;
}

/** A program from Windows' own list; what it does not say is null. */
export interface InstalledProgramDto {
  /** Only good for `uninstall_program`. */
  key: string;
  name: string;
  version?: string | null;
  publisher: string | null;
  size_bytes: number | null;
  /** YYYY-MM-DD */
  installed_on: string | null;
  can_uninstall: boolean;
  /** The package of an update source this is, `backend:id`; null for none. */
  package?: string | null;
}

export interface UninstallResult {
  outcome: "gone" | "still_there" | "cancelled" | "failed";
  /** Why it was not started; only with "failed". */
  detail: Said | string | null;
}

/** What can be done about a program that has to be closed for its update. */
export interface OpenProgram {
  id: string;
  name: string;
  /** False when it was closed meanwhile. */
  running: boolean;
  can_close: boolean;
  can_wait: boolean;
  /** Opens again by itself after the update. */
  restarts: boolean;
  /** Why it cannot be closed although it runs. */
  why: Said | null;
}

/** An update that is installed once its program is closed. */
export interface WaitingUpdate {
  id: string;
  name: string;
  from: string;
  to: string;
  since: string;
}

export interface OpenProgramResult {
  id: string;
  name: string;
  outcome: "updated" | "failed" | "skipped" | "stays_open";
  said: Said | null;
  reboot_required: boolean;
  /** The program runs again. */
  restarted: boolean;
}

export interface OpenProgramPhase {
  id: string;
  phase: "closing" | "updating" | "restarting";
}

export interface LogEntryDto {
  level: string;
  message: string;
  timestamp: string;
}

export interface ProfileDto {
  name: string;
  packages: string[];
}

export interface OfflineCacheStatusDto {
  entry_count: number;
  cache_size_bytes: number;
}

export interface OfflineManifestEntryDto {
  package_id: string;
  backend: string;
  version: string;
  filename: string;
  sha256: string;
  size_bytes: number;
  cached_at: string;
}

export interface StartupProgramDto {
  name: string;
  /** Display name when it differs from `name`. */
  label?: string | null;
  command: string;
  location: string;
  enabled: boolean;
  source: "run" | "run32" | "folder" | "xdg" | "launchd";
  /** Starts for every user: without administrator rights it is only shown. */
  needs_admin: boolean;
  /** The maker the program itself names. */
  publisher: string | null;
  /** Median over the last `samples` sign-ins; null while not measured yet. */
  measured: { cpu_ms: number; read_bytes: number; private_bytes: number; samples: number } | null;
  /** Why someone may want to keep it on. A hint, never a lock. */
  caution: Said | null;
}

/** Something Odysync changed and wrote down first, newest first. */
export interface ChangeDto {
  id: string;
  at: string;
  /** What was changed, in English; `said` is the same, translatable. */
  title: string;
  said: Said;
  undoable: boolean;
  undone: boolean;
  /** Changed again since by something else: `undoChange` then needs `anyway`. */
  changed_since: boolean;
}

export interface BackupDto {
  name: string;
  created_at: string;
  sequence_number: number;
  backup_type: string;
}

// ── Security ─────────────────────────────────────────────────────────────────

export type Severity = "critical" | "high" | "medium" | "low" | "info";

/**
 * Mirrors `Remediation` in `odysync_backends::security`, which is
 * `#[serde(tag = "kind", rename_all = "kebab-case")]`.
 *
 * Note the asymmetry: `rename_all` on an enum renames the *variants*, so the
 * tags are kebab-case while the fields inside each variant stay snake_case.
 * `security_wire_format_matches_the_frontend` in the command layer pins this.
 */
export type Remediation =
  | { kind: "remove-defender-threat"; threat_id: string }
  | { kind: "disable-run-key"; hive: string; name: string }
  | { kind: "disable-scheduled-task"; task_path: string }
  | { kind: "delete-file"; path: string }
  | { kind: "stop-and-disable-service"; name: string }
  | { kind: "reset-hosts-file" }
  | { kind: "manual"; instructions: string };

export interface SecurityFinding {
  id: string;
  severity: Severity;
  /** "malware" | "persistence" | "network" | "posture" | "integrity" | "account" */
  category: string;
  title: string;
  detail: string;
  evidence: string[];
  remediation: Remediation | null;
}

/** camelCase on the wire — see `SectionResult` in `security::mod`. */
export interface SectionResult {
  name: string;
  ok: boolean;
  error: string | null;
  durationMs: number;
}

/** camelCase on the wire — see `ScanReport` in `security::mod`. */
export interface ScanReport {
  findings: SecurityFinding[];
  scannedAt: string;
  sections: SectionResult[];
}

/** Live per-section progress from the `security-progress` event. */
export interface SectionProgress {
  name: string;
  /** "started" | "done" | "failed" */
  state: string;
  durationMs: number | null;
  findings: number | null;
}

/** `null` means Defender did not say, which is neither on nor off. */
export interface DefenderStatusDto {
  real_time_protection: boolean | null;
  tamper_protection: boolean | null;
  antivirus_enabled: boolean | null;
  signature_age_days: number | null;
  signature_version: string;
  last_quick_scan: string | null;
  last_full_scan: string | null;
}

export interface AutostartConfig {
  enabled: boolean;
  minimized: boolean;
}

/**
 * A sentence from the Rust side: look `rust.<id>` up, put `args` in, and show
 * `en` when there is no translation.
 */
export interface Said {
  id: string;
  args: Record<string, string | number>;
  en: string;
}

export interface MaintenanceResultDto {
  kind: string;
  /** False when the task ran and did not do its job; `said` has the reason. */
  success: boolean;
  /** `said` in English, line by line. */
  summary: string;
  /** Empty when the summary is what another tool printed. */
  said: Said[];
}

// ── Maintenance tools ───────────────────────────────────────────────────────

export type Reversibility = "regenerated" | "discardable" | "loses-capability";

/** One program's share of a cleanup category. */
export interface CleanupPartDto {
  id: string;
  name: string;
  bytes: number;
  file_count: number;
  /** Stays until its program is closed. */
  running: boolean;
  /** Automatic care may clear it right now. */
  automatic: boolean;
  /** Shown, never removed. */
  report_only: boolean;
  consequence: string;
  said: Said;
}

export interface CleanupItemDto {
  id: string;
  label: string;
  consequence: string;
  bytes: number;
  file_count: number;
  /** Found but left alone: too recent, or waiting for a restart. */
  kept_bytes: number;
  /** Folders that could not be read, so `bytes` is a lower bound. */
  unreadable: number;
  note: string | null;
  /** `note`, sentence by sentence and translatable. */
  said?: Said[];
  /** Its programs. `bytes` leaves out the ones that have to be picked. */
  parts?: CleanupPartDto[];
  error: string | null;
  reversibility: Reversibility;
  selected_by_default: boolean;
  report_only: boolean;
  needs_confirmation: boolean;
}

export interface CleanupResultDto {
  id: string;
  label: string;
  removed_bytes: number;
  removed_files: number;
  skipped: string[];
  skipped_said?: Said[];
}

export interface LargeFileDto {
  /** What to pick it by; null when it cannot be moved. */
  id: number | null;
  path: string;
  bytes: number;
  modified: string | null;
  /** Why it cannot be moved. */
  stays: Said | null;
}

export interface LargeFileReport {
  files: LargeFileDto[];
  scanned: number;
  truncated: boolean;
  /** Whether this system has a Recycle Bin Odysync can use. */
  can_trash: boolean;
}

/** The two lists files can be picked from. */
export type FileListName = "large" | "duplicates";

export interface DuplicateFileDto {
  id: number;
  path: string;
  modified: string | null;
}

export interface DuplicateGroupDto {
  /** The size of each copy. */
  bytes: number;
  /** Oldest first. */
  files: DuplicateFileDto[];
}

export interface DuplicateReport {
  /** What would free most first. */
  groups: DuplicateGroupDto[];
  /** Freed when one copy of each stays. */
  spare_bytes: number;
  scanned: number;
  /** It ended early or found more than it lists. */
  truncated: boolean;
  can_trash: boolean;
}

/** Bytes read so far, from the `duplicates-progress` event. */
export interface DuplicatesProgressEvent {
  done: number;
  total: number;
}

/** A shortcut whose target is surely gone. */
export interface BrokenShortcutDto {
  id: number;
  name: string;
  /** Where the shortcut is. */
  path: string;
  target: string;
  /** For all users: removing it needs administrator rights. */
  needs_admin: boolean;
}

/** An entry in the list of installed programs whose program is gone. */
export interface LeftoverEntryDto {
  id: number;
  name: string;
  version: string | null;
  publisher: string | null;
  /** Where the program was. */
  folder: string;
  needs_admin: boolean;
}

export interface OrphansDto {
  shortcuts: BrokenShortcutDto[];
  programs: LeftoverEntryDto[];
  /** How many were looked at. */
  shortcuts_seen: number;
  programs_seen: number;
}

/** What became of one that was picked. */
export interface RemovedOrphanDto {
  id: number;
  /** Why it is still there; null once it is gone. */
  stays: Said | null;
}

/** What became of one picked file. */
export interface MovedFileDto {
  id: number;
  bytes: number;
  /** Why it was left where it is; null once it is in the Recycle Bin. */
  stays: Said | null;
}

export type ComponentState = "missing" | "installed" | "outdated" | "out-of-support";

/** camelCase on the wire — see `ComponentStatus` in `odysync_backends::components`. */
export interface ComponentStatus {
  id: string;
  name: string;
  installed: string | null;
  latest: string | null;
  state: ComponentState;
  installable: boolean;
  note: string;
  said?: Said;
}

/** camelCase on the wire — see `DeviceProblem` in `odysync_backends::devices`. */
export interface DeviceProblem {
  name: string;
  class: string;
  deviceId: string;
  code: number;
  meaning: string;
  suggestion: string;
}

export interface DriverBackupDto {
  id: string;
  created_at: string;
  reason: string;
  /** `reason`, translatable, if Odysync gave it. */
  said?: Said | null;
  /** Made before a driver update, not by the user. */
  automatic?: boolean;
  package_count: number;
  size_bytes: number;
  complete: boolean;
  /** Why Odysync does not restore from it. */
  not_restorable?: Said | null;
}

/** What came of a restore, read from the devices afterwards. */
export interface DriverRestoreDto {
  /** A device uses it now and did not before. */
  restored: string[];
  already_current: string[];
  failed: string[];
  /** The saved driver is back, but the device stays with another one. */
  kept: KeptDriverDto[];
  /** Back as well, and no connected device uses it. */
  unused: string[];
  after_restart: string[];
  reboot_required: boolean;
}

export interface KeptDriverDto {
  said: Said;
  /** For `driverBackupRemoveNewer`; null when it cannot be removed. */
  removable: string | null;
}

export interface VolumeOptimization {
  drive: string;
  media_type: string;
  /** "Retrim", "Defrag", or "None" for a drive that is left alone. */
  operation: string;
  /** Why it is left alone. */
  said?: Said | null;
}

/** Whether Windows optimizes the drives by itself. */
export interface DriveScheduleDto {
  state: HealthState;
  said: Said;
  /** When it last started, whatever came of it. */
  last_run: string | null;
}

/**
 * One source's answer, from the `scan-source` event. They arrive while `scan`
 * is still running; its result stays the final word.
 *
 * - `preliminary`: from the last scan or the source's own store, to be shown
 *   as such. The real answer follows.
 * - `checked`: the current answer. An empty one means nothing was found.
 * - `failed`: the source could not be asked; `error` says why. This is not
 *   "nothing found": a preliminary answer stays on screen, marked as old.
 */
export interface SourceAnswer {
  backend: string;
  name: string;
  origin: "preliminary" | "checked" | "failed";
  /** Milliseconds since 1970, or null when the source does not say. */
  checked_at: number | null;
  actionable: UpdateDto[];
  skipped: SkippedDto[];
  error: string | null;
}
