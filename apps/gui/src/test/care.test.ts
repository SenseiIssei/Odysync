import { describe, expect, it } from "vitest";
import { assess, safeCleanup, type CareInput } from "../care";
import type { CleanupItemDto, CleanupPartDto, UpdateDto } from "../types";

const GB = 1024 ** 3;

const update = (name: string, backend = "direct"): UpdateDto =>
  ({ backend, id: name, name, installed: "1", available: "2", size_bytes: null }) as UpdateDto;

const cleanupItem = (over: Partial<CleanupItemDto>): CleanupItemDto =>
  ({
    id: "temp-files",
    label: "Temporary files",
    consequence: "",
    bytes: 3 * GB,
    file_count: 10,
    reversibility: "regenerated",
    selected_by_default: true,
    report_only: false,
    error: null,
    note: null,
    ...over,
  }) as CleanupItemDto;

const clean: CareInput = {
  scan: { state: "complete" },
  sourceName: (backend) => backend,
  failedChecks: [],
  incompleteSecurity: 0,
  updates: [],
  attendedUpdates: [],
  developerUpdates: [],
  needsAdmin: 0,
  devices: 0,
  outdatedRuntimes: 0,
  seriousFindings: 0,
  minorFindings: 0,
  defender: null,
  safeCleanup: safeCleanup([]),
  health: null,
  fullDrives: [],
};

const ids = (over: Partial<CareInput>) => assess({ ...clean, ...over }).map((i) => i.id);

describe("what there is to do", () => {
  it("is nothing when there is nothing", () => {
    expect(assess(clean)).toEqual([]);
  });

  it("puts what needs a person before what is only worth knowing", () => {
    expect(
      ids({ updates: [update("VS Code"), update("Git")], devices: 1, safeCleanup: safeCleanup([cleanupItem({})]) }),
    ).toEqual(["devices", "updates", "cleanup"]);
  });

  it("stays calm about a full drive, and leaves one without Windows as a note", () => {
    const GB = 1024 ** 3;
    const drive = (path: string, system: boolean, level: "low" | "critical") => ({
      path, system, level, free_bytes: 4 * GB, total_bytes: 400 * GB,
    });
    const of = (...d: Parameters<typeof drive>) => assess({ ...clean, fullDrives: [drive(...d)] })[0];
    expect(of("C:\\", true, "low")).toMatchObject({
      title: "Drive C: is almost full", tone: "info", who: "person", tab: "maintenance",
    });
    expect(of("C:\\", true, "critical")).toMatchObject({ tone: "warning", who: "person" });
    expect(of("C:\\", true, "critical").detail).toMatch(/Windows updates may fail/);
    expect(of("D:\\", false, "low")).toMatchObject({ who: "note", tab: "folders" });
    expect(of("D:\\", false, "critical")).toMatchObject({ who: "person" });
    expect(of("D:\\", false, "critical").detail).not.toMatch(/Windows updates/);
  });

  it("gives the one button safe updates and junk files, and nothing else", () => {
    const issues = assess({
      ...clean,
      updates: [update("VS Code")],
      safeCleanup: safeCleanup([cleanupItem({})]),
      attendedUpdates: [update("GeForce driver", "nvidia-gpu")],
      developerUpdates: [update("requests", "pip"), update("typescript", "npm")],
      devices: 1,
      needsAdmin: 2,
      minorFindings: 1,
      outdatedRuntimes: 1,
    });
    const by = (who: string) => issues.filter((i) => i.who === who).map((i) => i.id).sort();
    expect(by("button")).toEqual(["cleanup", "updates"]);
    expect(by("person")).toEqual(["admin", "devices", "drivers"]);
    expect(by("note")).toEqual(["developer", "runtimes", "security-minor"]);
  });

  it("puts what is dangerous first", () => {
    const issues = assess({
      ...clean,
      updates: [update("A")],
      defender: {
        real_time_protection: false,
        tamper_protection: true,
        antivirus_enabled: true,
        signature_age_days: 0,
        signature_version: "1",
        last_quick_scan: null,
        last_full_scan: null,
      },
    });
    expect(issues[0]).toMatchObject({ id: "defender-off", tone: "danger", who: "person" });
  });

  it("says so when the update check failed as a whole", () => {
    const [first] = assess({ ...clean, scan: { state: "failed", error: "no network", failed: [] } });
    expect(first).toMatchObject({ id: "scan-failed", detail: "no network", retry: true });
  });

  it("names the sources that could not be checked", () => {
    const issues = assess({
      ...clean,
      sourceName: (b) => (b === "windows-update" ? "Windows Update" : b),
      scan: {
        state: "partial",
        failed: [
          { backend: "windows-update", error: "timeout" },
          { backend: "pip", error: "timeout" },
        ],
      },
    });
    const issue = issues.find((i) => i.id === "sources-unchecked");
    expect(issue?.detail).toContain("Windows Update and pip");
    expect(issue?.retry).toBe(true);
  });

  it("says a cancelled check was cancelled, not that it failed", () => {
    const issues = assess({
      ...clean,
      scan: { state: "partial", failed: [{ backend: "pip", error: "cancelled" }] },
    });
    expect(issues[0].title).toBe("1 update source not checked");
    expect(issues[0].detail).toContain("cancelled");
  });

  it("lists a check that failed instead of reading it as healthy", () => {
    const issues = assess({
      ...clean,
      failedChecks: [{ id: "cleanup", label: "Junk files", error: "denied", tab: "maintenance" }],
    });
    expect(issues[0].title).toBe("Junk files could not be checked");
  });

  it("does not take an unreadable Defender for one that is off", () => {
    const issues = assess({
      ...clean,
      defender: {
        real_time_protection: null,
        tamper_protection: null,
        antivirus_enabled: null,
        signature_age_days: null,
        signature_version: "",
        last_quick_scan: null,
        last_full_scan: null,
      },
    });
    expect(issues.map((i) => i.id)).toEqual(["defender-unknown"]);
    expect(issues[0].title).toContain("could not be read");
  });

  it("does not mention a few megabytes of cache", () => {
    const issues = assess({ ...clean, safeCleanup: safeCleanup([cleanupItem({ bytes: 50 * 1024 * 1024 })]) });
    expect(issues).toEqual([]);
  });

  it("only clears categories that are safe without asking", () => {
    const picked = safeCleanup([
      cleanupItem({ id: "temp-files" }),
      cleanupItem({ id: "recycle-bin", reversibility: "loses-capability", selected_by_default: false }),
      cleanupItem({ id: "browser-cache", reversibility: "discardable", selected_by_default: false }),
      cleanupItem({ id: "thumbnails", bytes: 0 }),
      cleanupItem({ id: "broken", error: "access denied" }),
    ]);
    expect(picked).toEqual({ categories: ["temp-files"], parts: [], bytes: 3 * GB });
  });

  it("takes only the program caches that say they may go on their own", () => {
    const part = (id: string, automatic: boolean) =>
      ({ id, name: id, bytes: GB, automatic }) as CleanupPartDto;
    const browsers = cleanupItem({
      id: "browser-cache",
      selected_by_default: false,
      parts: [part("edge", true), part("chrome", false)],
    });
    const none = cleanupItem({ id: "app-caches", selected_by_default: false, parts: [part("npm", false)] });
    expect(safeCleanup([browsers, none])).toEqual({
      categories: ["browser-cache"],
      parts: ["edge"],
      bytes: GB,
    });
  });
});
