import { useCallback, useMemo, useState } from "react";
import {
  CheckCircle2,
  Download,
  Lock,
  LockOpen,
  Package,
  RefreshCw,
  TriangleAlert,
} from "lucide-react";
import * as api from "../api";
import { saidOr } from "../i18n/backend";
import { ExploitedBadge, ExploitedHoles } from "../components/ExploitedHoles";
import { ageOf, inOrder } from "../update-age";
import { UndoOutlook } from "../components/UndoOutlook";
import { useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  Checkbox,
  ConfirmBar,
  EmptyState,
  ErrorBar,
  PageHeader,
  VersionJump,
  WarningBar,
} from "../components/ui";
import { ApplyProgressView, ScanProgressView } from "../components/Progress";
import { DriverNote } from "../components/DriverNote";
import { FirmwareWarning } from "../components/FirmwareWarning";
import { OpenProgramActions, WaitedResults, WaitingUpdates } from "../components/OpenPrograms";
import { OutcomeIcon } from "../components/OutcomeIcon";
import { errorText, formatDate, formatSize, labelled } from "../format";
import { t, tn, type Key } from "../i18n";
import { hardwareGroupOf, isHardwareBackend } from "../hardware-backends";
import { isCancelled, nameList, sourceError } from "../scan-health";
import WindowsUpdateCard from "../components/WindowsUpdateCard";
import type { ApplyResultDto, Said, SkippedDto, UpdateDto } from "../types";

/** Short, friendly names for where an update comes from. */
const SOURCE_LABELS: Record<string, string> = {
  "nvidia-gpu": "NVIDIA",
  "windows-update": "Windows Update",
  "windows-drivers": "Windows Update",
  "windows-defender-update": "Windows Update",
  "windows-feature-update": "Windows Update",
  winget: "winget",
  msstore: "Store",
};

/** Not offered again after it was taken back, until it is released like a hold. */
const TAKEN_BACK = "reason.takenBack";

