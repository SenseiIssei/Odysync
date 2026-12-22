import { useId, useMemo, useState } from "react";
import {
  AlertTriangle,
  Bug,
  CheckCircle2,
  Circle,
  CircleHelp,
  Eye,
  Loader2,
  Network,
  RefreshCw,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Siren,
  Wrench,
} from "lucide-react";
import * as api from "../api";
import { useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  ConfirmBar,
  EmptyState,
  ErrorBar,
  InfoBar,
  PageHeader,
  SuccessBar,
  WarningBar,
} from "../components/ui";
import { errorText, formatDate, formatSeconds, labelled } from "../format";
import { t, tn, type Key } from "../i18n";
import type { Remediation, SecurityFinding, Severity } from "../types";

const SECTION_LABELS: Record<string, Key> = {
  defender: "check.defender",
  persistence: "security.persistence",
  integrity: "security.integrity",
  network: "security.network",
  posture: "security.posture",
};

const ALL_SECTIONS = ["defender", "persistence", "integrity", "network", "posture"];

/** Severities that describe something wrong, as opposed to something noted. */
const ACTIONABLE: Severity[] = ["critical", "high", "medium", "low"];
const SEVERITY_ORDER: Severity[] = [...ACTIONABLE, "info"];

const SEVERITY: Record<Severity, { tone: "danger" | "warning" | "info" | "neutral"; label: Key }> = {
  critical: { tone: "danger", label: "severity.critical" },
  high: { tone: "danger", label: "severity.high" },
  medium: { tone: "warning", label: "severity.medium" },
  low: { tone: "info", label: "severity.low" },
  // Deliberately not alarming: these are normal things worth being able to
  // see (your own apps, games, Spotify), not suspected malware.
  info: { tone: "neutral", label: "severity.info" },
};

const CATEGORY_ICON: Record<string, React.ReactNode> = {
  malware: <Bug className="w-4 h-4" />,
  persistence: <Siren className="w-4 h-4" />,
  network: <Network className="w-4 h-4" />,
  posture: <ShieldCheck className="w-4 h-4" />,
  integrity: <Eye className="w-4 h-4" />,
  account: <Shield className="w-4 h-4" />,
};

