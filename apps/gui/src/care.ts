/**
 * What there is to do on this machine, sorted by who does it.
 *
 * Optimizer suites are known for alarming numbers nobody can check. There is
 * no number here: every entry is one thing with its reason, and it is either
 * done by the one button, waiting for a person, or only worth knowing. A
 * machine with nothing to do gets an empty list.
 *
 * It is also honest about what it does not know. A check that failed is an
 * entry in the list, never a silent "fine".
 */

import type { Tab } from "./nav";
import type {
  CleanupItemDto,
  DefenderStatusDto,
  HealthReportDto,
  UpdateDto,
  FullDrive,
} from "./types";
import { formatSize, joinSentences } from "./format";
import { t, tn } from "./i18n";
import { saidOr } from "./i18n/backend";
import { isCancelled, nameList, type ScanHealth } from "./scan-health";

export type CareTone = "danger" | "warning" | "info";

export interface CareIssue {
  id: string;
  title: string;
  detail: string;
  tone: CareTone;
  /**
   * `button`: the one button on Home does it. `person`: it waits for a
   * decision. `note`: nothing has to happen.
   */
  who: "button" | "person" | "note";
  /** The check itself failed, so the way forward is to run it again. */
  retry?: boolean;
  /** Where to look at it. */
  tab: Tab;
}

/** A check other than the update scan that could not be completed. */
export interface FailedCheck {
  id: string;
  /** e.g. "Junk files". */
  label: string;
  error: string;
  tab: Tab;
}

export interface CareInput {
  /** How far the update scan got; its failures are part of the assessment. */
  scan: ScanHealth;
  /** The display name of an update source. */
  sourceName: (backend: string) => string;
  /** Checks other than the update scan that failed. */
  failedChecks: FailedCheck[];
  /** Audit sections that could not run, in a report that did arrive. */
  incompleteSecurity: number;
  /** The updates the one button may install (no drivers, firmware, OS upgrades). */
  updates: UpdateDto[];
  /** Ready drivers, firmware and OS upgrades, for a person to start. */
  attendedUpdates: UpdateDto[];
  /** pip, npm, cargo and other packages with newer versions, for the developer. */
  developerUpdates: UpdateDto[];
  /** Updates that only need administrator rights to go ahead. */
  needsAdmin: number;
  devices: number;
  outdatedRuntimes: number;
  seriousFindings: number;
  minorFindings: number;
  defender: DefenderStatusDto | null;
  /** What is safe to clear without asking. */
  safeCleanup: SafeCleanup;
  health: HealthReportDto | null;
  fullDrives: FullDrive[];
}

/** Below this, clearing caches is not worth a line. */
const CLEANUP_WORTH_MENTIONING = 200 * 1024 * 1024;

export interface SafeCleanup {
  categories: string[];
  /** Ids of the programs whose caches go, for the categories that have them. */
  parts: string[];
  bytes: number;
}

/**
 * What the one button clears: the same as automatic care, whose rule is
 * `unattended` in odysync-core. Of the caches that belong to a program only
 * those that say so themselves.
 */
export function safeCleanup(items: CleanupItemDto[]): SafeCleanup {
  const out: SafeCleanup = { categories: [], parts: [], bytes: 0 };
  for (const item of items) {
    if (item.error || item.reversibility !== "regenerated") continue;
    if (item.selected_by_default) {
      if (item.bytes === 0) continue;
      out.categories.push(item.id);
      out.bytes += item.bytes;
      continue;
    }
    const parts = (item.parts ?? []).filter((p) => p.automatic);
    if (parts.length === 0) continue;
    out.categories.push(item.id);
    for (const part of parts) {
      out.parts.push(part.id);
      out.bytes += part.bytes;
    }
  }
  return out;
}

/** "Drive C: is almost full", without the backslash Windows puts there. */
export const driveFull = (d: FullDrive) => t("care.driveFull", { path: d.path.replace(/\\$/, "") });

