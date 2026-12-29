import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ArrowRight,
  Brush,
  Check,
  CheckCircle2,
  CircleAlert,
  Download,
  Info,
  RefreshCw,
  TriangleAlert,
  X,
} from "lucide-react";
import * as api from "../api";
import { usePageActive, useStore, type AnyResource } from "../store-context";
import { Button, Card } from "../components/ui";
import { AutomaticCareRow } from "../components/AutomaticCareRow";
import { OutcomeIcon } from "../components/OutcomeIcon";
import { CancelButton } from "../components/Progress";
import { StateMark, type MarkTone } from "../components/StateMark";
import {
  assess,
  safeCleanup as pickSafeCleanup,
  type CareIssue,
  type FailedCheck,
} from "../care";
import {
  errorText,
  formatList,
  formatPercent,
  formatRecent,
  formatSize,
  joinSentences,
  labelled,
} from "../format";
import { t, tn, type Key } from "../i18n";
import { applyText, scanText } from "../progress-text";
import { nameList } from "../scan-health";
import { saidOr } from "../i18n/backend";
import { OpenProgramActions, WaitedResults, WaitingUpdates } from "../components/OpenPrograms";
import type { Tab } from "../nav";
import type { ApplyEntryDto, FullDrive, HistoryEntryDto } from "../types";

interface FixOutcome {
  updated: number;
  /** Updates that were tried and did not work, with the reason. */
  failures: ApplyEntryDto[];
  /** Updates that were not started, because the run was cancelled. */
  skipped: number;
  cancelled: boolean;
  cleared: number;
  reboot: boolean;
  error: string | null;
}

/**
 * Home: how the machine is doing, the one button, what waits for a person and
 * what Odysync has done. Everything else is on the page it belongs to.
 */
