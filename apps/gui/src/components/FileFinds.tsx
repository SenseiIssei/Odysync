/** Large and duplicate files: found on request, moved only when picked. */

import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { FileSearch, FolderOpen, Trash2 } from "lucide-react";
import * as api from "../api";
import { safeListen } from "../events";
import { errorText, formatDay, formatSize, joinSentences } from "../format";
import { t, tn } from "../i18n";
import { said } from "../i18n/backend";
import type {
  DuplicateGroupDto,
  DuplicateReport,
  DuplicatesProgressEvent,
  FileListName,
  LargeFileDto,
  MovedFileDto,
  Said,
} from "../types";
import { More } from "./More";
import { CancelButton } from "./Progress";
import { Badge, Button, Card, Checkbox, ErrorBar, Meter, Segmented, SuccessBar, WarningBar } from "./ui";

const LARGE_SHOWN = 25;
const LARGE_MB = 100;
/** `smallest_duplicate()` on the Rust side. */
const SMALLEST_DUPLICATE = 1024 * 1024;
/** Rows drawn at first, and added whenever the end of them comes into view. */
const ROWS = 40;

const NOTHING: ReadonlySet<number> = new Set();

/** What is picked from one list, and what became of it. Nothing is picked beforehand. */
function usePicked(list: FileListName, onGone: (gone: Set<number>) => void) {
  const [picked, setPicked] = useState<ReadonlySet<number>>(NOTHING);
  const [moved, setMoved] = useState<MovedFileDto[] | null>(null);
  const [moving, setMoving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reset = useCallback(() => {
    setPicked(NOTHING);
    setMoved(null);
    setError(null);
  }, []);

  const move = async () => {
    setMoving(true);
    setMoved(null);
    setError(null);
    try {
      const result = await api.trashFiles(list, [...picked]);
      setMoved(result);
      setPicked(NOTHING);
      onGone(new Set(result.filter((m) => m.stays === null).map((m) => m.id)));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setMoving(false);
    }
  };

  const toggle = (id: number, on: boolean) =>
    setPicked((prev) => {
      const next = new Set(prev);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });

  const refused = useMemo(
    () => new Map((moved ?? []).flatMap((m) => (m.stays ? [[m.id, m.stays] as const] : []))),
    [moved],
  );
  return { picked, toggle, move, moving, moved, refused, error, setError, reset };
}

type Picked = ReturnType<typeof usePicked>;

/** A button that also stops what it started, for work that can take minutes. */
function useStop(list: FileListName, running: boolean) {
  const [stopping, setStopping] = useState(false);
  const stop = async () => {
    setStopping(true);
    try {
      await api.stopFiles(list);
    } catch (e) {
      setStopping(false);
      throw e;
    }
  };
  if (stopping && !running) setStopping(false);
  return { stopping, stop };
}

function Outcome({ files }: { files: Picked }) {
  const { moved, refused, error } = files;
  if (error) return <Inset><ErrorBar message={error} /></Inset>;
  if (!moved) return null;
  const gone = moved.filter((m) => m.stays === null);
  const bytes = gone.reduce((sum, m) => sum + m.bytes, 0);
  const text = joinSentences([
    gone.length > 0
      ? t("files.moved", { files: tn("word.files", gone.length), size: formatSize(bytes) })
      : "",
    refused.size > 0 ? t("files.stayed", { files: tn("word.files", refused.size) }) : "",
  ]);
  return (
    <Inset>{refused.size > 0 ? <WarningBar message={text} /> : <SuccessBar message={text} />}</Inset>
  );
}

const Inset = ({ children }: { children: ReactNode }) => <div className="px-5 pt-3 last:pb-3">{children}</div>;

/** Stays in view however long the list is, so that a refusal is not missed. */
function Footer({ files, children }: { files: Picked; children: ReactNode }) {
  if (!children && !files.moved && !files.error) return null;
  return (
    <div className="sticky bottom-0 border-t border-line bg-surface rounded-b-xl">
      <Outcome files={files} />
      {children}
    </div>
  );
}

/** Says what the click does. */
function MoveBar({ list, files, bytes }: { list: FileListName; files: Picked; bytes: number }) {
  const { picked, moving } = files;
  const { stopping, stop } = useStop(list, moving);
  return (
    <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-3">
      <span className="flex-1 min-w-[240px] text-sm text-muted">
        {t(moving ? "files.moving" : "files.binHint")}
      </span>
      {moving ? (
        <CancelButton label={t("files.cancelMove")} cancelling={stopping} onCancel={stop} />
      ) : (
        <Button
          size="sm"
          variant="primary"
          disabled={picked.size === 0}
          onClick={() => void files.move()}
          icon={<Trash2 className="w-3.5 h-3.5" />}
        >
          {picked.size === 0
            ? t("files.nonePicked")
            : t("files.toBin", { files: tn("word.files", picked.size), size: formatSize(bytes) })}
        </Button>
      )}
    </div>
  );
}

function FileRow({
  path,
  modified,
  size,
  box,
  mark,
  stays,
  refused,
  onError,
}: {
  path: string;
  modified: string | null;
  size?: number;
  box?: ReactNode;
  mark?: ReactNode;
  /** Why it cannot be picked at all. */
  stays?: Said | null;
  /** Why it was not moved just now. */
  refused?: Said;
  onError: (message: string) => void;
}) {
  const cut = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return (
    <div className="flex items-start gap-3 px-5 py-2.5">
      {box !== undefined && <span className="w-4 flex-shrink-0 mt-0.5">{box}</span>}
      <div className="flex-1 min-w-0 text-sm">
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <bdi className="font-medium text-fg break-all selectable">{path.slice(cut + 1)}</bdi>
          {mark}
        </div>
        <div className="text-xs text-muted font-mono break-all selectable">
          <bdi dir="ltr">{path.slice(0, cut)}</bdi>
        </div>
        <div className="text-xs text-faint">
          {[size !== undefined && formatSize(size), modified && formatDay(modified)]
            .filter(Boolean)
            .join(" · ")}
        </div>
        {stays && <p className="text-xs text-muted mt-0.5">{said(stays)}</p>}
        {refused && <p className="text-sm text-warning mt-0.5">{said(refused)}</p>}
      </div>
      <Button
        size="sm"
        variant="ghost"
        icon={<FolderOpen className="w-3.5 h-3.5" />}
        aria-label={t("large.showName", { name: path })}
        onClick={() =>
          api
            .revealPath(path)
            .catch((e: unknown) => onError(t("large.showFailed", { name: path, error: errorText(e) })))
        }
      >
        {t("large.show")}
      </Button>
    </div>
  );
}

/** Files found by one search, each to be picked on its own. */
function useFound<R extends { files: LargeFileDto[]; can_trash: boolean }>(
  list: FileListName,
  search: () => Promise<R>,
) {
  const [report, setReport] = useState<R | null>(null);
  const [busy, setBusy] = useState(false);
  const files = usePicked(list, (gone) =>
    setReport((r) => r && { ...r, files: r.files.filter((f) => f.id === null || !gone.has(f.id)) }),
  );
  const find = async () => {
    setBusy(true);
    files.reset();
    try {
      setReport(await search());
    } catch (e) {
      files.setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  return { list, report, busy, files, find };
}

type Found = Pick<ReturnType<typeof useFound>, "list" | "report" | "busy" | "files">;

function FoundFiles({ found, none, note }: { found: Found; none: string; note: ReactNode }) {
  const { list, report, busy, files } = found;
  const { picked, moving, refused, setError } = files;
  const bytes = (report?.files ?? []).reduce(
    (sum, f) => (f.id !== null && picked.has(f.id) ? sum + f.bytes : sum),
    0,
  );
  return (
    <>
      {report && (
        <>
          <ul className="divide-y divide-line border-t border-line">
            {report.files.length === 0 && <li className="px-5 py-4 text-sm text-muted">{none}</li>}
            {report.files.map((f) => {
              const { id } = f;
              return (
                <li key={f.path}>
                  <FileRow
                    path={f.path}
                    modified={f.modified}
                    size={f.bytes}
                    stays={f.stays}
                    refused={id === null ? undefined : refused.get(id)}
                    onError={setError}
                    box={
                      report.can_trash
                        ? id !== null && (
                            <Checkbox
                              label={t("files.pick", { name: f.path })}
                              checked={picked.has(id)}
                              disabled={busy || moving}
                              onChange={(on) => files.toggle(id, on)}
                            />
                          )
                        : undefined
                    }
                  />
                </li>
              );
            })}
          </ul>
          {note && <p className="px-5 py-3 border-t border-line text-xs text-faint">{note}</p>}
        </>
      )}
      <Footer files={files}>
        {report?.can_trash && report.files.some((f) => f.id !== null) && (
          <MoveBar list={list} files={files} bytes={bytes} />
        )}
      </Footer>
    </>
  );
}

const findLarge = () => api.largeFiles(LARGE_SHOWN, LARGE_MB);

/** The largest files, or only the old installers; each search keeps its list. */
export function LargeFiles() {
  const [only, setOnly] = useState<"large" | "installers">("large");
  const large = useFound("large", findLarge);
  const installers = useFound("installers", api.oldInstallers);
  const { stopping, stop } = useStop("installers", installers.busy);
  const old = only === "installers";
  const shown = old ? installers : large;

  const choose = (value: typeof only) => {
    setOnly(value);
    if (value === "installers" && !installers.report && !installers.busy) void installers.find();
  };

  const seen = large.report;
  const setups = installers.report;
  return (
    <Card
      title={t("large.title")}
      description={t(old ? "installers.hint" : "large.hint")}
      padded={false}
      actions={
        <Button
          size="sm"
          onClick={() => void shown.find()}
          busy={shown.busy}
          disabled={shown.files.moving}
          icon={<FileSearch className="w-3.5 h-3.5" />}
        >
          {t(shown.report ? "large.again" : old ? "installers.find" : "large.find")}
        </Button>
      }
    >
      <div className="px-5 pb-4">
        <Segmented
          label={t("large.which")}
          value={only}
          onChange={choose}
          options={[
            { value: "large", label: t("large.biggest") },
            { value: "installers", label: t("installers.tab") },
          ]}
        />
      </div>
      {old && installers.busy && (
        <div className="flex flex-wrap items-center gap-3 px-5 py-3 border-t border-line text-sm text-muted">
          <p role="status" className="flex-1 min-w-52">{t("installers.finding")}</p>
          <CancelButton label={t("action.cancel")} cancelling={stopping} onCancel={stop} />
        </div>
      )}
      {old ? (
        <FoundFiles
          found={installers}
          none={setups?.folder ? t("installers.none", { folder: setups.folder }) : t("installers.noFolder")}
          note={
            setups?.folder &&
            joinSentences([
              tn("installers.shown", setups.older_than_days),
              setups.truncated ? t("installers.stopped") : "",
            ])
          }
        />
      ) : (
        <FoundFiles
          found={large}
          none={t("large.none", { size: formatSize(LARGE_MB * 1024 * 1024) })}
          note={seen && tn(seen.truncated ? "large.stopped" : "large.looked", seen.scanned)}
        />
      )}
    </Card>
  );
}

/** The first groups that together have at least so many files. */
function firstGroups(groups: DuplicateGroupDto[], files: number): DuplicateGroupDto[] {
  let end = 0;
  for (let drawn = 0; end < groups.length && drawn < files; end++) drawn += groups[end].files.length;
  return groups.slice(0, end);
}

export function DuplicateFiles() {
  const [report, setReport] = useState<DuplicateReport | null>(null);
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<DuplicatesProgressEvent | null>(null);
  const [rows, setRows] = useState(ROWS);
  const { stopping, stop } = useStop("duplicates", busy);
  const files = usePicked("duplicates", (gone) =>
    setReport((r) => {
      if (!r) return r;
      const groups = r.groups
        .map((g) => ({ ...g, files: g.files.filter((f) => !gone.has(f.id)) }))
        .filter((g) => g.files.length > 1);
      const spare_bytes = groups.reduce((sum, g) => sum + g.bytes * (g.files.length - 1), 0);
      return { ...r, groups, spare_bytes };
    }),
  );
  const { picked, moving, refused, setError } = files;
  const more = useCallback(() => setRows((n) => n + ROWS), []);

  useEffect(
    () => safeListen<DuplicatesProgressEvent>("duplicates-progress", (e) => setProgress(e.payload)),
    [],
  );

  const find = async () => {
    setBusy(true);
    setProgress(null);
    setReport(null);
    setRows(ROWS);
    files.reset();
    try {
      setReport(await api.duplicateFiles());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const groups = report?.groups ?? [];
  // Whole groups, so that what stays is never out of sight.
  const shown = firstGroups(groups, rows);
  const bytes = groups.reduce(
    (sum, g) => sum + g.bytes * g.files.filter((f) => picked.has(f.id)).length,
    0,
  );

  return (
    <Card
      title={t("duplicates.title")}
      description={t("duplicates.hint")}
      padded={false}
      actions={
        !busy && (
          <Button
            size="sm"
            onClick={() => void find()}
            disabled={moving}
            icon={<FileSearch className="w-3.5 h-3.5" />}
          >
            {t(report ? "large.again" : "duplicates.find")}
          </Button>
        )
      }
    >
      {busy && (
        <div className="px-5 pb-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <span className="text-sm text-muted tabular-nums">
              {progress && progress.total > 0
                ? t("duplicates.read", { done: formatSize(progress.done), size: formatSize(progress.total) })
                : t("duplicates.looking")}
            </span>
            <CancelButton label={t("duplicates.cancel")} cancelling={stopping} onCancel={stop} />
          </div>
          <Meter
            label={t("duplicates.progress")}
            value={progress && progress.total > 0 ? progress.done / progress.total : 0}
          />
        </div>
      )}
      {report && (
        <>
          <p className="px-5 py-3 border-t border-line text-sm text-muted">
            {joinSentences([
              groups.length > 0
                ? t("duplicates.spare", { size: formatSize(report.spare_bytes) })
                : t("duplicates.none", { size: formatSize(SMALLEST_DUPLICATE) }),
              report.truncated ? t("duplicates.partial") : "",
            ])}
          </p>
          {shown.map((g) => {
            const left = g.files.filter((f) => !picked.has(f.id));
            const title = t("duplicates.group", {
              files: tn("word.files", g.files.length),
              size: formatSize(g.bytes),
            });
            return (
              <section
                key={g.files[0].id}
                aria-label={title}
                className="border-t border-line py-2 [content-visibility:auto] [contain-intrinsic-size:auto_180px]"
              >
                <h3 className="px-5 py-1 text-sm font-medium text-fg">{title}</h3>
                <ul>
                  {g.files.map((f) => {
                    const last = left.length === 1 && left[0] === f;
                    return (
                      <li key={f.id}>
                        <FileRow
                          path={f.path}
                          modified={f.modified}
                          refused={refused.get(f.id)}
                          onError={setError}
                          mark={
                            report.can_trash &&
                            (picked.has(f.id) ? (
                              <Badge tone="warning">{t("files.goes")}</Badge>
                            ) : (
                              left.length < g.files.length && (
                                <Badge tone="success">{t(last ? "duplicates.last" : "duplicates.stays")}</Badge>
                              )
                            ))
                          }
                          box={
                            report.can_trash ? (
                              <Checkbox
                                label={t("files.pick", { name: f.path })}
                                checked={picked.has(f.id)}
                                // One copy always stays.
                                disabled={moving || last}
                                onChange={(on) => files.toggle(f.id, on)}
                              />
                            ) : undefined
                          }
                        />
                      </li>
                    );
                  })}
                </ul>
              </section>
            );
          })}
          {shown.length < groups.length && <More key={rows} onMore={more} />}
        </>
      )}
      <Footer files={files}>
        {report?.can_trash && groups.length > 0 && (
          <MoveBar list="duplicates" files={files} bytes={bytes} />
        )}
      </Footer>
    </Card>
  );
}