export default function Security() {
  const { security, defender, sysInfo, logs } = useStore();
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [confirming, setConfirming] = useState<string | null>(null);
  const [severityFilter, setSeverityFilter] = useState<Severity | "all">("all");

  const elevated = sysInfo.data?.elevated ?? false;
  const platform = sysInfo.data?.platform ?? "windows";
  const report = security.data;

  const sorted = useMemo(
    () =>
      [...(report?.findings ?? [])].sort(
        (a, b) => SEVERITY_ORDER.indexOf(a.severity) - SEVERITY_ORDER.indexOf(b.severity),
      ),
    [report],
  );

  // Split rather than mix. Everything at Info severity is an inventory entry —
  // an autostart, a listener, an installed extension — and burying two real
  // findings among 120 of those is how you get someone to ignore all of them.
  const threats = useMemo(() => sorted.filter((f) => f.severity !== "info"), [sorted]);
  const watching = useMemo(() => sorted.filter((f) => f.severity === "info"), [sorted]);
  const findings = useMemo(
    () => (severityFilter === "all" ? threats : sorted.filter((f) => f.severity === severityFilter)),
    [sorted, threats, severityFilter],
  );

  const counts = useMemo(() => {
    const c: Record<Severity, number> = { critical: 0, high: 0, medium: 0, low: 0, info: 0 };
    for (const f of report?.findings ?? []) c[f.severity]++;
    return c;
  }, [report]);

  const failedSections = (report?.sections ?? []).filter((s) => !s.ok);

  if (platform !== "windows") {
    return (
      <>
        <PageHeader title={t("nav.security")} />
        <Card>
          <EmptyState
            icon={<ShieldCheck />}
            title={t("security.windowsOnly")}
            hint={t(platform === "macos" ? "security.macHint" : "security.linuxHint")}
          />
        </Card>
      </>
    );
  }

  const run = async (label: string, fn: () => Promise<unknown>, after?: () => Promise<void>) => {
    setBusy(label);
    setError(null);
    setNotice(null);
    try {
      const result = await fn();
      if (typeof result === "string" && result) setNotice(result);
      if (after) await after();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
      if (logs.isUsed()) void logs.refresh({ quiet: true });
    }
  };

  const applyFix = async (finding: SecurityFinding) => {
    if (!finding.remediation) return;
    setConfirming(null);
    await run(
      `fix:${finding.id}`,
      () => api.applyRemediation(finding.remediation as Remediation),
      () => security.reload(),
    );
  };

  const d = defender.data;

  return (
    <>
      <PageHeader
        title={t("nav.security")}
        subtitle={t("security.subtitle")}
        actions={
          <Button
            onClick={() => void security.refresh()}
            busy={security.loading}
            disabled={busy !== null}
            icon={<RefreshCw className="w-4 h-4" />}
          >
            {t(security.loading ? "action.checking" : "action.checkAgain")}
          </Button>
        }
      />

      {/* Honesty about what this is. Overstating it would be worse than useless
          for someone who has just been compromised. */}
      <InfoBar
        message={t("security.honest")}
      />

      {!elevated && (
        <WarningBar message={t("security.needsAdmin")} />
      )}
      {error && <ErrorBar message={error} />}
      {security.error && (
        <ErrorBar message={t("security.failed", { error: security.error })} />
      )}
      {defender.error && (
        <ErrorBar message={t("security.defenderFailed", { error: defender.error })} />
      )}
      {notice && <SuccessBar message={notice} />}

      <Card
        title="Microsoft Defender"
        description={
          d
            ? [
                t("security.definitionsVersion", {
                  version: d.signature_version || t("word.unknown"),
                }),
                d.last_quick_scan
                  ? t("security.lastQuick", { when: formatDate(d.last_quick_scan) })
                  : null,
              ]
                .filter(Boolean)
                .join(" · ")
            : defender.loading
              ? t("security.asking")
              : t("security.noStatus")
        }
        actions={
          <>
            <Button
              size="sm"
              busy={busy === "sigs"}
              disabled={busy !== null}
              onClick={() => run("sigs", api.updateDefenderSignatures, async () => void (await defender.refresh()))}
            >
              {t("security.updateDefinitions")}
            </Button>
            <Button
              size="sm"
              busy={busy === "quick"}
              disabled={busy !== null}
              onClick={() =>
                run("quick", api.defenderQuickScan, async () => {
                  await Promise.allSettled([security.refresh(), defender.refresh()]);
                })
              }
            >
              {t("security.quick")}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              busy={busy === "full"}
              disabled={busy !== null}
              title={t("security.fullHint")}
              onClick={() =>
                run("full", api.defenderFullScan, async () => {
                  await Promise.allSettled([security.refresh(), defender.refresh()]);
                })
              }
            >
              {t("security.full")}
            </Button>
          </>
        }
      >
        {d && (
          <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
            <Status label={t("security.realTime")} on={d.real_time_protection} />
            <Status label={t("security.tamper")} on={d.tamper_protection} />
            <Status label={t("security.antivirus")} on={d.antivirus_enabled} />
            <Status
              label={t("security.definitions")}
              on={d.signature_age_days === null ? null : d.signature_age_days <= 7}
              text={
                d.signature_age_days === null
                  ? undefined
                  : d.signature_age_days === 0
                    ? t("security.current")
                    : tn("security.daysOld", d.signature_age_days)
              }
            />
          </div>
        )}
      </Card>

      {security.loading && (
        <Card title={t("security.running")} padded={false}>
          <ul className="divide-y divide-line border-t border-line">
            {ALL_SECTIONS.map((name) => {
              const s = security.sections[name];
              const state = s?.state ?? "pending";
              return (
                <li key={name} className="flex items-center gap-3 px-5 py-2.5 text-sm">
                  {state === "done" ? (
                    <CheckCircle2 aria-hidden className="w-4 h-4 text-success" />
                  ) : state === "failed" ? (
                    <AlertTriangle aria-hidden className="w-4 h-4 text-danger" />
                  ) : state === "started" ? (
                    <Loader2 aria-hidden className="w-4 h-4 text-accent animate-spin" />
                  ) : (
                    <Circle aria-hidden className="w-4 h-4 text-faint" />
                  )}
                  <span className={`flex-1 ${state === "pending" ? "text-faint" : "text-fg"}`}>
                    {SECTION_LABELS[name] ? t(SECTION_LABELS[name]) : name}
                    <span className="sr-only">
                      {" "}
                      {t(
                        state === "done"
                          ? "step.done"
                          : state === "failed"
                            ? "step.failed"
                            : state === "started"
                              ? "step.running"
                              : "step.waiting",
                      )}
                    </span>
                  </span>
                  {s?.durationMs != null && (
                    <span className="text-faint tabular-nums">
                      {formatSeconds(s.durationMs)}
                      {s.findings != null && s.findings > 0 && ` · ${tn("security.found", s.findings)}`}
                    </span>
                  )}
                </li>
              );
            })}
          </ul>
        </Card>
      )}

      {failedSections.length > 0 && (
        <WarningBar
          message={
            <>
              {tn("security.incomplete", failedSections.length)}{" "}
              <span className="font-mono text-xs">
                {failedSections.map((s) => labelled(s.name, s.error ?? t("word.unknown"))).join(" · ")}
              </span>
            </>
          }
        />
      )}

      {report && (
        <Card
          padded={false}
          title={t("security.findings")}
          description={t("security.audited", { when: formatDate(report.scannedAt) })}
        >
          <div className="flex flex-wrap gap-2 px-5 pb-4">
            {SEVERITY_ORDER.map((sev) => {
              const active = severityFilter === sev;
              return (
                <button
                  type="button"
                  key={sev}
                  onClick={() => {
                    setSeverityFilter(active ? "all" : sev);
                    setConfirming(null);
                  }}
                  aria-pressed={active}
                  className={`inline-flex items-center gap-2 h-8 px-3 rounded-lg border text-sm transition-colors ${
                    active ? "border-accent bg-accent/10 text-fg" : "border-line text-muted hover:text-fg hover:bg-raised"
                  }`}
                >
                  <span className={`tabular-nums font-semibold ${counts[sev] > 0 && sev !== "info" ? "text-fg" : "text-faint"}`}>
                    {counts[sev]}
                  </span>
                  {t(SEVERITY[sev].label)}
                </button>
              );
            })}
          </div>
          {findings.length === 0 ? (
            <div className="border-t border-line">
              <EmptyState
                icon={
                  failedSections.length > 0 ? (
                    <AlertTriangle className="text-warning" />
                  ) : (
                    <CheckCircle2 className="text-success" />
                  )
                }
                title={
                  severityFilter === "all"
                    ? failedSections.length > 0
                      ? t("security.partlyClean")
                      : t("security.clean")
                    : t("security.noneOf", { severity: t(SEVERITY[severityFilter].label) })
                }
                hint={
                  severityFilter === "all"
                    ? t("security.cleanHint")
                    : undefined
                }
              />
            </div>
          ) : (
            <ul className="divide-y divide-line border-t border-line">
              {findings.map((f) => (
                <Finding
                  key={f.id}
                  finding={f}
                  busy={busy === `fix:${f.id}`}
                  disabled={busy !== null}
                  confirming={confirming === f.id}
                  onAsk={() => setConfirming(f.id)}
                  onCancel={() => setConfirming(null)}
                  onFix={() => void applyFix(f)}
                />
              ))}
            </ul>
          )}
        </Card>
      )}

      {/* Inventory, collapsed. Your own apps, games and tools live here: this
          is "what is running on this machine", not "what is wrong with it". */}
      {severityFilter === "all" && watching.length > 0 && (
        <Card padded={false}>
          <details>
            <summary className="cursor-pointer px-5 py-4 text-sm text-muted hover:text-fg list-none flex items-center gap-2">
              <Eye className="w-4 h-4" />
              {tn("security.watching", watching.length)}
            </summary>
            <p className="px-5 pb-3 text-sm text-muted">
              {t("security.watchingHint")}
            </p>
            <ul className="divide-y divide-line border-t border-line">
              {watching.map((f) => (
                <Finding
                  key={f.id}
                  finding={f}
                  busy={busy === `fix:${f.id}`}
                  disabled={busy !== null}
                  confirming={confirming === f.id}
                  onAsk={() => setConfirming(f.id)}
                  onCancel={() => setConfirming(null)}
                  onFix={() => void applyFix(f)}
                />
              ))}
            </ul>
          </details>
        </Card>
      )}
    </>
  );
}