export default function Dashboard({ onNavigate }: { onNavigate: (tab: Tab) => void }) {
  const store = useStore();
  const { sysInfo, backends, scan, cleanup, devices, components } = store;
  const { security, defender, health, config, apply, history } = store;
  const automatic = store.automaticCare.status;
  const caring = automatic?.enabled && !automatic.paused_until;
  const windows = sysInfo.data?.platform === "windows";

  // Only takes milliseconds, so it is asked whenever Home is opened: on the way
  // back from cleaning up there may be room again.
  const [drives, setDrives] = useState<{ full: FullDrive[]; error: string | null }>({ full: [], error: null });
  const active = usePageActive();
  const checkDrives = useCallback(
    () =>
      api.fullDrives().then(
        (full) => setDrives({ full, error: null }),
        (e: unknown) => setDrives({ full: [], error: errorText(e) }),
      ),
    [],
  );
  useEffect(() => {
    if (active) void checkDrives();
  }, [active, checkDrives]);

  // ── What the machine looks like ──────────────────────────────────────────
  // After a failed scan the list in hand is an old one. It cannot be installed
  // from (the command layer has nothing to match it against) and says nothing
  // about today.
  const scanUsable = scan.health.state !== "failed";
  const { updates, attended, developer } = useMemo(() => {
    const actionable = scanUsable ? (scan.data?.actionable ?? []) : [];
    const source = new Map(backends.data.map((b) => [b.kind, b]));
    const isAttended = (kind: string) => source.get(kind)?.attended ?? false;
    const isDeveloper = (kind: string) => source.get(kind)?.developer ?? false;
    return {
      // Only what unattended care may install: no drivers, no developer packages.
      updates: actionable.filter((u) => !isAttended(u.backend) && !isDeveloper(u.backend)),
      attended: actionable.filter((u) => isAttended(u.backend)),
      developer: actionable.filter((u) => isDeveloper(u.backend)),
    };
  }, [scan.data, scanUsable, backends.data]);
  const safeCleanup = useMemo(() => pickSafeCleanup(cleanup.data), [cleanup.data]);

  const issues = useMemo(() => {
    const findings = security.data?.findings ?? [];
    const count = (...severities: string[]) =>
      findings.filter((f) => severities.includes(f.severity)).length;
    const failedChecks = [
      failedCheck("devices", "check.devices", devices, "drivers"),
      failedCheck("runtimes", "check.runtimes", components, "drivers"),
      failedCheck("cleanup", "check.junk", cleanup, "maintenance"),
      failedCheck("health", "check.health", health, "hardware"),
      failedCheck("drives", "check.drives", drives, "folders"),
      // Elsewhere these two have nothing to look at.
      windows ? failedCheck("defender", "check.defender", defender, "security") : null,
      windows ? failedCheck("security", "check.security", security, "security") : null,
    ].filter((c) => c !== null);
    return assess({
      scan: scan.health,
      sourceName: (kind) => backends.data.find((b) => b.kind === kind)?.name ?? kind,
      failedChecks,
      // Outside Windows there is no audit that could be incomplete.
      incompleteSecurity: windows
        ? (security.data?.sections ?? []).filter((s) => !s.ok).length
        : 0,
      updates,
      attendedUpdates: attended,
      developerUpdates: developer,
      needsAdmin: scanUsable
        ? (scan.data?.skipped ?? []).filter((s) => s.said?.id === "reason.admin")
            .length
        : 0,
      devices: devices.data.length,
      outdatedRuntimes: components.data.filter((c) => c.state === "outdated").length,
      seriousFindings: count("critical", "high"),
      minorFindings: count("medium", "low"),
      defender: windows ? defender.data : null,
      safeCleanup,
      health: health.data,
      fullDrives: drives.full,
    });
  }, [
    scan.health,
    scan.data,
    scanUsable,
    backends.data,
    windows,
    updates,
    attended,
    developer,
    devices,
    components,
    cleanup,
    defender,
    security,
    safeCleanup,
    health,
    drives,
  ]);
  const ready = issues.filter((i) => i.who === "button");
  const waiting = issues.filter((i) => i.who === "person");
  const notes = issues.filter((i) => i.who === "note");

  // ── Checking ─────────────────────────────────────────────────────────────
  const checks: AnyResource[] = [
    scan,
    devices,
    components,
    cleanup,
    defender,
    security,
    health,
  ];
  // The security audit follows the rest of the start: nothing is final before.
  const checking = store.booting || checks.some((r) => r.loading);
  const booting = store.booting && scan.loadedAt === null;
  // The update scan takes far longer than everything else together, so its
  // sources are what the progress counts.
  const otherChecks = checks.slice(1);
  const scanPart =
    scan.progress && scan.progress.total > 0
      ? scan.progress.done / scan.progress.total
      : scan.loading
        ? 0
        : 1;
  const otherPart = otherChecks.filter((r) => !r.loading).length / otherChecks.length;
  const checkEverything = useCallback(() => {
    for (const r of [scan, devices, components, cleanup, defender, security, health]) {
      void r.refresh();
    }
    void checkDrives();
  }, [scan, devices, components, cleanup, defender, security, health, checkDrives]);

  // ── The one button ───────────────────────────────────────────────────────
  const [fixing, setFixing] = useState<{ step: Key; progress: number } | null>(null);
  const [outcome, setOutcome] = useState<FixOutcome | null>(null);

  const fixEverything = useCallback(async () => {
    const toInstall = updates;
    setOutcome(null);
    const done: FixOutcome = {
      updated: 0,
      failures: [],
      skipped: 0,
      cancelled: false,
      cleared: 0,
      reboot: false,
      error: null,
    };
    try {
      if (toInstall.length > 0) {
        setFixing({ step: "home.stepInstall", progress: 0.05 });
        const { result, cancelled } = await apply.run({
          updates: toInstall,
          dry_run: false,
          restore_point: config.data?.restore_point ?? true,
        });
        done.updated = result.updated;
        done.failures = result.entries.filter(
          (e) => e.status !== "updated" && e.status !== "skipped",
        );
        done.skipped = result.skipped;
        done.cancelled = cancelled;
        done.reboot = result.reboot_required;
      }
      // Cancel means stop, not "skip to the next step".
      if (safeCleanup.categories.length > 0 && !done.cancelled) {
        setFixing({ step: "home.stepClean", progress: 0.7 });
        const results = await api.cleanupRun(safeCleanup.categories, safeCleanup.parts);
        done.cleared = results.reduce((sum, r) => sum + r.removed_bytes, 0);
      }
      setFixing({ step: "home.stepCheck", progress: 0.9 });
      await Promise.allSettled([
        // The install already started a fresh scan; this waits for it.
        toInstall.length > 0 ? scan.refresh() : null,
        cleanup.reload(),
        checkDrives(),
      ]);
    } catch (e) {
      done.error = errorText(e);
    } finally {
      setFixing(null);
      setOutcome(done);
    }
  }, [updates, safeCleanup, config.data, apply, scan, cleanup, checkDrives]);

  // An install started on another page shows here too.
  const installing = apply.running && !apply.dryRun;
  const busy = !!fixing || installing || booting || checking;
  const canFix =
    !busy &&
    !apply.running &&
    ready.length > 0 &&
    backends.loadedAt !== null &&
    !(updates.length > 0 && scan.fromCache);

  // ── The state, in one sentence ───────────────────────────────────────────
  const installed =
    apply.progress && apply.progress.total > 0
      ? (apply.progress.percent ?? (apply.progress.current / apply.progress.total) * 100) / 100
      : 0;
  const reclaim = ready.some((i) => i.id === "cleanup") ? safeCleanup.bytes : 0;
  const checkedAt = scan.loadedAt === null ? null : formatRecent(scan.loadedAt);

  const state = ((): {
    tone: MarkTone;
    progress: number | null;
    mark: React.ReactNode;
    title: string;
    text: string;
  } => {
    if (fixing || installing) {
      const progress = fixing
        ? installing
          ? 0.05 + installed * 0.6
          : fixing.progress
        : installed;
      return {
        tone: "accent",
        progress,
        mark: percent(progress),
        title: t(
          fixing
            ? "home.working"
            : apply.progress?.phase === "downloading"
              ? "home.downloading"
              : "home.installing",
        ),
        text: installing ? applyText(apply) : t(fixing!.step),
      };
    }
    if (busy) {
      const progress = booting && !scan.progress ? 0 : scanPart * 0.8 + otherPart * 0.2;
      return {
        tone: "accent",
        progress,
        mark: percent(progress),
        title: t("home.checking"),
        text: scan.loading ? scanText(scan.progress) : t("home.checkingRest"),
      };
    }
    if (scan.health.state === "failed") {
      return {
        tone: "danger",
        progress: null,
        mark: <X />,
        title: t("care.scanFailed"),
        text: scan.health.error,
      };
    }
    if (scan.health.state === "unknown") {
      return {
        tone: "neutral",
        progress: null,
        mark: "?",
        title: t("home.unknown"),
        text: t("home.unknownText"),
      };
    }
    if (ready.length > 0) {
      const names = nameList(updates.map((u) => u.name));
      const size = formatSize(reclaim);
      return {
        tone: "accent",
        progress: null,
        mark: updates.length > 0 ? <Download strokeWidth={1.75} /> : <Brush strokeWidth={1.75} />,
        title:
          updates.length === 0
            ? t("home.readyJunk", { size })
            : reclaim > 0
              ? tn("home.readyBoth", updates.length, { size })
              : tn("home.readyUpdates", updates.length),
        text: joinSentences([
          names && t("word.sentence", { text: names }),
          caring
            ? t(automatic.frequency === "daily" ? "home.autoDaily" : "home.autoWeekly")
            : t("home.readyText"),
        ]),
      };
    }
    if (waiting.length > 0) {
      return {
        tone: "warning",
        progress: null,
        mark: waiting.length,
        title: tn("home.waiting", waiting.length),
        text: t("home.waitingText"),
      };
    }
    return {
      tone: "success",
      progress: null,
      mark: <Check strokeWidth={2.5} />,
      title: t("home.fine"),
      text: t(caring ? "home.fineAutomatic" : "home.fineText"),
    };
  })();

  return (
    <>
      <section className="flex flex-wrap items-center gap-x-8 gap-y-5 pt-4 pb-6">
        <StateMark tone={state.tone} progress={state.progress}>
          {state.mark}
        </StateMark>
        <div className="flex-1 min-w-[300px]">
          <h1 tabIndex={-1} className="text-[28px] leading-tight font-semibold text-fg">
            {state.title}
          </h1>
          <p className="mt-1.5 text-[15px] text-muted max-w-[64ch] break-words">{state.text}</p>
          <div className="mt-5 flex flex-wrap items-center gap-x-4 gap-y-3 min-h-11">
            {canFix ? (
              <>
                <Button size="lg" variant="primary" onClick={() => void fixEverything()}>
                  {t("home.fix")}
                </Button>
                <Button variant="ghost" onClick={checkEverything}>
                  {t("home.checkAgain")}
                </Button>
              </>
            ) : busy ? (
              installing ? (
                <CancelButton
                  size="lg"
                  label={t("progress.cancelInstall")}
                  cancelling={apply.cancelling}
                  onCancel={apply.cancel}
                />
              ) : (
                scan.loading && (
                  <CancelButton
                    size="lg"
                    label={t("progress.cancelCheck")}
                    cancelling={scan.cancelling}
                    onCancel={scan.cancel}
                  />
                )
              )
            ) : (
              <Button
                size="lg"
                variant={state.tone === "success" ? "secondary" : "primary"}
                onClick={checkEverything}
              >
                {t(
                  scan.health.state === "failed"
                    ? "action.tryAgain"
                    : scan.health.state === "unknown"
                      ? "home.checkNow"
                      : "home.checkAgain",
                )}
              </Button>
            )}
            {!busy && checkedAt && (
              <span className="text-sm text-faint">{t("home.checkedAt", { when: checkedAt })}</span>
            )}
          </div>
        </div>
      </section>

      {outcome && (
        <OutcomeBanner
          outcome={outcome}
          restorePoint={config.data?.restore_point ?? true}
          onHistory={() => onNavigate("history")}
        />
      )}

      <WaitingUpdates />
      <WaitedResults shown={outcome?.failures.slice(0, FAILURES_SHOWN) ?? []} />

      {waiting.length > 0 && (
        <Card title={t("home.waitingTitle")} padded={false}>
          <IssueList issues={waiting} busy={busy} onNavigate={onNavigate} onRetry={checkEverything} />
        </Card>
      )}

      <Done
        entries={history.data}
        loaded={history.loadedAt !== null}
        error={history.error}
        onHistory={() => onNavigate("history")}
      />

      <Card>
        <AutomaticCareRow onSettings={() => onNavigate("schedule")} />
      </Card>

      {notes.length > 0 && (
        <details className="group">
          <summary className="cursor-pointer text-sm text-muted hover:text-fg w-fit">
            {tn("home.notes", notes.length)}
          </summary>
          <Card padded={false} className="mt-3">
            <IssueList issues={notes} busy={busy} onNavigate={onNavigate} onRetry={checkEverything} />
          </Card>
        </details>
      )}
    </>
  );
}

