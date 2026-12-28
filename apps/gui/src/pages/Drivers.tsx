import { useMemo, useState } from "react";
import {
  AlertTriangle,
  Archive,
  CheckCircle2,
  Download,
  RefreshCw,
  RotateCcw,
  Wrench,
} from "lucide-react";
import * as api from "../api";
import { said, saidOr } from "../i18n/backend";
import { useOnDemand, useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  Checkbox,
  ConfirmBar,
  EmptyState,
  ErrorBar,
  InfoBar,
  PageHeader,
  SuccessBar,
  VersionJump,
  WarningBar,
} from "../components/ui";
import { errorText, formatDate, formatList, formatSize, joinSentences, labelled } from "../format";
import { t, tn, type Key } from "../i18n";
import { GROUP_LABELS, hardwareGroupOf, isHardwareBackend } from "../hardware-backends";
import type { ApplyResultDto, ComponentStatus, DriverRestoreDto, UpdateDto } from "../types";
import { ApplyProgressView, ScanProgressView } from "../components/Progress";
import { DriverNote } from "../components/DriverNote";
import { FirmwareWarning } from "../components/FirmwareWarning";
import { OptionalDrivers } from "../components/OptionalDrivers";
import { OutcomeIcon } from "../components/OutcomeIcon";
import { sourceError } from "../scan-health";