/** `on` is null when Defender did not say: neither good nor bad. */
function Status({ label, on, text }: { label: string; on: boolean | null; text?: string }) {
  const value = on === null ? t("word.unreadable") : (text ?? t(on ? "word.on" : "word.off"));
  return (
    <div className="flex items-start gap-2 rounded-lg border border-line bg-canvas px-3 py-2.5 text-sm">
      {on === null ? (
        <CircleHelp aria-hidden className="w-4 h-4 mt-0.5 text-faint flex-shrink-0" />
      ) : on ? (
        <CheckCircle2 aria-hidden className="w-4 h-4 mt-0.5 text-success flex-shrink-0" />
      ) : (
        <AlertTriangle aria-hidden className="w-4 h-4 mt-0.5 text-danger flex-shrink-0" />
      )}
      <span className="min-w-0">
        <span className="block text-fg">{label}</span>
        <span className={`block text-xs ${on === false ? "text-danger" : "text-muted"}`}>{value}</span>
      </span>
    </div>
  );
}

/** What pressing "fix" is about to do, in words. */
function describeFix(r: Remediation): string {
  switch (r.kind) {
    case "remove-defender-threat":
      return t("fix.threat");
    case "disable-run-key":
      return t("fix.runKey", { name: r.name });
    case "disable-scheduled-task":
      return t("fix.task", { name: r.task_path });
    case "delete-file":
      return t("fix.file", { name: r.path });
    case "stop-and-disable-service":
      return t("fix.service", { name: r.name });
    case "reset-hosts-file":
      return t("fix.hosts");
    case "manual":
      return r.instructions;
  }
}

