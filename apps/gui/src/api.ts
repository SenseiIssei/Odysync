import { invoke } from "./bridge";
import type {
  AutomationFrequency,
  AutomationStatus,
  AutoReport,
  ChangeDto,
  HealthReportDto,
  ScanResult,
  BackendDto,
  SystemInfoDto,
  ApplyResultDto,
  ApplyRequest,
  HoldRequest,
  ScheduleRequest,
  Config,
  HistoryEntryDto,
  HardwareInfoDto,
  HardwareReport,
  MakerSetup,
  StartTimes,
  OptionalDriversDto,
  BackgroundReport,
  FolderPlace,
  FolderReport,
  KeptVersions,
  UndoOutlookDto,
  InstalledPackageDto,
  InstalledProgramDto,
  OpenProgram,
  OpenProgramResult,
  UninstallResult,
  WaitingUpdate,
  LogEntryDto,
  MaintenanceResultDto,
  PrivacyReport,
  PrivacySwitch,
  ProfileDto,
  OfflineCacheStatusDto,
  OfflineManifestEntryDto,
  StartupProgramDto,
  BackupDto,
  ScanReport,
  DefenderStatusDto,
  Remediation,
  AutostartConfig,
  CleanupItemDto,
  CleanupResultDto,
  LargeFileReport,
  LeftoverReport,
  DuplicateReport,
  FileListName,
  MovedFileDto,
  OrphansDto,
  RemovedOrphanDto,
  ComponentStatus,
  DeviceProblem,
  DriverBackupDto,
  DriverRestoreDto,
  VolumeOptimization,
  DriveScheduleDto,
  Said,
  WindowsApp,
  BlockingFound,
  ClosingResult,
  InstallChoice,
  InstallPlan,
  FullDrive,
  InstallerReport,
} from "./types";

/**
 * Look for updates. `fresh: false` lets sources that answered a moment ago, or
 * whose packages have not changed, answer from memory. Left out, a new
 * window's first scan does that and every later one asks every source.
 */
export async function scan(fresh?: boolean): Promise<ScanResult> {
  return invoke<ScanResult>("scan", { fresh });
}

/**
 * Stop the running scan. Sources that have not answered come back in
 * `failed_backends` with the error "cancelled".
 */
export async function cancelScan(): Promise<void> {
  return invoke<void>("cancel_scan");
}

/** Rejects with "apply-running" while another apply is still going. */
export async function apply(request: ApplyRequest): Promise<ApplyResultDto> {
  return invoke<ApplyResultDto>("apply", { request });
}

/**
 * Stop after the package that is being installed now. The rest come back with
 * the status "skipped".
 */
export async function cancelApply(): Promise<void> {
  return invoke<void>("cancel_apply");
}

export async function listBackends(): Promise<BackendDto[]> {
  return invoke<BackendDto[]>("list_backends");
}

/** Force a fresh availability probe; `listBackends` serves a cached result. */
export async function refreshBackends(): Promise<BackendDto[]> {
  return invoke<BackendDto[]>("refresh_backends");
}

export async function getConfig(): Promise<Config> {
  return invoke<Config>("get_config");
}

export async function saveConfig(config: Config): Promise<void> {
  return invoke<void>("save_config", { config });
}

/** Keep the choice of language where the Rust side sees it; null is the system's. */
export async function saveLanguage(language: string | null): Promise<void> {
  return invoke<void>("set_language", { language });
}

export async function hold(request: HoldRequest): Promise<void> {
  return invoke<void>("hold", { request });
}

export async function unhold(request: HoldRequest): Promise<void> {
  return invoke<void>("unhold", { request });
}

export async function runMaintenance(action: string): Promise<MaintenanceResultDto> {
  return invoke<MaintenanceResultDto>("run_maintenance", { action });
}

export async function createSchedule(request: ScheduleRequest): Promise<string> {
  return invoke<string>("create_schedule", { request });
}

export async function removeSchedule(taskName: string): Promise<boolean> {
  return invoke<boolean>("remove_schedule", { taskName });
}

export async function checkSchedule(taskName: string): Promise<boolean> {
  return invoke<boolean>("check_schedule", { taskName });
}

/* Automatic care. These reject with a `Said`, not with a string. */

export async function automationStatus(): Promise<AutomationStatus> {
  return invoke<AutomationStatus>("automation_status");
}

/** Time and frequency are kept while it is off. */
export async function automationSet(
  enabled: boolean,
  frequency: AutomationFrequency,
  time: string,
): Promise<AutomationStatus> {
  return invoke<AutomationStatus>("automation_set", { enabled, frequency, time });
}