const percent = (part: number) => (
  <span className="text-[22px]">
    {formatPercent(part)}
  </span>
);

/** The entry for a check whose last attempt failed, or null when it did not. */
function failedCheck(
  id: string,
  label: Key,
  resource: Pick<AnyResource, "error">,
  tab: Tab,
): FailedCheck | null {
  return resource.error === null ? null : { id, label: t(label), error: resource.error, tab };
}

const TONE = {
  danger: { colour: "text-danger", word: "tone.urgent", Icon: CircleAlert },
  warning: { colour: "text-warning", word: "tone.attention", Icon: TriangleAlert },
  info: { colour: "text-info", word: "tone.note", Icon: Info },
} as const;

function IssueList({
  issues,
  busy,
  onNavigate,
  onRetry,
}: {
  issues: CareIssue[];
  busy: boolean;
  onNavigate: (tab: Tab) => void;
  onRetry: () => void;
}) {
  return (
    <ul className="divide-y divide-line border-t border-line first:border-t-0">
      {issues.map((issue) => {
        const { colour, word, Icon } = TONE[issue.tone];
        return (
          <li key={issue.id} className="flex items-center gap-4 px-5 py-3">
            <Icon aria-hidden className={`w-[18px] h-[18px] flex-shrink-0 ${colour}`} />
            <div className="min-w-0 flex-1">
              <div className="text-sm font-medium text-fg">
                <span className="sr-only">{t(word)}: </span>
                {issue.title}
              </div>
              <div className="text-sm text-muted line-clamp-2 break-words" title={issue.detail}>
                {issue.detail}
              </div>
            </div>
            {issue.retry ? (
              <Button
                size="sm"
                disabled={busy}
                onClick={onRetry}
                aria-label={t("home.recheckIssue", { title: issue.title })}
                icon={<RefreshCw className="w-3.5 h-3.5" />}
              >
                {t("home.checkAgain")}
              </Button>
            ) : (
              <Button
                size="sm"
                onClick={() => onNavigate(issue.tab)}
                aria-label={t("home.viewIssue", { title: issue.title })}
              >
                {t("home.view")}
              </Button>
            )}
          </li>
        );
      })}
    </ul>
  );
}