function Finding({
  finding,
  busy,
  disabled,
  confirming,
  onAsk,
  onCancel,
  onFix,
}: {
  finding: SecurityFinding;
  busy: boolean;
  disabled: boolean;
  confirming: boolean;
  onAsk: () => void;
  onCancel: () => void;
  onFix: () => void;
}) {
  const sev = SEVERITY[finding.severity];
  const [open, setOpen] = useState(finding.severity === "critical");
  const evidenceId = useId();

  return (
    <li className="px-5 py-4">
      <div className="flex items-start gap-3">
        <span className="text-faint mt-0.5 flex-shrink-0">
          {CATEGORY_ICON[finding.category] ?? <ShieldAlert className="w-4 h-4" />}
        </span>
        <div className="flex-1 min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-sm font-medium text-fg"><bdi>{finding.title}</bdi></span>
            <Badge tone={sev.tone}>{t(sev.label)}</Badge>
          </div>
          <p className="text-sm text-muted mt-1"><bdi>{finding.detail}</bdi></p>
          {finding.evidence.length > 0 && (
            <>
              <button
                type="button"
                onClick={() => setOpen((v) => !v)}
                aria-expanded={open}
                aria-controls={open ? evidenceId : undefined}
                aria-label={t(open ? "security.hideEvidenceOf" : "security.showEvidenceOf", {
                  title: finding.title,
                })}
                className="text-sm text-accent hover:underline mt-1.5"
              >
                {t(open ? "security.hideEvidence" : "security.showEvidence", {
                  n: finding.evidence.length,
                })}
              </button>
              {open && (
                <pre id={evidenceId} dir="ltr" className="mt-2 text-xs whitespace-pre-wrap break-all font-mono bg-canvas border border-line rounded-lg p-3 max-h-48 overflow-y-auto selectable text-muted">
                  {finding.evidence.join("\n")}
                </pre>
              )}
            </>
          )}
          {finding.remediation?.kind === "manual" && (
            <p className="text-sm text-fg mt-2">
              <span className="text-muted">{t("security.whatToDo")} </span>
              {finding.remediation.instructions}
            </p>
          )}
        </div>
        {finding.remediation && finding.remediation.kind !== "manual" && (
          <Button
            size="sm"
            variant="secondary"
            busy={busy}
            disabled={disabled || confirming}
            onClick={onAsk}
            aria-label={t("security.fixOf", { title: finding.title })}
            icon={<Wrench className="w-3.5 h-3.5" />}
          >
            {t("security.fix")}
          </Button>
        )}
      </div>
      {confirming && finding.remediation && (
        <ConfirmBar
          className="mt-3 ms-7"
          message={describeFix(finding.remediation)}
          confirmLabel={t("security.applyFix")}
          onConfirm={onFix}
          onCancel={onCancel}
        />
      )}
    </li>
  );
}