/** `until` in RFC 3339 (`Date.toISOString()`), or null to go on. */
export async function automationPause(until: string | null): Promise<AutomationStatus> {
  return invoke<AutomationStatus>("automation_pause", { until });
}

/** The last ten runs, newest first. */
export async function automationReports(): Promise<AutoReport[]> {
  return invoke<AutoReport[]>("automation_reports");
}

/** Resolves when the run has ended, which can take minutes. */
export async function automationRunNow(): Promise<AutoReport> {
  return invoke<AutoReport>("automation_run_now");
}

export async function getSystemInfo(): Promise<SystemInfoDto> {
  return invoke<SystemInfoDto>("get_system_info");
}

/**
 * Record a frontend crash in odysync.log.
 *
 * Never throws: this runs from an error handler, and a failure here would
 * replace the real error with a misleading one.
 */
export async function reportFrontendError(
  context: string,
  message: string,
  stack?: string,
): Promise<void> {
  try {
    await invoke<void>("report_frontend_error", { context, message, stack: stack ?? null });
  } catch (e) {
    console.error("[odysync] could not report frontend error:", e);
  }
}

export async function getUpdateHistory(): Promise<HistoryEntryDto[]> {
  return invoke<HistoryEntryDto[]>("get_update_history");
}

export async function clearUpdateHistory(): Promise<void> {
  return invoke<void>("clear_update_history");
}

export async function getHardwareInfo(): Promise<HardwareInfoDto> {
  return invoke<HardwareInfoDto>("get_hardware_info");
}

export async function listInstalledPackages(): Promise<InstalledPackageDto[]> {
  return invoke<InstalledPackageDto[]>("list_installed_packages");
}

export async function installedDetails(): Promise<InstalledProgramDto[]> {
  return invoke<InstalledProgramDto[]>("installed_details");
}

/** Opens the program's own uninstaller and answers when that is done. */
export async function uninstallProgram(key: string): Promise<UninstallResult> {
  return invoke<UninstallResult>("uninstall_program", { key });
}

/** The publisher's page, which the program itself names. */
export async function openInstalledPage(key: string): Promise<void> {
  return invoke<void>("open_installed_page", { key });
}

/** What a program left on the disk. Only after `uninstallProgram`, with the same key. */
export async function findLeftovers(key: string): Promise<LeftoverReport> {
  return invoke<LeftoverReport>("find_leftovers", { key });
}

/** Move the picked folders to the Recycle Bin. Only ids of the last search count. */
export async function trashLeftovers(ids: number[]): Promise<MovedFileDto[]> {
  return invoke<MovedFileDto[]>("trash_leftovers", { ids });
}

/** What the catalogue has. Asks nobody online. */
export async function installablePrograms(): Promise<InstallChoice[]> {
  return invoke<InstallChoice[]>("installable_programs");
}

/** Asks the publishers what would be installed. */
export async function planInstalls(ids: string[]): Promise<InstallPlan[]> {
  return invoke<InstallPlan[]>("plan_installs", { ids });
}

/** The page of the publisher, by id: the address comes from the catalogue, never from here. */
export async function openProgramPage(id: string): Promise<void> {
  return invoke<void>("open_program_page", { id });
}

/** Exactly the versions shown before; another one is refused. */
export async function installPrograms(
  items: { id: string; version: string }[],
  restorePoint: boolean,
): Promise<ApplyResultDto> {
  return invoke<ApplyResultDto>("install_programs", { items, restorePoint });
}

export async function exportProgramList(): Promise<{ file_name: string; text: string; count: number }> {
  return invoke<{ file_name: string; text: string; count: number }>("export_program_list");
}

/** `unknown` is how many entries the catalogue does not have. */
export async function readProgramList(text: string): Promise<{ ids: string[]; unknown: number }> {
  return invoke<{ ids: string[]; unknown: number }>("read_program_list", { text });
}

/** The dialog of Windows for a file or a folder; null when it was cancelled. */
export async function blockingPick(folder: boolean): Promise<string | null> {
  return invoke<string | null>("blocking_pick", { folder });
}

/** Who uses it. A new search ends the one before. */
export async function blockingFind(path: string): Promise<BlockingFound> {
  return invoke<BlockingFound>("blocking_find", { path });
}

/**
 * Ask programs to close, which may take a minute each. `now` is who uses it
 * afterwards, or null when that could not be found out.
 */
export async function blockingClose(
  numbers: number[],
): Promise<{ results: ClosingResult[]; now: BlockingFound | null }> {
  return invoke<{ results: ClosingResult[]; now: BlockingFound | null }>("blocking_close", { numbers });
}