/** How many entries Home shows of what was done. */
const DONE_SHOWN = 5;
const DAYS_COUNTED = 30;
const isRecent = (timestamp: string) =>
  Date.now() - new Date(timestamp).getTime() <= DAYS_COUNTED * 86_400_000;

function Done({
  entries,
  loaded,
  error,
  onHistory,
}: {
  entries: HistoryEntryDto[];
  loaded: boolean;
  error: string | null;
  onHistory: () => void;
}) {
  // Counted when the list changes: a day more or less does not matter.
  const recent = useMemo(
    () => entries.filter((e) => e.status === "updated" && isRecent(e.timestamp)).length,
    [entries],
  );
  const shown = entries.slice(0, DONE_SHOWN);
  return (
    <Card
      title={t("home.doneTitle")}
      padded={false}
      actions={
        <>
          {recent > 0 && (
            <span className="text-sm text-muted">{tn("home.doneRecently", recent, { days: DAYS_COUNTED })}</span>
          )}
          {entries.length > 0 && (
            <Button size="sm" variant="ghost" onClick={onHistory} icon={<ArrowRight className="w-3.5 h-3.5 rtl:-scale-x-100" />}>
              {t("home.allHistory")}
            </Button>
          )}
        </>
      }
    >
      {shown.length === 0 ? (
        <p className="px-5 pb-4 text-sm text-muted">
          {error ?? t(loaded ? "home.doneNothing" : "history.loading")}
        </p>
      ) : (
        <ul className="divide-y divide-line border-t border-line">
          {shown.map((e, i) => (
            <li key={`${e.timestamp}-${i}`} className="flex items-start gap-4 px-5 py-2.5 text-sm">
              <OutcomeIcon status={e.status} />
              <div className="min-w-0 flex-1">
                <span className="text-fg"><bdi>{e.package}</bdi></span>
                {/* Windows Update has no versions, only "not there" and "there". */}
                {e.status === "updated" && e.from_version === "" && (
                  <span className="text-muted"> {t("history.fresh", { version: e.to_version })}</span>
                )}
                {e.status === "updated" && e.from_version !== "0" && e.from_version !== "" && (
                  <span className="text-muted">
                    {" "}
                    {t("home.versionJump", { from: e.from_version, to: e.to_version })}
                  </span>
                )}
                {e.status !== "updated" && e.detail && (
                  <span className="block text-muted break-words"><bdi>{e.detail}</bdi></span>
                )}
              </div>
              <span className="text-faint whitespace-nowrap tabular-nums">
                {formatRecent(e.timestamp)}
              </span>
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}

/** How many failures to spell out before pointing at History. */
const FAILURES_SHOWN = 3;

function OutcomeBanner({
  outcome,
  restorePoint,
  onHistory,
}: {
  outcome: FixOutcome;
  restorePoint: boolean;
  onHistory: () => void;
}) {
  const { updated, failures, skipped, cancelled, cleared, reboot, error } = outcome;
  const did = formatList([
    updated > 0 ? tn("outcome.installed", updated) : null,
    cleared > 0 ? t("outcome.cleared", { size: formatSize(cleared) }) : null,
  ].filter((x) => x !== null));

  const tone = error !== null ? "danger" : failures.length > 0 || cancelled ? "warning" : "success";
  const look = {
    danger: { box: "border-danger/30 bg-danger/10", icon: "text-danger" },
    warning: { box: "border-warning/30 bg-warning/10", icon: "text-warning" },
    success: { box: "border-success/30 bg-success/10", icon: "text-success" },
  }[tone];
  const title = t(
    error !== null
      ? "outcome.stopped"
      : cancelled
        ? "outcome.cancelled"
        : failures.length > 0
          ? "outcome.partial"
          : "outcome.done",
  );
  const Icon = tone === "success" ? CheckCircle2 : TriangleAlert;

  return (
    <div
      role={tone === "danger" ? "alert" : "status"}
      className={`rounded-xl border px-5 py-4 flex flex-wrap items-start gap-x-4 gap-y-2 ${look.box}`}
    >
      <Icon aria-hidden className={`w-5 h-5 flex-shrink-0 ${look.icon}`} />
      <div className="flex-1 min-w-[240px] text-sm text-fg">
        <p>
          <span className="font-semibold">
            {t("word.sentence", { text: did ? labelled(title, did) : title })}
          </span>
          {cancelled && skipped > 0 && ` ${tn("outcome.left", skipped)}`}
          {reboot && ` ${t("outcome.restart")}`}
        </p>
        {error !== null && <p className="mt-1 break-words">{error}</p>}
        {failures.length > 0 && (
          <ul className="mt-1.5 space-y-1">
            {failures.slice(0, FAILURES_SHOWN).map((f, i) => (
              <li key={`${f.name}-${i}`} className="break-words">
                {f.detail
                  ? t("outcome.failedBecause", { name: f.name, reason: saidOr(f.said, f.detail) })
                  : t("outcome.failed", { name: f.name })}
                <OpenProgramActions entry={f} restorePoint={restorePoint} />
              </li>
            ))}
            {failures.length > FAILURES_SHOWN && (
              <li>{tn("outcome.moreFailed", failures.length - FAILURES_SHOWN)}</li>
            )}
          </ul>
        )}
      </div>
      {failures.length > 0 && (
        <Button size="sm" onClick={onHistory}>
          {t("outcome.openHistory")}
        </Button>
      )}
    </div>
  );
}