export default function Drivers() {
  const { scan, apply, sysInfo, backends } = useStore();
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<ApplyResultDto | null>(null);
  const [deselected, setDeselected] = useState<Set<string>>(new Set());
  // The selection the firmware question was asked about; a different one has
  // not been asked about, which closes the question.
  const [confirmFor, setConfirmFor] = useState<string | null>(null);

  const info = sysInfo.data;
  const elevated = info?.elevated ?? false;
  const windows = (info?.platform ?? "windows") === "windows";

  const updates = useMemo(
    () => (scan.data?.actionable ?? []).filter((u) => isHardwareBackend(u.backend)),
    [scan.data],
  );
  const waiting = useMemo(
    () => (scan.data?.skipped ?? []).filter((s) => isHardwareBackend(s.backend)),
    [scan.data],
  );
  const failures = useMemo(
    () => (scan.data?.failed_backends ?? []).filter((f) => isHardwareBackend(f.backend)),
    [scan.data],
  );
  const scanFailed = scan.health.state === "failed";
  // Failures of sources that carry no drivers do not matter on this page.
  const allChecked = !scanFailed && scan.health.state !== "unknown" && failures.length === 0;
  const selected = useMemo(
    () => updates.filter((u) => !deselected.has(key(u))),
    [updates, deselected],
  );
  const selectedHasFirmware = selected.some((u) => hardwareGroupOf(u.backend) === "firmware");
  const selection = selected.map(key).join("|");
  const confirming = confirmFor !== null && confirmFor === selection;

  const toggle = (u: UpdateDto) =>
    setDeselected((prev) => {
      const next = new Set(prev);
      const k = key(u);
      if (next.has(k)) next.delete(k);
      else next.add(k);
      return next;
    });

  const install = async () => {
    setConfirmFor(null);
    setError(null);
    setResult(null);
    try {
      const { result: r } = await apply.run({
        updates: selected,
        dry_run: false,
        // Hardware changes are the ones you most want to be able to roll back.
        restore_point: true,
      });
      setResult(r);
    } catch (e) {
      setError(errorText(e));
    }
  };

  const start = () => {
    if (selected.length === 0) return;
    if (selectedHasFirmware) setConfirmFor(selection);
    else void install();
  };

  return (
    <>
      <PageHeader
        title={t("nav.drivers")}
        subtitle={t("drivers.subtitle")}
        actions={
          <Button
            onClick={() => void scan.refresh()}
            busy={scan.loading}
            disabled={apply.running}
            icon={<RefreshCw className="w-4 h-4" />}
          >
            {t("action.checkAgain")}
          </Button>
        }
      />

      {windows && !elevated && (
        <InfoBar message={joinSentences([t("driverBackup.needsAdmin"), t("drivers.needsAdmin")])} />
      )}

      {scanFailed && !scan.loading && scan.health.state === "failed" && (
        <ErrorBar
          message={t("drivers.failed", { error: scan.health.error })}
          action={
            <Button
              size="sm"
              onClick={() => void scan.refresh()}
              icon={<RefreshCw className="w-3.5 h-3.5" />}
            >
              {t("action.tryAgain")}
            </Button>
          }
        />
      )}
      {failures.length > 0 && !scan.loading && (
        <WarningBar
          message={
            <>
              {tn("drivers.sourcesFailed", failures.length)}{" "}
              <span className="text-xs">
                {failures
                  .map(
                    (f) =>
                      labelled(backends.data.find((b) => b.kind === f.backend)?.name ?? f.backend, sourceError(f)),
                  )
                  .join(" · ")}
              </span>
            </>
          }
        />
      )}

      {error && <ErrorBar message={error} />}

      <ApplyProgressView />

      {result && (
        <Card
          title={
            t(result.failed > 0 ? "result.partial" : "result.finished")
          }
          description={[
            tn("result.updated", result.updated),
            tn("result.failed", result.failed),
            result.skipped > 0 ? tn("result.skipped", result.skipped) : null,
            result.reboot_required ? t("result.restart") : null,
          ]
            .filter(Boolean)
            .join(" · ")}
          padded={false}
        >
          <ul className="divide-y divide-line border-t border-line">
            {result.entries.map((e, i) => (
              <li key={`${e.name}-${i}`} className="flex items-start gap-3 px-5 py-3 text-sm">
                <OutcomeIcon status={e.status} />
                <span className="flex-1"><bdi>{e.name}</bdi></span>
                <span className="text-muted text-end max-w-[55%] break-words"><bdi>{saidOr(e.said, e.detail)}</bdi></span>
              </li>
            ))}
          </ul>
        </Card>
      )}

      <Card
        title={t("drivers.updates")}
        description={t("drivers.updatesHint")}
        padded={false}
        actions={
          updates.length > 0 ? (
            <Button
              variant="primary"
              onClick={start}
              busy={apply.running}
              disabled={scan.loading || scanFailed || confirming || selected.length === 0}
              icon={<Download className="w-4 h-4" />}
            >
              {apply.running
                ? t("action.installing")
                : t("action.installN", { n: selected.length })}
            </Button>
          ) : undefined
        }
      >
        {!confirming && <DriverNote selected={selected} className="px-5 pb-4" />}
        {confirming && (
          <div className="px-5 pb-4">
            <ConfirmBar
              message={<FirmwareWarning />}
              confirmLabel={t("firmware.confirm", { n: selected.length })}
              onConfirm={() => void install()}
              onCancel={() => setConfirmFor(null)}
            />
          </div>
        )}
        {scan.loading && (
          <div className="px-5 pb-4">
            <ScanProgressView />
          </div>
        )}
        {updates.length === 0 && waiting.length === 0 ? (
          <div className="border-t border-line">
            <EmptyState
              icon={
                scan.loading ? (
                  <RefreshCw className="animate-spin text-accent" />
                ) : allChecked ? (
                  <CheckCircle2 className="text-success" />
                ) : (
                  <AlertTriangle className="text-warning" />
                )
              }
              title={t(
                scan.loading
                  ? "drivers.checking"
                  : allChecked
                    ? "drivers.none"
                    : scan.health.state === "unknown"
                      ? "home.unknown"
                      : "drivers.partial",
              )}
              hint={
                scan.loading
                  ? undefined
                  : allChecked
                    ? t("drivers.noneHint")
                    : t("drivers.partialHint")
              }
            />
          </div>
        ) : (
          <ul className="divide-y divide-line border-t border-line">
            {updates.map((u) => {
              const group = hardwareGroupOf(u.backend);
              const checked = !deselected.has(key(u));
              return (
                <li key={key(u)} className="flex items-center gap-3 px-5 py-3 text-sm">
                  <Checkbox label={t("updates.include", { name: u.name })} checked={checked} onChange={() => toggle(u)} />
                  <span className="flex-1 min-w-0 truncate font-medium" title={u.name}>
                    <bdi>{u.name}</bdi>
                    {scan.loading && !scan.asked.has(u.backend) && (
                      <span className="block text-xs font-normal text-faint">{t("updates.fromBefore")}</span>
                    )}
                  </span>
                  {group && (
                    <Badge tone={group === "firmware" ? "warning" : "neutral"}>
                      {t(GROUP_LABELS[group])}
                    </Badge>
                  )}
                  <VersionJump from={u.installed} to={u.available} />
                </li>
              );
            })}
            {waiting.map((s, i) => (
              <li key={`${s.backend}:${s.id}:${i}`} className="flex items-center gap-3 px-5 py-3 text-sm">
                <span className="w-4" />
                <span className="flex-1 min-w-0">
                  <span className="block truncate text-muted" title={s.name}><bdi>{s.name}</bdi></span>
                  <span className="block text-faint">{saidOr(s.said, s.reason)}</span>
                </span>
                {s.installed && s.available && s.available !== "1" && (
                  <VersionJump from={s.installed} to={s.available} />
                )}
              </li>
            ))}
          </ul>
        )}
      </Card>

      {windows && <OptionalDrivers elevated={elevated} />}
      <DeviceProblems />
      {windows && <Runtimes elevated={elevated} />}
      {windows && <DriverBackups elevated={elevated} />}
    </>
  );
}