/** Stop the search or the closing that is going on. */
export async function blockingCancel(): Promise<void> {
  return invoke<void>("blocking_cancel");
}

/** Those of the user who is signed in, by name, without the parts of Windows. */
export async function windowsApps(): Promise<WindowsApp[]> {
  return invoke<WindowsApp[]>("windows_apps");
}

/** Removes at once and with all data of the app; Windows asks nothing. Ask first. */
export async function removeWindowsApp(key: string): Promise<UninstallResult> {
  return invoke<UninstallResult>("remove_windows_app", { key });
}

export async function privacySwitches(): Promise<PrivacyReport> {
  return invoke<PrivacyReport>("privacy_switches");
}

/** Off brings back what was set before. The answer is how it is afterwards. */
export async function setPrivacySwitch(id: PrivacySwitch["id"], on: boolean): Promise<PrivacyReport> {
  return invoke<PrivacyReport>("set_privacy_switch", { id, on });
}

/** Opens the page of the Windows settings the switch belongs to. */
export async function openPrivacySettings(id: PrivacySwitch["id"]): Promise<void> {
  return invoke<void>("open_privacy_settings", { id });
}

export async function openProgram(id: string): Promise<OpenProgram> {
  return invoke<OpenProgram>("open_program", { id });
}

/**
 * Ask the program to close, then update it. Nothing is forced: a program that
 * asks about unsaved work stays open. `cancelApply` stops this too.
 */
export async function closeAndUpdate(id: string, restorePoint: boolean): Promise<OpenProgramResult> {
  return invoke<OpenProgramResult>("close_and_update", { id, restorePoint });
}

/** Update the program once the user has closed it, as long as Odysync runs. */
export async function waitAndUpdate(id: string, restorePoint: boolean): Promise<WaitingUpdate[]> {
  return invoke<WaitingUpdate[]>("wait_and_update", { id, restorePoint });
}

export async function waitingUpdates(): Promise<WaitingUpdate[]> {
  return invoke<WaitingUpdate[]>("waiting_updates");
}

export async function stopWaiting(id: string): Promise<WaitingUpdate[]> {
  return invoke<WaitingUpdate[]>("stop_waiting", { id });
}

export async function getLogs(): Promise<LogEntryDto[]> {
  return invoke<LogEntryDto[]>("get_logs");
}

/** Absolute path of the directory holding odysync.log. */
export async function getLogFolder(): Promise<string> {
  return invoke<string>("open_log_folder");
}

export async function listProfiles(): Promise<ProfileDto[]> {
  return invoke<ProfileDto[]>("list_profiles");
}

export async function createProfile(name: string, packages: string[]): Promise<void> {
  return invoke<void>("create_profile", { name, packages });
}

export async function deleteProfile(name: string): Promise<void> {
  return invoke<void>("delete_profile", { name });
}

export async function getOfflineCacheStatus(): Promise<OfflineCacheStatusDto> {
  return invoke<OfflineCacheStatusDto>("get_offline_cache_status");
}

export async function listOfflineCache(): Promise<OfflineManifestEntryDto[]> {
  return invoke<OfflineManifestEntryDto[]>("list_offline_cache");
}

export async function clearOfflineManifest(): Promise<void> {
  return invoke<void>("clear_offline_manifest");
}

/** Drop manifest entries whose cached file is gone. Returns how many. */
export async function pruneOfflineCache(): Promise<number> {
  return invoke<number>("prune_offline_cache");
}

export async function removeOfflineEntry(packageId: string, backend: string): Promise<void> {
  return invoke<void>("remove_offline_entry", { packageId, backend });
}

export async function verifyOfflineCache(): Promise<boolean[]> {
  return invoke<boolean[]>("verify_offline_cache");
}

/** Rejects with "apply-running" while an update is being installed. */
export async function restartAsAdmin(): Promise<void> {
  return invoke<void>("restart_as_admin");
}

/** Rejects with "apply-running" while an update is being installed, unless forced. */
export async function quitApp(force: boolean): Promise<void> {
  return invoke<void>("quit_app", { force });
}

export async function listStartupPrograms(): Promise<StartupProgramDto[]> {
  return invoke<StartupProgramDto[]>("list_startup_programs");
}

export async function toggleStartupProgram(name: string, location: string, enable: boolean): Promise<void> {
  return invoke<void>("toggle_startup_program", { name, location, enable });
}

export async function listChanges(): Promise<ChangeDto[]> {
  return invoke<ChangeDto[]>("list_changes");
}

/** `anyway` also undoes what something else has changed since. Ask first. */
export async function undoChange(id: string, anyway = false): Promise<void> {
  return invoke<void>("undo_change", { id, anyway });
}