/** Everything there is to say, the most urgent first. */
export function assess(input: CareInput): CareIssue[] {
  const issues: CareIssue[] = [];
  const add = (issue: CareIssue) => issues.push(issue);

  if (input.scan.state === "failed") {
    add({
      id: "scan-failed",
      title: t("care.scanFailed"),
      detail: input.scan.error,
      tone: "danger",
      who: "person",
      retry: true,
      tab: "updates",
    });
  } else if (input.scan.state === "partial") {
    const { failed } = input.scan;
    const cancelled = failed.every(isCancelled);
    const names = nameList(failed.map((f) => input.sourceName(f.backend)), 4);
    add({
      id: "sources-unchecked",
      title: tn(cancelled ? "care.sourcesCancelled" : "care.sourcesFailed", failed.length),
      detail: t(cancelled ? "care.wasCancelled" : "care.maybeUnseen", { names }),
      tone: "warning",
      who: "person",
      retry: true,
      tab: "updates",
    });
  }
  for (const check of input.failedChecks) {
    add({
      id: `failed-${check.id}`,
      title: t("care.checkFailed", { check: check.label }),
      detail: check.error,
      tone: "warning",
      who: "person",
      retry: true,
      tab: check.tab,
    });
  }

  const d = input.defender;
  if (d && d.real_time_protection === null) {
    // Unknown is not off, but it is no all-clear either.
    add({
      id: "defender-unknown",
      title: t("care.defenderUnknown"),
      detail: t("care.defenderUnknownDetail"),
      tone: "info",
      who: "person",
      tab: "security",
    });
  } else if (d && d.real_time_protection === false) {
    add({
      id: "defender-off",
      title: t("care.defenderOff"),
      detail: t("care.defenderOffDetail"),
      tone: "danger",
      who: "person",
      tab: "security",
    });
  } else if (d && d.signature_age_days !== null && d.signature_age_days > 3) {
    add({
      id: "defender-old",
      title: tn("care.defenderOld", d.signature_age_days),
      detail: t("care.defenderOldDetail"),
      tone: "warning",
      who: "person",
      tab: "security",
    });
  }

  for (const disk of input.health?.disks ?? []) {
    if (disk.state === "bad" || disk.state === "warning") {
      add({
        id: `disk-${disk.name}`,
        title: t(disk.state === "bad" ? "care.diskFailing" : "care.diskWarning", {
          disk: disk.name,
        }),
        detail: saidOr(disk.said, disk.summary),
        tone: disk.state === "bad" ? "danger" : "warning",
        who: "person",
        tab: "hardware",
      });
    }
  }

  for (const drive of input.fullDrives) {
    const free = t("hardware.free", {
      free: formatSize(drive.free_bytes),
      size: formatSize(drive.total_bytes),
    });
    const critical = drive.level === "critical";
    add({
      id: `full-${drive.path}`,
      title: driveFull(drive),
      detail: joinSentences([
        t("word.sentence", { text: free }),
        critical && drive.system ? t("care.driveFullUpdates") : "",
      ]),
      tone: critical ? "warning" : "info",
      // A drive for games may well be full for years.
      who: critical || drive.system ? "person" : "note",
      // Cleaning up only looks at the drive with Windows and the user's folder.
      tab: drive.system ? "maintenance" : "folders",
    });
  }

  if (input.seriousFindings > 0) {
    add({
      id: "security-serious",
      title: tn("care.serious", input.seriousFindings),
      detail: t("care.seriousDetail"),
      tone: "danger",
      who: "person",
      tab: "security",
    });
  } else if (input.minorFindings > 0) {
    add({
      id: "security-minor",
      title: tn("care.minor", input.minorFindings),
      detail: t("care.minorDetail"),
      tone: "info",
      who: "note",
      tab: "security",
    });
  }

  if (input.devices > 0) {
    add({
      id: "devices",
      title: tn("care.devices", input.devices),
      detail: t("care.devicesDetail"),
      tone: "warning",
      who: "person",
      tab: "drivers",
    });
  }

  if (input.attendedUpdates.length > 0) {
    add({
      id: "drivers",
      title: tn("care.attended", input.attendedUpdates.length),
      detail: t("care.attendedDetail"),
      tone: "warning",
      who: "person",
      tab: "drivers",
    });
  }

  const battery = input.health?.battery;
  if (battery && (battery.state === "bad" || battery.state === "warning")) {
    add({
      id: "battery",
      title: t(battery.state === "bad" ? "care.batteryBad" : "care.batteryWarning"),
      detail: saidOr(battery.said, battery.summary),
      tone: "warning",
      who: "person",
      tab: "hardware",
    });
  }

  if (input.updates.length > 0) {
    add({
      id: "updates",
      title: tn("care.updates", input.updates.length),
      detail: nameList(input.updates.map((u) => u.name)),
      tone: "warning",
      who: "button",
      tab: "updates",
    });
  }

  const reclaim = input.safeCleanup.bytes;
  if (reclaim >= CLEANUP_WORTH_MENTIONING) {
    add({
      id: "cleanup",
      title: t("care.junk", { size: formatSize(reclaim) }),
      detail: t("care.junkDetail"),
      tone: "info",
      who: "button",
      tab: "maintenance",
    });
  }

  if (input.needsAdmin > 0) {
    add({
      id: "admin",
      title: tn("care.admin", input.needsAdmin),
      detail: t("care.adminDetail"),
      tone: "info",
      who: "person",
      tab: "updates",
    });
  }

  if (input.outdatedRuntimes > 0) {
    add({
      id: "runtimes",
      title: tn("care.runtimes", input.outdatedRuntimes),
      detail: t("care.runtimesDetail"),
      tone: "info",
      who: "note",
      tab: "drivers",
    });
  }

  if (input.developerUpdates.length > 0) {
    add({
      id: "developer",
      title: tn("care.developer", input.developerUpdates.length),
      detail: t("care.developerDetail"),
      tone: "info",
      who: "note",
      tab: "updates",
    });
  }

  if (input.incompleteSecurity > 0) {
    add({
      id: "security-incomplete",
      title: tn("care.securityIncomplete", input.incompleteSecurity),
      detail: t("care.securityIncompleteDetail"),
      tone: "info",
      who: "note",
      tab: "security",
    });
  }

  const order: Record<CareTone, number> = { danger: 0, warning: 1, info: 2 };
  return issues.sort((a, b) => order[a.tone] - order[b.tone]);
}
