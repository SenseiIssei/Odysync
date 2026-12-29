/**
 * The shape of the application store and the hook that reads it.
 *
 * Kept apart from `store.tsx`, which holds the provider component, so that a
 * change to the provider can be hot-reloaded on its own.
 */
import { createContext, useContext, useEffect } from "react";
import type { OpenPrograms } from "./open-programs";
import type { Uninstalling } from "./uninstall";
import type { AutomaticCare } from "./automatic-care";
import type { LoadOptions } from "./coalesce";
import type { ScanHealth } from "./scan-health";
import type {
  ApplyProgress,
  ApplyRequest,
  ApplyResultDto,
  AutostartConfig,
  BackendDto,
  BackupDto,
  ChangeDto,
  CleanupItemDto,
  ComponentStatus,
  Config,
  DefenderStatusDto,
  DeviceProblem,
  DriverBackupDto,
  HardwareInfoDto,
  HardwareReport,
  StartTimes,
  BackgroundReport,
  KeptVersions,
  HealthReportDto,
  HistoryEntryDto,
  InstalledPackageDto,
  InstalledProgramDto,
  OpenProgram,
  OpenProgramResult,
  LogEntryDto,
  OfflineCacheStatusDto,
  OfflineManifestEntryDto,
  ProfileDto,
  ScanReport,
  ScanResult,
  SectionProgress,
  StartupProgramDto,
  SystemInfoDto,
} from "./types";

export interface Resource<T> {
  data: T;
  /** A load somebody is waiting for. Background polls do not set it. */
  loading: boolean;
  /** Error text from the most recent failed load, cleared on success. */
  error: string | null;
  /** Epoch millis of the last successful load, or null if never loaded. */
  loadedAt: number | null;
  /** Load again, or join the load that is already running. */
  refresh: (options?: LoadOptions) => Promise<void>;
  /** Load again after a change: a load that is already running is not enough. */
  reload: () => Promise<void>;
  /** Replace the data locally, without a round-trip and until the next load. */
  /** `refresh`, unless what is remembered from the last window is only minutes old. */
  refreshIfOld: () => Promise<void>;
  set: (value: T) => void;
  /**
   * The data is what the previous session found, shown while the first load
   * of this session is still running.
   */
  fromCache: boolean;
  /** Whether anything has asked for this data yet in this session. */
  isUsed: () => boolean;
}

/** Any resource, for code that only looks at its state or reloads it. */
export type AnyResource = Omit<Resource<unknown>, "set">;

export interface OfflineData {
  status: OfflineCacheStatusDto | null;
  entries: OfflineManifestEntryDto[];
}

export interface BackupData {
  backups: BackupDto[];
  protectionEnabled: boolean;
}

/** The security audit, plus the "run it at startup" preference. */
export interface SecurityResource extends Resource<ScanReport | null> {
  scanOnStartup: boolean;
  setScanOnStartup: (v: boolean) => void;
  /** Live per-section progress of the running audit, by section name. */
  sections: Record<string, SectionProgress>;
}

/** How far the running scan has got. */
export interface ScanProgress {
  done: number;
  total: number;
  /** Updates found so far. */
  found: number;
  /** Names of the sources that have started and not answered. */
  waiting: string[];
}

export interface ScanResource extends Resource<ScanResult | null> {
  health: ScanHealth;
  /** Sources asked in the running check; rows of the others are from before. */
  asked: ReadonlySet<string>;
  /** Null until the first source reports in. */
  progress: ScanProgress | null;
  /** A cancel was asked for and has not taken effect yet. */
  cancelling: boolean;
  cancel: () => Promise<void>;
}

export interface ApplyOutcome {
  result: ApplyResultDto;
  /** The user cancelled; packages not yet started were skipped. */
  cancelled: boolean;
}

/**
 * Installing updates. Shared, because Updates, Drivers and Home all start it
 * and only one run may be going at a time.
 */
export interface ApplyState {
  running: boolean;
  /** The running apply is a dry run. */
  dryRun: boolean;
  progress: ApplyProgress | null;
  /** The program that is asked to close before its update, or opened after it. */
  step: { name: string; phase: "closing" | "restarting" } | null;
  cancelling: boolean;
  /** Close a program and update it, as the one run that may be going. */
  close: (program: OpenProgram, restorePoint: boolean) => Promise<OpenProgramResult>;
  /** Install one optional driver, as the one run that may be going. */
  optionalDriver: (id: string, restorePoint: boolean) => Promise<ApplyResultDto>;
  /** Install programs that are not there yet, as the one run that may be going. */
  newPrograms: (items: { id: string; version: string }[], restorePoint: boolean) => Promise<ApplyResultDto>;
  /** Rejects with "apply-running" when a run is already going. */
  run: (request: ApplyRequest) => Promise<ApplyOutcome>;
  cancel: () => Promise<void>;
}

export interface AppStore {
  sysInfo: Resource<SystemInfoDto | null>;
  security: SecurityResource;
  defender: Resource<DefenderStatusDto | null>;
  autostart: Resource<AutostartConfig | null>;
  backends: Resource<BackendDto[]>;
  config: Resource<Config | null>;
  scan: ScanResource;
  apply: ApplyState;
  hardware: Resource<HardwareInfoDto | null>;
  /** Every device with its version and the official way to a newer one. */
  parts: Resource<HardwareReport | null>;
  packages: Resource<InstalledPackageDto[]>;
  /** Windows' own list of programs. */
  programs: Resource<InstalledProgramDto[]>;
  openPrograms: OpenPrograms;
  uninstall: Uninstalling;
  history: Resource<HistoryEntryDto[]>;
  logs: Resource<LogEntryDto[]>;
  profiles: Resource<ProfileDto[]>;
  offline: Resource<OfflineData>;
  startup: Resource<StartupProgramDto[]>;
  /** How long Windows takes to start. */
  boot: Resource<StartTimes | null>;
  /** Tasks and services that start along. */
  background: Resource<BackgroundReport | null>;
  /** Old versions an update can go back to. */
  kept: Resource<KeptVersions>;
  /** What Odysync changed on this machine and can take back. */
  changes: Resource<ChangeDto[]>;
  backup: Resource<BackupData>;
  cleanup: Resource<CleanupItemDto[]>;
  components: Resource<ComponentStatus[]>;
  devices: Resource<DeviceProblem[]>;
  driverBackups: Resource<DriverBackupDto[]>;
  health: Resource<HealthReportDto | null>;
  /** True until the initial background load of every resource has settled. */
  booting: boolean;
  automaticCare: AutomaticCare;
  /** Fraction of the initial background load that has completed, 0..1. */
  bootProgress: number;
  /** Refresh everything that has been loaded (Ctrl+R). */
  refreshAll: () => Promise<void>;
}

export const StoreContext = createContext<AppStore | null>(null);

export function useStore(): AppStore {
  const ctx = useContext(StoreContext);
  if (!ctx) throw new Error("useStore must be used within <StoreProvider>");
  return ctx;
}

/**
 * Load what only this page needs, the first time the page is opened.
 *
 * Only what Home shows is loaded at startup. Reading the installed programs or
 * the restore points starts processes, which is a waste for somebody who came
 * to look at one thing.
 */
export function useOnDemand(...resources: AnyResource[]): void {
  useEffect(() => {
    for (const r of resources) if (!r.isUsed()) void r.refresh();
    // Once, when the page is first shown; pages stay mounted after that.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}

/** Whether the page around is the one on screen; hidden pages stay mounted. */
export const PageActiveContext = createContext(true);
export const usePageActive = () => useContext(PageActiveContext);
