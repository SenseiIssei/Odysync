import { useEffect, useState } from "react";
import {
  Brush,
  FileSearch,
  FolderOpen,
  HardDrive,
  RefreshCw,
  Stethoscope,
} from "lucide-react";
import * as api from "../api";
import { cleanupConsequence, cleanupLabel, said } from "../i18n/backend";
import { useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  Checkbox,
  ConfirmBar,
  ErrorBar,
  PageHeader,
  SuccessBar,
  WarningBar,
} from "../components/ui";
import { errorText, formatRecent, formatSize, joinSentences } from "../format";
import { t, tn, type Key } from "../i18n";
import type {
  CleanupItemDto,
  CleanupPartDto,
  CleanupResultDto,
  DriveScheduleDto,
  LargeFileReport,
  VolumeOptimization,
} from "../types";

type Group = "safe" | "choice" | "permanent" | "report";

const GROUPS: { id: Group; title: Key; hint: Key }[] = [
  {
    id: "safe",
    title: "cleanup.safe",
    hint: "cleanup.safeHint",
  },
  {
    id: "choice",
    title: "cleanup.choice",
    hint: "cleanup.choiceHint",
  },
  {
    id: "permanent",
    title: "cleanup.permanent",
    hint: "cleanup.permanentHint",
  },
  {
    id: "report",
    title: "cleanup.report",
    hint: "cleanup.reportHint",
  },
];

function groupOf(item: CleanupItemDto): Group {
  if (item.report_only) return "report";
  if (item.needs_confirmation) return "permanent";
  if (item.selected_by_default) return "safe";
  return "choice";
}

/** The notes that only list the programs; they have rows of their own here. */
const LISTED = ["cleanup.note.browsers", "cleanup.note.apps"];

const notesOf = (item: CleanupItemDto): string[] =>
  item.said
    ? item.said.filter((s) => !item.parts?.length || !LISTED.includes(s.id)).map(said)
    : item.note
      ? [item.note]
      : [];

/** The programs of a category, the largest first. */
const partsOf = (item: CleanupItemDto): CleanupPartDto[] =>
  [...(item.parts ?? [])].sort((a, b) => b.bytes - a.bytes);

const partSelectable = (p: CleanupPartDto) => !p.running && !p.report_only && p.bytes > 0;
/** Two categories may each have a program of the same name. */
const partKey = (item: CleanupItemDto, p: CleanupPartDto) => `${item.id}/${p.id}`;

/** How many of the things that stayed are spelled out. */
const STAYED_SHOWN = 30;