export async function listBackups(): Promise<BackupDto[]> {
  return invoke<BackupDto[]>("list_backups");
}

export async function createBackup(description: string): Promise<void> {
  return invoke<void>("create_backup", { description });
}

export async function restoreBackup(sequenceNumber: number): Promise<void> {
  return invoke<void>("restore_backup", { sequenceNumber });
}

export async function isSystemProtectionEnabled(): Promise<boolean> {
  return invoke<boolean>("is_system_protection_enabled");
}

// ── Security ─────────────────────────────────────────────────────────────────

/** Full posture + indicator audit. Slow: shells out to Defender, WMI and CIM. */
export async function securityScan(): Promise<ScanReport> {
  return invoke<ScanReport>("security_scan");
}

export async function getDefenderStatus(): Promise<DefenderStatusDto> {
  return invoke<DefenderStatusDto>("get_defender_status");
}

export async function defenderQuickScan(): Promise<string> {
  return invoke<string>("defender_quick_scan");
}

/** Reads every file on every drive; can run for hours. */
export async function defenderFullScan(): Promise<string> {
  return invoke<string>("defender_full_scan");
}

export async function updateDefenderSignatures(): Promise<string> {
  return invoke<string>("update_defender_signatures");
}

/** Returns a human-readable description of what was actually changed. */
export async function applyRemediation(remediation: Remediation): Promise<string> {
  return invoke<string>("apply_remediation", { remediation });
}

// ── Autostart ────────────────────────────────────────────────────────────────

export async function getAutostart(): Promise<AutostartConfig> {
  return invoke<AutostartConfig>("get_autostart");
}

export async function enableAutostart(minimized: boolean): Promise<void> {
  return invoke<void>("enable_autostart", { minimized });
}

export async function disableAutostart(): Promise<void> {
  return invoke<void>("disable_autostart");
}

// ── Cleanup ──────────────────────────────────────────────────────────────────

/** Measure every cleanup category. Deletes nothing. */
export async function cleanupScan(): Promise<CleanupItemDto[]> {
  return invoke<CleanupItemDto[]>("cleanup_scan");
}

/** Remove exactly these categories, and nothing else. */
export async function cleanupRun(
  categories: string[],
  /** Ids of the programs whose caches may go; without it only the harmless ones. */
  parts?: string[],
): Promise<CleanupResultDto[]> {
  return invoke<CleanupResultDto[]>("cleanup_run", { categories, parts });
}

/** The largest files in the user's home folder. Report only. */
/** Drives with little space left, the one with Windows first; mostly none. */
export async function fullDrives(): Promise<FullDrive[]> {
  return invoke<FullDrive[]>("full_drives");
}

/** Installers that have been in the downloads folder for long. Only looks. */
export async function oldInstallers(): Promise<InstallerReport> {
  return invoke<InstallerReport>("old_installers");
}

export async function largeFiles(limit: number, minMb: number): Promise<LargeFileReport> {
  return invoke<LargeFileReport>("large_files", { limit, minMb });
}

/**
 * Files with the same content. Reads a lot, so it can take minutes; progress
 * comes as `duplicates-progress` events (`DuplicatesProgressEvent`).
 */
export async function duplicateFiles(): Promise<DuplicateReport> {
  return invoke<DuplicateReport>("duplicate_files");
}

/** Stop the search or the move that is going on for a list. */
export async function stopFiles(list: FileListName): Promise<void> {
  return invoke<void>("stop_files", { list });
}

/**
 * Move the ticked files to the Recycle Bin. Only ids of the last search count;
 * each file is checked again first, and one copy of each group always stays.
 */
export async function trashFiles(list: FileListName, ids: number[]): Promise<MovedFileDto[]> {
  return invoke<MovedFileDto[]>("trash_files", { list, ids });
}

/** Broken shortcuts, and list entries of programs that are gone. Only looks. */
export async function findOrphans(): Promise<OrphansDto> {
  return invoke<OrphansDto>("find_orphans");
}

/**
 * Remove the ticked ones. Only ids of the last search count. Each becomes an
 * entry in `listChanges` of its own and can be undone there.
 */
export async function removeOrphans(ids: number[]): Promise<RemovedOrphanDto[]> {
  return invoke<RemovedOrphanDto[]>("remove_orphans", { ids });
}

/** Show a file in Explorer, Finder or the Linux file manager. */
export async function revealPath(path: string): Promise<void> {
  return invoke<void>("reveal_path", { path });
}

/** What is built in and plugged in. Only reads, and asks nothing online. */
export async function hardwareReport(): Promise<HardwareReport> {
  return invoke<HardwareReport>("hardware");
}