export default function Updates() {
  const { scan, apply, sysInfo, config, backends } = useStore();
  const [finished, setFinished] = useState<{
    result: ApplyResultDto;
    dryRun: boolean;
    cancelled: boolean;
  } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dryRun, setDryRun] = useState(false);
  // The choice for this one run; until it is made, the setting decides.
  const [restoreChoice, setRestoreChoice] = useState<boolean | null>(null);
  const restorePoint = restoreChoice ?? config.data?.restore_point ?? true;
  // The selection the firmware question was asked about. Any other selection
  // has not been asked about, which closes the question.
  const [confirmFor, setConfirmFor] = useState<string | null>(null);

  // Choices the user made, layered over each row's default, so updates that
  // appear in a later scan need no syncing of a selection set.
  const [choices, setChoices] = useState<Record<string, boolean>>({});

  const scanResult = useMemo(() => scan.data && inOrder(scan.data), [scan.data]);
  const actionable = useMemo(() => scanResult?.actionable ?? [], [scanResult]);
  /**
   * What is ticked without being asked: only what one-click care would install
   * too. Drivers, firmware, OS upgrades and developer packages are for a person
   * to choose, and so is anything whose source is not known (yet).
   */
  const preselected = useCallback(
    (u: UpdateDto) => {
      const source = backends.data.find((b) => b.kind === u.backend);
      return (
        source !== undefined &&
        !source.attended &&
        !source.developer &&
        hardwareGroupOf(u.backend) !== "firmware"
      );
    },
    [backends.data],
  );
  const isSelected = useCallback(
    (u: UpdateDto) => choices[key(u)] ?? preselected(u),
    [choices, preselected],
  );
  const selected = useMemo(() => actionable.filter(isSelected), [actionable, isSelected]);
  const selection = selected.map(key).join("|");
  const firmware = selected.some((u) => hardwareGroupOf(u.backend) === "firmware");
  const confirming = confirmFor !== null && confirmFor === selection;
  const sourceName = useCallback(
    (backend: string) =>
      (backend === "direct" ? t("source.publisher") : SOURCE_LABELS[backend]) ??
      backends.data.find((b) => b.kind === backend)?.name ?? backend,
    [backends.data],
  );

  const doScan = useCallback(async () => {
    setError(null);
    setFinished(null);
    await scan.refresh();
  }, [scan]);

  const install = async () => {
    setConfirmFor(null);
    setError(null);
    setFinished(null);
    try {
      const { result, cancelled } = await apply.run({
        updates: selected,
        dry_run: dryRun,
        restore_point: restorePoint,
      });
      setFinished({ result, dryRun, cancelled });
      if (!dryRun) setRestoreChoice(null);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const start = () => {
    if (selected.length === 0) return;
    if (firmware && !dryRun) setConfirmFor(selection);
    else void install();
  };

  const toggle = (u: UpdateDto) =>
    setChoices((prev) => ({ ...prev, [key(u)]: !isSelected(u) }));

  const allSelected = actionable.length > 0 && selected.length === actionable.length;
  const toggleAll = () =>
    setChoices((prev) => ({
      ...prev,
      ...Object.fromEntries(actionable.map((u) => [key(u), !allSelected])),
    }));

  /** Hold or release a package, and show it in the list without a new scan. */
  const changeHold = async (u: UpdateDto | SkippedDto, held: boolean) => {
    setError(null);
    try {
      const request = { backend: u.backend, id: nativeId(u) };
      await (held ? api.hold(request) : api.unhold(request));
      await config.reload();
    } catch (e) {
      setError(errorText(e));
      return;
    }
    const now = scan.data;
    if (!now) return;
    const { backend, id, name, installed, available } = u;
    const row: SkippedDto = {
      backend,
      id,
      name,
      installed,
      available,
      reason: (held ? HELD : RELEASED).en,
      said: held ? HELD : RELEASED,
    };
    const isRow = (x: { backend: string; id: string }) => x.backend === backend && x.id === id;
    scan.set({
      ...now,
      actionable: now.actionable.filter((x) => !isRow(x)),
      skipped: [...now.skipped.filter((x) => !isRow(x)), row],
    });
  };

  const info = sysInfo.data;
  // Until the first source has found something.
  const firstScanRunning = scan.loading && scanResult === null;
  const isOld = (backend: string) => scan.loading && !scan.asked.has(backend);
  const health = scan.health;
  const unanswered = health.state === "partial" || health.state === "failed" ? health.failed : [];
  const unansweredNames = unanswered.map((f) => sourceName(f.backend));
  const retry = (
    <Button
      size="sm"
      onClick={() => void doScan()}
      busy={scan.loading}
      disabled={apply.running}
      icon={<RefreshCw className="w-3.5 h-3.5" />}
    >
      {t("action.tryAgain")}
    </Button>
  );
  // Windows Update entries have their own card; the generic skipped list is
  // what remains.
  const otherSkipped = (scanResult?.skipped ?? []).filter(
    (s) => !s.backend.startsWith("windows-"),
  );

  return (
    <>
      <PageHeader
        title={t("updates.title")}
        subtitle={t("updates.subtitle")}
        actions={
          <Button
            onClick={() => void doScan()}
            busy={scan.loading}
            disabled={apply.running}
            icon={<RefreshCw className="w-4 h-4" />}
          >
            {t(scan.loading ? "action.checking" : "action.checkAgain")}
          </Button>
        }
      />

      {error && <ErrorBar message={error} />}
      {health.state === "failed" && !scan.loading && (
        <ErrorBar
          action={retry}
          message={
            <>
              {t("updates.failed", { error: health.error })}
              {scan.error !== null && scanResult !== null && scan.loadedAt !== null && (
                <> {t("updates.oldList", { when: formatDate(scan.loadedAt) })}</>
              )}
            </>
          }
        />
      )}

      {/* A source that errors out is not the same as one without updates. */}
      {unanswered.length > 0 && !scan.loading && (
        <WarningBar
          action={health.state === "partial" ? retry : undefined}
          message={
            <details>
              <summary className="cursor-pointer">
                {unanswered.every(isCancelled)
                  ? t("updates.cancelledBefore", { names: nameList(unansweredNames) })
                  : t("updates.incomplete", { names: nameList(unansweredNames) })}
              </summary>
              <ul className="mt-2 space-y-1 text-muted">
                {unanswered.map((f) => (
                  <li key={f.backend} className="text-xs break-words selectable">
                    {labelled(sourceName(f.backend), sourceError(f))}
                  </li>
                ))}
              </ul>
            </details>
          }
        />
      )}

      {scan.loading && (
        <Card>
          {firstScanRunning && (
            <EmptyState
              icon={<RefreshCw className="animate-spin text-accent" />}
              title={t("updates.checkingAll")}
              hint={t("updates.checkingHint")}
            />
          )}
          <ScanProgressView />
        </Card>
      )}

      <ApplyProgressView />

      <WaitingUpdates />
      <WaitedResults shown={finished?.result.entries ?? []} />

      {finished && <ApplyResults {...finished} restorePoint={restorePoint} />}

      {scanResult && <ExploitedHoles scan={scanResult} />}

      {scanResult && actionable.length > 0 && (
        <Card padded={false}>
          <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-4 border-b border-line">
            <div>
              <h2 className="text-[15px] font-semibold">
                {tn("care.updates", actionable.length)}
              </h2>
              <p className="text-sm text-muted">
                {t("updates.verified")}
              </p>
            </div>
            <div className="flex items-center gap-4">
              <label className="flex items-center gap-2 text-sm text-muted cursor-pointer">
                <Checkbox label={t("updates.dryRun")} checked={dryRun} onChange={setDryRun} />
                {t("updates.dryRun")}
              </label>
              {info?.platform === "windows" && (
                <label
                  className="flex items-center gap-2 text-sm text-muted cursor-pointer"
                  title={t("updates.restoreHint")}
                >
                  <Checkbox
                    label={t("updates.restoreFirst")}
                    checked={restorePoint}
                    onChange={setRestoreChoice}
                  />
                  {t("updates.restorePoint")}
                </label>
              )}
              <Button
                variant="primary"
                onClick={start}
                busy={apply.running}
                disabled={
                  scan.loading || confirming || health.state === "failed" || selected.length === 0
                }
                icon={<Download className="w-4 h-4" />}
              >
                {apply.running
                  ? t("action.installing")
                  : t(dryRun ? "updates.simulateN" : "action.installN", { n: selected.length })}
              </Button>
            </div>
          </div>
          {!confirming && !dryRun && (
            <DriverNote selected={selected} className="px-5 py-3 border-b border-line" />
          )}
          {confirming && (
            <div className="px-5 py-4 border-b border-line">
              <ConfirmBar
                message={<FirmwareWarning />}
                confirmLabel={t("firmware.confirm", { n: selected.length })}
                onConfirm={() => void install()}
                onCancel={() => setConfirmFor(null)}
              />
            </div>
          )}

          <UndoOutlook selected={selected} />

          {/* The name takes what the other columns leave, but never less than
              can be read: in a small window they give way instead. */}
          <div className="@container">
          <table className="w-full text-sm">
            <thead>
              <tr className="text-start text-xs text-faint">
                <th className="py-2.5 ps-5 pe-3">
                  <Checkbox
                    label={t(allSelected ? "updates.deselectAll" : "updates.selectAll")}
                    checked={allSelected}
                    onChange={toggleAll}
                  />
                </th>
                <th className="py-2.5 font-medium">{t("col.name")}</th>
                <th className="py-2.5 font-medium">{t("col.source")}</th>
                <th className="py-2.5 font-medium">{t("col.version")}</th>
                <th className="hidden @2xl:table-cell py-2.5 pe-4 font-medium text-end">{t("col.size")}</th>
                <th className="py-2.5 pe-5">
                  <span className="sr-only">{t("updates.hold")}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {actionable.map((u) => {
                const checked = isSelected(u);
                return (
                  <tr
                    key={key(u)}
                    onClick={() => toggle(u)}
                    className="border-t border-line cursor-pointer transition-colors hover:bg-raised/50"
                  >
                    <td className="py-3 ps-5 pe-3" onClick={(e) => e.stopPropagation()}>
                      <Checkbox
                        label={t("updates.include", { name: u.name })}
                        checked={checked}
                        onChange={() => toggle(u)}
                      />
                    </td>
                    <td
                      className={`py-3 pe-4 w-2/5 max-w-0 min-w-44 truncate ${checked ? "font-medium text-fg" : "text-muted"}`}
                      title={u.name}
                    >
                      <bdi>{u.name}</bdi>
                      {ageOf(u) && <span className="block text-xs font-normal text-faint truncate">{ageOf(u)}</span>}
                      {isOld(u.backend) && (
                        <span className="block text-xs font-normal text-faint">{t("updates.fromBefore")}</span>
                      )}
                    </td>
                    <td className="py-3 pe-4">
                      <span className="inline-flex flex-wrap gap-1.5">
                        <Badge>{sourceName(u.backend)}</Badge>
                        {(u.exploited?.length ?? 0) > 0 && <ExploitedBadge />}
                        <KindBadge
                          backend={u.backend}
                          attended={backends.data.find((b) => b.kind === u.backend)?.attended}
                          developer={backends.data.find((b) => b.kind === u.backend)?.developer}
                        />
                      </span>
                    </td>
                    <td className="py-3 pe-4 @3xl:whitespace-nowrap">
                      <VersionJump from={u.installed} to={u.available} quiet={!checked} />
                    </td>
                    <td className="hidden @2xl:table-cell py-3 pe-4 text-end text-muted tabular-nums whitespace-nowrap">
                      {u.size_bytes ? formatSize(u.size_bytes) : "-"}
                    </td>
                    <td className="py-3 pe-5 text-end" onClick={(e) => e.stopPropagation()}>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={apply.running || scan.loading}
                        aria-label={t("updates.holdName", { name: u.name })}
                        title={t("updates.holdHint")}
                        icon={<Lock className="w-3.5 h-3.5" />}
                        onClick={() => void changeHold(u, true)}
                      >
                        <span className="hidden @3xl:inline">{t("updates.hold")}</span>
                      </Button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          </div>
        </Card>
      )}

      {/* Above the generic skipped list, because on an unelevated run every
          Windows update is "skipped" and would disappear into it. */}
      {scanResult && (
        <WindowsUpdateCard scan={scanResult} elevated={info?.elevated ?? false} />
      )}

      {scanResult && otherSkipped.length > 0 && (
        <Card
          title={tn("updates.heldBack", otherSkipped.length)}
          description={t("updates.heldBackHint")}
          padded={false}
        >
          <ul className="divide-y divide-line border-t border-line">
            {otherSkipped.map((s, i) => (
              <li
                key={`${s.backend}:${s.id}:${i}`}
                className="flex items-center justify-between gap-4 px-5 py-3"
              >
                <span className="flex-1 min-w-0 text-sm">
                  <span className="block truncate text-fg" title={s.name}><bdi>{s.name}</bdi></span>
                  <span className="block text-muted">{saidOr(s.said, s.reason)}</span>
                  {(s.exploited?.length ?? 0) > 0 && <ExploitedBadge />}
                  {isOld(s.backend) && (
                    <span className="block text-xs text-faint">{t("updates.fromBefore")}</span>
                  )}
                </span>
                {s.installed && s.available && s.available !== "1" && (
                  <VersionJump from={s.installed} to={s.available} quiet />
                )}
                {s.said?.id === HELD.id || s.said?.id === TAKEN_BACK ? (
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={apply.running || scan.loading}
                    aria-label={t("updates.releaseName", { name: s.name })}
                    icon={<LockOpen className="w-3.5 h-3.5" />}
                    onClick={() => void changeHold(s, false)}
                  >
                    {t("updates.release")}
                  </Button>
                ) : (
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={apply.running || scan.loading}
                    aria-label={t("updates.holdName", { name: s.name })}
                    title={t("updates.holdHint")}
                    icon={<Lock className="w-3.5 h-3.5" />}
                    onClick={() => void changeHold(s, true)}
                  >
                    {t("updates.hold")}
                  </Button>
                )}
              </li>
            ))}
          </ul>
        </Card>
      )}

      {scanResult && scanResult.total === 0 && !scan.loading && health.state === "complete" && (
        <Card>
          <EmptyState
            icon={<CheckCircle2 className="text-success" />}
            title={t("updates.upToDate")}
            hint={
              config.data && config.data.scan_interval_hours > 0
                ? tn("updates.checksEvery", config.data.scan_interval_hours)
                : t("updates.checksOnAsk")
            }
          />
        </Card>
      )}

      {/* Nothing found by the sources that answered is not "up to date". */}
      {scanResult && scanResult.total === 0 && !scan.loading && health.state === "partial" && (
        <Card>
          <EmptyState
            icon={<TriangleAlert className="text-warning" />}
            title={t("updates.partialTitle")}
            hint={tn("updates.partialHint", unansweredNames.length, { names: nameList(unansweredNames) })}
            action={retry}
          />
        </Card>
      )}

      {!scanResult && !scan.loading && !scan.error && (
        <Card>
          <EmptyState
            icon={<Package />}
            title={t("updates.noScan")}
            hint={t("updates.noScanHint")}
          />
        </Card>
      )}
    </>
  );
}

/** What the command layer says of a hold. */
const HELD: Said = { id: "reason.held", args: {}, en: "held by policy" };
/** Said here, not by the command layer. */
const RELEASED: Said = {
  id: "reason.released",
  args: {},
  en: "released, offered again after the next scan",
};

function key(u: UpdateDto): string {
  return `${u.backend}:${u.id}`;
}

/**
 * The id a hold is stored under. A scan reports the full `backend:id`, the
 * hold commands take the two apart.
 */
function nativeId(u: { backend: string; id: string }): string {
  const prefix = `${u.backend}:`;
  return u.id.startsWith(prefix) ? u.id.slice(prefix.length) : u.id;
}

/** Why a row is not ticked by itself. */
function KindBadge({
  backend,
  attended,
  developer,
}: {
  backend: string;
  attended?: boolean;
  developer?: boolean;
}) {
  if (hardwareGroupOf(backend) === "firmware") return <Badge tone="warning">{t("kind.firmware")}</Badge>;
  if (attended) return <Badge>{t(isHardwareBackend(backend) ? "kind.driver" : "kind.system")}</Badge>;
  if (developer) return <Badge>{t("kind.developer")}</Badge>;
  return null;
}

function ApplyResults({
  result,
  dryRun,
  cancelled,
  restorePoint,
}: {
  result: ApplyResultDto;
  dryRun: boolean;
  cancelled: boolean;
  restorePoint: boolean;
}) {
  const title: Key = cancelled
    ? "result.cancelled"
    : dryRun
      ? "result.dryRun"
      : result.failed > 0
        ? "result.partial"
        : "result.finished";
  return (
    <Card
      title={t(title)}
      description={
        <span className="flex flex-wrap gap-x-4 gap-y-1">
          <span className="text-success">{tn("result.updated", result.updated)}</span>
          {result.failed > 0 && <span className="text-danger">{tn("result.failed", result.failed)}</span>}
          {result.skipped > 0 && <span>{tn("result.skipped", result.skipped)}</span>}
          {result.reboot_required && (
            <span className="text-warning">{t("result.restart")}</span>
          )}
        </span>
      }
      padded={false}
    >
      {result.entries.length > 0 && (
        <ul className="divide-y divide-line border-t border-line">
          {result.entries.map((e, i) => (
            <li key={`${e.name}-${i}`} className="px-5 py-3 text-sm">
              <div className="flex items-start gap-3">
                <OutcomeIcon status={e.status} />
                <span className="flex-1 text-fg"><bdi>{e.name}</bdi></span>
                {e.detail && (
                  <span className="text-muted max-w-[55%] text-end break-words selectable">
                    <bdi>{saidOr(e.said, e.detail)}</bdi>
                  </span>
                )}
              </div>
              <OpenProgramActions entry={e} restorePoint={restorePoint} />
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}