export default function Maintenance() {
  const { cleanup, sysInfo } = useStore();
  const windows = (sysInfo.data?.platform ?? "windows") === "windows";
  const elevated = sysInfo.data?.elevated ?? false;

  // Choices the user made, layered over the default of each category and, by
  // "category/program", of each program in one.
  const [choices, setChoices] = useState<Record<string, boolean>>({});
  // The selection the question was asked about; any other one closes it.
  const [confirmFor, setConfirmFor] = useState<string | null>(null);
  const [cleaning, setCleaning] = useState(false);
  const [results, setResults] = useState<CleanupResultDto[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const items = cleanup.data;
  // The component store's size is only known after DISM analyses it, which
  // takes minutes; it stays selectable with an unknown size rather than never.
  const selectable = (i: CleanupItemDto) =>
    !i.report_only && !i.error && (i.bytes > 0 || i.id === "component-store");
  const isSelected = (i: CleanupItemDto) =>
    selectable(i) && (choices[i.id] ?? i.selected_by_default);
  const partSelected = (i: CleanupItemDto, p: CleanupPartDto) =>
    !i.error && partSelectable(p) && (choices[partKey(i, p)] ?? p.automatic);
  const selected = items.filter((i) =>
    i.parts?.length ? i.parts.some((p) => partSelected(i, p)) : isSelected(i),
  );
  const selectedParts = items.flatMap((i) => (i.parts ?? []).filter((p) => partSelected(i, p)));
  const selectedBytes =
    selected.reduce((n, i) => n + (i.parts?.length ? 0 : i.bytes), 0) +
    selectedParts.reduce((n, p) => n + p.bytes, 0);
  const permanent = selected.filter((i) => i.needs_confirmation);
  const selection = [...selected, ...selectedParts].map((x) => x.id).join("|");
  const confirming = confirmFor !== null && confirmFor === selection;

  const clean = async () => {
    setConfirmFor(null);
    setCleaning(true);
    setError(null);
    setResults(null);
    try {
      setResults(
        await api.cleanupRun(
          selected.map((i) => i.id),
          selectedParts.map((p) => p.id),
        ),
      );
      setChoices({});
      await cleanup.reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setCleaning(false);
    }
  };

  const start = () => {
    if (selected.length === 0) return;
    if (permanent.length > 0) setConfirmFor(selection);
    else void clean();
  };

  const removed = results?.reduce((n, r) => n + r.removed_bytes, 0) ?? 0;
  // Windows does not say how much its own cleanup freed, so size is not all.
  const done = results?.some((r) => r.removed_files > 0 || r.skipped.length === 0) ?? false;
  const stayed = (results ?? []).flatMap((r) => r.skipped_said?.map(said) ?? r.skipped);

  return (
    <>
      <PageHeader
        title={t("nav.cleanup")}
        subtitle={t("cleanup.subtitle")}
        actions={
          <Button
            onClick={() => void cleanup.refresh()}
            busy={cleanup.loading}
            disabled={cleaning}
            icon={<RefreshCw className="w-4 h-4" />}
          >
            {t("cleanup.measure")}
          </Button>
        }
      />

      {error && <ErrorBar message={error} />}
      {cleanup.error && (
        <ErrorBar
          message={t("cleanup.failed", { error: cleanup.error })}
          action={
            <Button
              size="sm"
              busy={cleanup.loading}
              onClick={() => void cleanup.refresh()}
              icon={<RefreshCw className="w-3.5 h-3.5" />}
            >
              {t("action.tryAgain")}
            </Button>
          }
        />
      )}
      {results &&
        (done ? (
          <SuccessBar
            message={joinSentences([
              removed > 0 ? t("cleanup.reclaimed", { size: formatSize(removed) }) : t("cleanup.done"),
              stayed.length > 0 ? tn("cleanup.leftAlone", stayed.length) : "",
            ])}
          />
        ) : (
          <WarningBar message={t("cleanup.nothing")} />
        ))}
      {stayed.length > 0 && (
        <details className="text-sm text-muted">
          <summary className="cursor-pointer w-fit">{t("cleanup.whatStayed")}</summary>
          <ul className="mt-2 space-y-1 selectable">
            {stayed.slice(0, STAYED_SHOWN).map((text, i) => (
              <li key={i} className="break-words"><bdi>{text}</bdi></li>
            ))}
            {stayed.length > STAYED_SHOWN && (
              <li>{tn("list.others", stayed.length - STAYED_SHOWN)}</li>
            )}
          </ul>
        </details>
      )}

      <Card padded={false}>
        <div className="flex flex-wrap items-center justify-between gap-4 px-5 py-4">
          <div>
            <div className="text-sm text-muted">{t("cleanup.selected")}</div>
            <div className="text-2xl font-semibold tracking-tight">
              {cleanup.loadedAt !== null
                ? formatSize(selectedBytes)
                : cleanup.error
                  ? t("cleanup.notMeasured")
                  : t("cleanup.measuring")}
            </div>
          </div>
          <Button
            variant="primary"
            onClick={start}
            busy={cleaning}
            disabled={selected.length === 0 || cleanup.loading || confirming}
            icon={<Brush className="w-4 h-4" />}
          >
            {tn("cleanup.clean", selected.length)}
          </Button>
        </div>
        {confirming && (
          <div className="px-5 pb-4">
            <ConfirmBar
              message={
                <>
                  {t("cleanup.ask")}{" "}
                  {permanent.map((p) => (
                    <span key={p.id} className="block mt-1">
                      <strong className="block font-medium">{cleanupLabel(p)}</strong>
                      {cleanupConsequence(p)}
                    </span>
                  ))}
                </>
              }
              confirmLabel={t("cleanup.confirm")}
              onConfirm={() => void clean()}
              onCancel={() => setConfirmFor(null)}
            />
          </div>
        )}
      </Card>

      {GROUPS.map((group) => {
        const rows = items.filter((i) => groupOf(i) === group.id);
        if (rows.length === 0) return null;
        return (
          <Card key={group.id} title={t(group.title)} description={t(group.hint)} padded={false}>
            <ul className="divide-y divide-line border-t border-line">
              {rows.map((item) => (
                <li key={item.id} className="px-5 py-3.5">
                 <div className="flex items-start gap-3">
                  <div className="pt-0.5 w-4">
                    {group.id !== "report" && !item.parts?.length && (
                      <Checkbox
                        label={t("cleanup.include", { name: cleanupLabel(item) })}
                        checked={isSelected(item)}
                        disabled={!selectable(item) || cleaning}
                        onChange={(v) => setChoices((c) => ({ ...c, [item.id]: v }))}
                      />
                    )}
                  </div>
                  <div className="flex-1 min-w-0">
                    <div className="text-sm font-medium text-fg">{cleanupLabel(item)}</div>
                    <p className="text-sm text-muted mt-0.5">{cleanupConsequence(item)}</p>
                    {notesOf(item).map((note) => (
                      <p key={note} className="text-sm text-faint mt-1"><bdi>{note}</bdi></p>
                    ))}
                  </div>
                  <div className="text-end flex-shrink-0">
                    {item.error ? (
                      <span title={item.error}>
                        <Badge tone="warning">{t("cleanup.notMeasured")}</Badge>
                        <span className="sr-only">: {item.error}</span>
                      </span>
                    ) : (
                      <>
                        <div className="text-sm font-medium tabular-nums text-fg">
                          {sizeOf(item) > 0
                            ? formatSize(sizeOf(item))
                            : item.id === "component-store"
                              ? t("cleanup.sizeUnknown")
                              : "-"}
                        </div>
                        {item.file_count > 0 && !item.parts?.length && (
                          <div className="text-xs text-faint tabular-nums">
                            {tn("word.files", item.file_count)}
                          </div>
                        )}
                      </>
                    )}
                  </div>
                 </div>
                 {!item.error && item.parts && item.parts.length > 0 && (
                    <Programs
                      parts={partsOf(item)}
                      selected={(p) => partSelected(item, p)}
                      disabled={cleaning}
                      onChange={(p, v) => setChoices((c) => ({ ...c, [partKey(item, p)]: v }))}
                    />
                  )}
                </li>
              ))}
            </ul>
          </Card>
        );
      })}

      <LargeFiles />
      {windows && <DiskTools elevated={elevated} />}
    </>
  );
}

/** What is there in all, picked or not. */
const sizeOf = (item: CleanupItemDto) =>
  item.parts?.length ? item.parts.reduce((n, p) => n + p.bytes, 0) : item.bytes;

/** The caches of a category, program by program. */
function Programs({
  parts,
  selected,
  disabled,
  onChange,
}: {
  parts: CleanupPartDto[];
  selected: (p: CleanupPartDto) => boolean;
  disabled: boolean;
  onChange: (p: CleanupPartDto, v: boolean) => void;
}) {
  return (
    <div className="ms-7 mt-2">
      <ul>
        {parts.map((p) => (
          <li key={p.id}>
            <label className="flex items-start gap-3 py-1.5">
              <span className="pt-0.5 w-4 flex-shrink-0">
                {!p.report_only && (
                  <Checkbox
                    label={t("cleanup.partInclude", { name: p.name })}
                    checked={selected(p)}
                    disabled={disabled || !partSelectable(p)}
                    onChange={(v) => onChange(p, v)}
                  />
                )}
              </span>
              <span className="flex-1 min-w-0 text-sm">
                <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
                  <span className={p.running || p.report_only ? "text-muted" : "text-fg"}>
                    <bdi>{p.name}</bdi>
                  </span>
                  {p.report_only ? (
                    <Badge>{t("cleanup.onlyShown")}</Badge>
                  ) : p.running ? (
                    <Badge tone="warning">{t("cleanup.running")}</Badge>
                  ) : (
                    p.automatic && <Badge tone="success">{t("cleanup.automatic")}</Badge>
                  )}
                </span>
                {/* What every cache costs is already said above. */}
                {p.said.id !== "cleanup.part.cache" && (
                  <span className="block text-faint mt-0.5">{said(p.said)}</span>
                )}
              </span>
              <span className="text-sm tabular-nums text-muted">{formatSize(p.bytes)}</span>
            </label>
          </li>
        ))}
      </ul>
      {parts.some((p) => p.running && !p.report_only) && (
        <p className="text-sm text-faint mt-1">{t("cleanup.runningHint")}</p>
      )}
    </div>
  );
}

function LargeFiles() {
  const [report, setReport] = useState<LargeFileReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const find = async () => {
    setBusy(true);
    setError(null);
    try {
      setReport(await api.largeFiles(25, 100));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card
      title={t("large.title")}
      description={t("large.hint")}
      padded={false}
      actions={
        <Button size="sm" onClick={() => void find()} busy={busy} icon={<FileSearch className="w-3.5 h-3.5" />}>
          {t(report ? "large.again" : "large.find")}
        </Button>
      }
    >
      {error && (
        <div className="px-5 pb-4">
          <ErrorBar message={error} />
        </div>
      )}
      {report && (
        <>
          <ul className="divide-y divide-line border-t border-line">
            {report.files.length === 0 && (
              <li className="px-5 py-4 text-sm text-muted">{t("large.none", { size: formatSize(100 * 1024 * 1024) })}</li>
            )}
            {report.files.map((f) => (
              <li key={f.path} className="flex items-center gap-4 px-5 py-2.5">
                <span className="w-20 text-sm font-medium tabular-nums text-fg flex-shrink-0">
                  {formatSize(f.bytes)}
                </span>
                <span className="flex-1 min-w-0 truncate text-sm text-muted font-mono selectable" title={f.path}>
                  {f.path}
                </span>
                <Button
                  size="sm"
                  variant="ghost"
                  icon={<FolderOpen className="w-3.5 h-3.5" />}
                  aria-label={t("large.showName", { name: f.path })}
                  onClick={() => {
                    setError(null);
                    api
                      .revealPath(f.path)
                      .catch((e: unknown) => 
                        setError(t("large.showFailed", { name: f.path, error: errorText(e) })),
                      );
                  }}
                >
                  {t("large.show")}
                </Button>
              </li>
            ))}
          </ul>
          <p className="px-5 py-3 border-t border-line text-xs text-faint">
            {tn(report.truncated ? "large.stopped" : "large.looked", report.scanned)}
          </p>
        </>
      )}
    </Card>
  );
}

function DiskTools({ elevated }: { elevated: boolean }) {
  const [plan, setPlan] = useState<VolumeOptimization[] | null>(null);
  const [schedule, setSchedule] = useState<DriveScheduleDto | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [output, setOutput] = useState<{ title: string; text: string } | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    // Without an answer the row says what it said before there was one.
    api.diskOptimizationSchedule().then((s) => live && setSchedule(s), () => {});
    return () => {
      live = false;
    };
  }, []);

  const run = async (label: string, work: () => Promise<string>) => {
    setBusy(label);
    setError(null);
    setOutput(null);
    try {
      setOutput({ title: label, text: await work() });
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  return (
    <Card
      title={t("repair.title")}
      description={t("repair.hint")}
      padded={false}
    >
      <ul className="divide-y divide-line border-t border-line">
        <li className="px-5 py-3.5">
          <div className="flex items-center gap-4">
            <HardDrive className="w-4 h-4 text-faint flex-shrink-0" />
            <div className="flex-1 min-w-0">
              <div className="text-sm font-medium">{t("repair.drives")}</div>
              <p className={`text-sm ${schedule?.state === "warning" ? "text-warning" : "text-muted"}`}>
                {schedule ? said(schedule.said) : t("repair.drivesHint")}
              </p>
              {schedule?.last_run && (
                <p className="text-sm text-faint">
                  {t("repair.lastRun", { date: formatRecent(schedule.last_run) })}
                </p>
              )}
            </div>
            {plan ? (
              <Button
                size="sm"
                disabled={!elevated || busy !== null || plan.every((v) => v.operation === "None")}
                busy={busy === t("repair.drives")}
                title={elevated ? undefined : t("word.needsAdmin")}
                onClick={() =>
                  void run(t("repair.drives"), async () =>
                    (await api.diskOptimizationRun()).map(said).join("\n"),
                  )
                }
              >
                {t("repair.optimise")}
              </Button>
            ) : (
              <Button
                size="sm"
                variant="ghost"
                busy={busy === "plan"}
                onClick={() =>
                  void (async () => {
                    setBusy("plan");
                    setError(null);
                    try {
                      setPlan(await api.diskOptimizationPlan());
                    } catch (e) {
                      setError(errorText(e));
                    } finally {
                      setBusy(null);
                    }
                  })()
                }
              >
                {t("repair.check")}
              </Button>
            )}
          </div>
          {plan && plan.length > 0 && (
            <ul className="ms-8 mt-3 space-y-1.5 text-sm">
              {plan.map((v) => (
                <li key={v.drive}>
                  <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
                    <bdi className="font-medium text-fg">{v.drive}</bdi>
                    {v.said ? (
                      <Badge>{t("repair.leftAlone")}</Badge>
                    ) : (
                      <span className="text-muted">
                        <bdi>{v.media_type}</bdi> · {v.operation === "Retrim" ? "TRIM" : t("repair.defragment")}
                      </span>
                    )}
                  </span>
                  {v.said && <span className="block text-muted">{said(v.said)}</span>}
                </li>
              ))}
            </ul>
          )}
        </li>
        <li className="flex items-center gap-4 px-5 py-3.5">
          <Stethoscope className="w-4 h-4 text-faint flex-shrink-0" />
          <div className="flex-1 min-w-0">
            <div className="text-sm font-medium">{t("repair.system")}</div>
            <p className="text-sm text-muted">
              {t("repair.systemHint")}
            </p>
          </div>
          <Button
            size="sm"
            disabled={!elevated || busy !== null}
            busy={busy === t("repair.system")}
            title={elevated ? undefined : t("word.needsAdmin")}
            onClick={() => void run(t("repair.system"), async () => {
              const { success, said: lines, summary } = await api.runMaintenance("system_health");
              const text = lines.length > 0 ? lines.map(said).join("\n") : summary;
              if (!success) throw text;
              return text;
            })}
          >
            {t("repair.run")}
          </Button>
        </li>
      </ul>
      {error && (
        <div className="px-5 py-4 border-t border-line">
          <ErrorBar message={error} />
        </div>
      )}
      {output && (
        <div className="px-5 py-4 border-t border-line">
          <div className="text-sm font-medium mb-2">{output.title}</div>
          <pre dir="ltr" className="text-xs whitespace-pre-wrap break-words text-muted font-mono max-h-64 overflow-y-auto selectable">
            {output.text || t("repair.noOutput")}
          </pre>
        </div>
      )}
    </Card>
  );
}