function key(u: UpdateDto) {
  return `${u.backend}:${u.id}`;
}

function DeviceProblems() {
  const { devices } = useStore();
  return (
    <Card
      title={t("devices.title")}
      description={t("devices.hint")}
      padded={false}
      actions={
        <Button
          size="sm"
          variant="ghost"
          onClick={() => void devices.refresh()}
          busy={devices.loading}
          icon={<RefreshCw className="w-3.5 h-3.5" />}
        >
          {t("action.checkAgain")}
        </Button>
      }
    >
      {devices.error && (
        <div className="px-5 pb-4">
          <ErrorBar message={t("devices.failed", { error: devices.error })} />
        </div>
      )}
      {devices.data.length === 0 ? (
        devices.error === null && (
          <div className="border-t border-line px-5 py-4 text-sm text-muted flex items-center gap-2">
            {devices.loadedAt === null ? (
              t("devices.checking")
            ) : (
              <>
                <CheckCircle2 aria-hidden className="w-4 h-4 text-success" />
                {t("devices.fine")}
              </>
            )}
          </div>
        )
      ) : (
        <ul className="divide-y divide-line border-t border-line">
          {devices.data.map((d) => (
            <li key={d.deviceId} className="px-5 py-4">
              <div className="flex items-center gap-2">
                <AlertTriangle aria-hidden className="w-4 h-4 text-warning flex-shrink-0" />
                <span className="text-sm font-medium text-fg"><bdi>{d.name || t("devices.unnamed")}</bdi></span>
                <Badge>{d.class || t("devices.device")}</Badge>
                <span className="text-xs text-faint ms-auto">{t("devices.code", { code: String(d.code) })}</span>
              </div>
              <p className="text-sm text-muted mt-1.5 ms-6">{saidOr(d.meaningSaid, d.meaning)}</p>
              <p className="text-sm text-fg mt-0.5 ms-6">{saidOr(d.suggestionSaid, d.suggestion)}</p>
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}

const STATE_BADGE: Record<ComponentStatus["state"], { tone: "success" | "warning" | "danger" | "neutral"; label: Key }> = {
  installed: { tone: "success", label: "runtime.installed" },
  outdated: { tone: "warning", label: "runtime.outdated" },
  missing: { tone: "neutral", label: "runtime.missing" },
  "out-of-support": { tone: "danger", label: "runtime.unsupported" },
};

function Runtimes({ elevated }: { elevated: boolean }) {
  const { components } = useStore();
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);

  const install = async (c: ComponentStatus) => {
    setBusy(c.id);
    setMessage(null);
    try {
      const text = await api.componentInstall(c.id);
      setMessage({ ok: true, text });
      await components.reload();
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    } finally {
      setBusy(null);
    }
  };

  return (
    <Card
      title={t("runtime.title")}
      description={t("runtime.hint")}
      padded={false}
    >
      {message && (
        <div className="px-5 pb-4">
          {message.ok ? <SuccessBar message={message.text} /> : <ErrorBar message={message.text} />}
        </div>
      )}
      {components.error && (
        <div className="px-5 pb-4">
          <ErrorBar
            message={t("runtime.failed", { error: components.error })}
            action={
              <Button
                size="sm"
                busy={components.loading}
                onClick={() => void components.refresh()}
                icon={<RefreshCw className="w-3.5 h-3.5" />}
              >
                {t("action.tryAgain")}
              </Button>
            }
          />
        </div>
      )}
      <ul className="divide-y divide-line border-t border-line">
        {components.loadedAt === null && components.error === null && (
          <li className="px-5 py-4 text-sm text-muted">{t("runtime.checking")}</li>
        )}
        {components.data.map((c) => {
          const badge = STATE_BADGE[c.state];
          const action =
            c.state === "outdated"
              ? t("runtime.update")
              : t(c.state === "missing" ? "runtime.install" : "runtime.repair");
          return (
            <li key={c.id} className="flex items-center gap-4 px-5 py-3.5">
              <div className="flex-1 min-w-0">
                <div className="flex items-center gap-2">
                  <span className="text-sm font-medium text-fg"><bdi>{c.name}</bdi></span>
                  <Badge tone={badge.tone}>{t(badge.label)}</Badge>
                </div>
                <p className="text-sm text-muted mt-0.5"><bdi>{saidOr(c.said, c.note)}</bdi></p>
              </div>
              {c.state === "outdated" && c.installed && c.latest ? (
                <VersionJump from={c.installed} to={c.latest} />
              ) : (
                <span className="font-mono text-[13px] text-muted whitespace-nowrap selectable">
                  {c.installed ?? ""}
                </span>
              )}
              {c.installable && (
                <Button
                  size="sm"
                  variant={c.state === "installed" ? "ghost" : "secondary"}
                  busy={busy === c.id}
                  disabled={!elevated || (busy !== null && busy !== c.id)}
                  title={elevated ? undefined : t("word.needsAdmin")}
                  icon={c.state === "installed" ? <Wrench className="w-3.5 h-3.5" /> : <Download className="w-3.5 h-3.5" />}
                  onClick={() => void install(c)}
                >
                  {action}
                </Button>
              )}
            </li>
          );
        })}
      </ul>
    </Card>
  );
}

function DriverBackups({ elevated }: { elevated: boolean }) {
  const { driverBackups } = useStore();
  useOnDemand(driverBackups);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);
  const [confirmRestore, setConfirmRestore] = useState<string | null>(null);
  const [restored, setRestored] = useState<{ id: string; report: DriverRestoreDto } | null>(null);

  const run = async (label: string, work: () => Promise<{ ok: boolean; text: string } | null>) => {
    setBusy(label);
    setMessage(null);
    setRestored(null);
    try {
      setMessage(await work());
      await driverBackups.reload();
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    } finally {
      setBusy(null);
    }
  };

  const backupNow = () =>
    run("backup", async () => {
      const b = await api.driverBackupCreate(t("driverBackup.reason"));
      return {
        // A backup with holes in it is not a success.
        ok: b.complete,
        text: joinSentences([
          tn("driverBackup.saved", b.package_count, { size: formatSize(b.size_bytes) }),
          b.complete ? "" : t("driverBackup.holes"),
        ]),
      };
    });

  const restore = (id: string) => {
    setConfirmRestore(null);
    void run(`restore:${id}`, async () => {
      setRestored({ id, report: await api.driverBackupRestore(id) });
      return null;
    });
  };

  const removeOther = (id: string, pkg: string) =>
    void run(`remove:${id}`, async () => {
      setRestored({ id, report: await api.driverBackupRemoveNewer(id, pkg) });
      return null;
    });

  return (
    <Card
      title={t("driverBackup.title")}
      description={t("driverBackup.hint")}
      padded={false}
      actions={
        <Button
          size="sm"
          onClick={() => void backupNow()}
          busy={busy === "backup"}
          disabled={!elevated || (busy !== null && busy !== "backup")}
          title={elevated ? undefined : t("word.needsAdmin")}
          icon={<Archive className="w-3.5 h-3.5" />}
        >
          {t("driverBackup.now")}
        </Button>
      }
    >
      {message && (
        <div className="px-5 pb-4">
          {message.ok ? <SuccessBar message={message.text} /> : <ErrorBar message={message.text} />}
        </div>
      )}
      {restored && (
        <div className="px-5 pb-4">
          <RestoreOutcome
            key={restored.id}
            report={restored.report}
            disabled={!elevated || busy !== null}
            onRemove={(pkg) => removeOther(restored.id, pkg)}
          />
        </div>
      )}
      {driverBackups.error && (
        <div className="px-5 pb-4">
          <ErrorBar message={t("driverBackup.failed", { error: driverBackups.error })} />
        </div>
      )}
      {driverBackups.data.length === 0 ? (
        driverBackups.error === null && (
          <div className="border-t border-line px-5 py-4 text-sm text-muted">
            {t(driverBackups.loadedAt === null ? "driverBackup.reading" : "driverBackup.none")}
          </div>
        )
      ) : (
        <ul className="divide-y divide-line border-t border-line">
          {driverBackups.data.map((b) => (
            <li key={b.id} className="px-5 py-3.5">
              <div className="flex items-center gap-4">
                <div className="flex-1 min-w-0">
                  <div className="text-sm font-medium text-fg">{formatDate(b.created_at)}</div>
                  <div className="text-sm text-muted">
                    {tn("word.packages", b.package_count)} · {formatSize(b.size_bytes)} · <bdi>{saidOr(b.said, b.reason)}</bdi>
                    {!b.complete && ` · ${t("driverBackup.incomplete")}`}
                  </div>
                  {b.not_restorable && (
                    <div className="text-sm text-muted mt-0.5 break-words selectable">{said(b.not_restorable)}</div>
                  )}
                </div>
                {!b.not_restorable && (
                  <Button
                    size="sm"
                    variant="ghost"
                    busy={busy === `restore:${b.id}` || busy === `remove:${b.id}`}
                    disabled={!elevated || busy !== null || confirmRestore === b.id}
                    title={elevated ? undefined : t("word.needsAdmin")}
                    aria-label={t("driverBackup.restoreOf", { when: formatDate(b.created_at) })}
                    icon={<RotateCcw className="w-3.5 h-3.5" />}
                    onClick={() => setConfirmRestore(b.id)}
                  >
                    {t("action.restore")}
                  </Button>
                )}
              </div>
              {confirmRestore === b.id && (
                <ConfirmBar
                  className="mt-3"
                  message={joinSentences([t("driverBackup.ask"), t("firmware.noWayBack")])}
                  confirmLabel={t("driverBackup.confirm")}
                  onConfirm={() => restore(b.id)}
                  onCancel={() => setConfirmRestore(null)}
                />
              )}
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}

/** Which driver the devices use after a restore, and the way on where another one won. */
function RestoreOutcome({
  report: r,
  disabled,
  onRemove,
}: {
  report: DriverRestoreDto;
  disabled: boolean;
  onRemove: (pkg: string) => void;
}) {
  const [asking, setAsking] = useState<string | null>(null);
  const others = [...new Set(r.kept.map((k) => k.removable))];
  const text = joinSentences([
    r.restored.length > 0 ? tn("driverBackup.restored", r.restored.length) : "",
    r.already_current.length > 0 ? tn("driverBackup.current", r.already_current.length) : "",
    r.after_restart.length > 0 ? t("driverBackup.afterRestart", { n: r.after_restart.length }) : "",
    r.unused.length > 0 ? t("driverBackup.unused", { n: r.unused.length }) : "",
    r.reboot_required ? t("word.sentence", { text: t("result.restart") }) : "",
  ]);
  const settled = r.restored.length + r.already_current.length > 0 && r.after_restart.length === 0;
  return (
    <div className="space-y-3">
      {r.failed.length > 0 && (
        <ErrorBar message={t("driverBackup.notRestored", { names: formatList(r.failed) })} />
      )}
      {others.map((pkg) => (
        <div key={pkg ?? ""}>
          <WarningBar
            message={
              <>
                {r.kept
                  .filter((k) => k.removable === pkg)
                  .map((k, i) => (
                    <span key={i} className="block">{said(k.said)}</span>
                  ))}
                {pkg === null && <span className="block">{t("driverBackup.cannotRemove")}</span>}
                {pkg !== null && asking !== pkg && (
                  <Button size="sm" className="mt-2" disabled={disabled} onClick={() => setAsking(pkg)}>
                    {t("driverBackup.remove", { package: pkg })}
                  </Button>
                )}
              </>
            }
          />
          {pkg !== null && asking === pkg && (
            <ConfirmBar
              className="mt-3"
              message={t("driverBackup.removeAsk", { package: pkg })}
              confirmLabel={t("driverBackup.remove", { package: pkg })}
              onConfirm={() => onRemove(pkg)}
              onCancel={() => setAsking(null)}
            />
          )}
        </div>
      ))}
      {text && (settled ? <SuccessBar message={text} /> : <InfoBar message={text} />)}
    </div>
  );
}