/**
 * Open the manufacturer's page of one device in the default browser. Takes the
 * id: the address comes from the Rust side, never from the page.
 */
export async function openHardwarePage(id: string): Promise<void> {
  return invoke<void>("open_hardware_page", { id });
}

/** A maker's own program for drivers, by its id in winget. Answers when its setup is closed. */
export async function installMakerProgram(id: string): Promise<MakerSetup> {
  return invoke<MakerSetup>("install_maker_program", { package: id });
}

/** What Windows Update offers only by choice. As slow as an update scan. */
export async function optionalDrivers(): Promise<OptionalDriversDto> {
  return invoke<OptionalDriversDto>("optional_drivers");
}

/** Install one of them. Always ask the user first. */
export async function installOptionalDriver(id: string, restorePoint: boolean): Promise<ApplyResultDto> {
  return invoke<ApplyResultDto>("install_optional_driver", { id, restorePoint });
}

/** Where looking for large folders can begin. */
export async function folderPlaces(): Promise<FolderPlace[]> {
  return invoke<FolderPlace[]>("folder_places");
}

/**
 * What the folders below `path` take up. Seconds to minutes, with
 * `folders-progress` events; a new call ends the one before.
 */
export async function folderSizes(path: string): Promise<FolderReport> {
  return invoke<FolderReport>("folder_sizes", { path });
}

export async function stopFolderSizes(): Promise<void> {
  return invoke<void>("stop_folder_sizes");
}

/** How long the last starts of Windows took, from its own log. */
export async function bootTimes(): Promise<StartTimes> {
  return invoke<StartTimes>("boot_times");
}

/** Tasks and services that start with Windows or after signing in. Only looks. */
export async function backgroundItems(): Promise<BackgroundReport> {
  return invoke<BackgroundReport>("background_items");
}

/** Whether these updates could be taken back, in the same order. */
export async function undoOutlook(ids: string[]): Promise<UndoOutlookDto[]> {
  return invoke<UndoOutlookDto[]>("undo_outlook", { ids });
}

export async function keptVersions(): Promise<KeptVersions> {
  return invoke<KeptVersions>("kept_versions");
}

/** Put the kept version back. Always ask the user first. */
export async function undoUpdate(id: string): Promise<{ id: string; name: string; from: string; to: string }> {
  return invoke("undo_update", { id });
}

/** Delete a kept version; the program itself stays as it is. */
export async function forgetKeptVersion(id: string): Promise<KeptVersions> {
  return invoke<KeptVersions>("forget_kept_version", { id });
}

/** Open the PayPal page in the default browser. */
export async function openPaypal(): Promise<void> {
  return invoke<void>("open_paypal");
}

/** Open the Ko-fi page in the default browser. */
export async function openKofi(): Promise<void> {
  return invoke<void>("open_kofi");
}

export async function diskOptimizationPlan(): Promise<VolumeOptimization[]> {
  return invoke<VolumeOptimization[]>("disk_optimization_plan");
}

export async function diskOptimizationRun(): Promise<Said[]> {
  return invoke<Said[]>("disk_optimization_run");
}

/** Null where the system has no such schedule. */
export async function diskOptimizationSchedule(): Promise<DriveScheduleDto | null> {
  return invoke<DriveScheduleDto | null>("disk_optimization_schedule");
}

// ── Drivers and runtimes ─────────────────────────────────────────────────────

export async function componentsStatus(): Promise<ComponentStatus[]> {
  return invoke<ComponentStatus[]>("components_status");
}

export async function componentInstall(id: string): Promise<string> {
  return invoke<string>("component_install", { id });
}

export async function deviceHealth(): Promise<HealthReportDto> {
  return invoke("device_health");
}

export async function deviceProblems(): Promise<DeviceProblem[]> {
  return invoke<DeviceProblem[]>("device_problems");
}

export async function driverBackups(): Promise<DriverBackupDto[]> {
  return invoke<DriverBackupDto[]>("driver_backups");
}

export async function driverBackupCreate(reason: string): Promise<DriverBackupDto> {
  return invoke<DriverBackupDto>("driver_backup_create", { reason });
}

export async function driverBackupRestore(id: string): Promise<DriverRestoreDto> {
  return invoke<DriverRestoreDto>("driver_backup_restore", { id });
}

/** Remove the driver that won over the saved one. Ask first. */
export async function driverBackupRemoveNewer(id: string, pkg: string): Promise<DriverRestoreDto> {
  return invoke<DriverRestoreDto>("driver_backup_remove_newer", { id, package: pkg });
}
