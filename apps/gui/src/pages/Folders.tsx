import { useEffect, useRef, useState } from "react";
import { ChevronRight, Folder as FolderIcon, FolderOpen, FolderTree, HardDrive, House, X } from "lucide-react";
import * as api from "../api";
import { More } from "../components/More";
import { Button, Card, EmptyState, ErrorBar, InfoBar, Meter, PageHeader } from "../components/ui";
import { safeListen } from "../events";
import { formatPercent, formatSize, errorText } from "../format";
import { smallerBytes, type Step } from "../folder-steps";
import { t, tn } from "../i18n";
import { said } from "../i18n/backend";
import type { Folder, FolderPlace, FoldersProgressEvent } from "../types";

const STEP = 50;

/** What takes up the space: looks, shows in Explorer, and never deletes. */
export default function Folders() {
  const [places, setPlaces] = useState<FolderPlace[] | null>(null);
  /** From the place that was chosen down to the folder on screen. */
  const [trail, setTrail] = useState<Step[]>([]);
  const [counting, setCounting] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // A new count ends the one before, whose answer then no longer matters.
  const latest = useRef(0);

  useEffect(() => {
    api.folderPlaces().then(setPlaces, (e: unknown) => {
      setPlaces([]);
      setError(errorText(e));
    });
  }, []);

  const count = async (path: string, above: Step[]) => {
    const run = ++latest.current;
    setCounting(path);
    setStopping(false);
    setError(null);
    try {
      const { root, problem, used_bytes, unreadable, truncated } = await api.folderSizes(path);
      if (run !== latest.current) return;
      if (root) setTrail([...above, { folder: root, counted: { used_bytes, unreadable, truncated } }]);
      if (problem) setError(said(problem));
    } catch (e) {
      if (run === latest.current) setError(errorText(e));
    } finally {
      if (run === latest.current) setCounting(null);
    }
  };

  const stop = async () => {
    setStopping(true);
    try {
      await api.stopFolderSizes();
    } catch (e) {
      setStopping(false);
      setError(errorText(e));
    }
  };

  const open = (folder: Folder) => {
    // Its folders are all too small for the list so far: count from here.
    if (folder.folders.length === 0) void count(folder.path, trail);
    else setTrail([...trail, { folder, counted: null }]);
  };

  const here = trail.at(-1);
  return (
    <>
      <PageHeader title={t("nav.folders")} subtitle={t("folders.subtitle")} />
      {error && <ErrorBar message={error} />}

      <Card title={t("folders.where")} padded={false}>
        {places?.length === 0 && (
          <p className="px-5 py-4 border-t border-line text-sm text-muted">{t("folders.noPlaces")}</p>
        )}
        <ul className="divide-y divide-line border-t border-line">
          {places?.map((p) => (
            <Place key={p.path} place={p} disabled={counting !== null} onCount={() => void count(p.path, [])} />
          ))}
        </ul>
      </Card>

      {counting !== null && <Counting key={counting} path={counting} stopping={stopping} onStop={() => void stop()} />}

      {here ? (
        <Contents
          key={here.folder.path}
          trail={trail}
          busy={counting !== null}
          onOpen={open}
          onBack={(n) => setTrail(trail.slice(0, n))}
          onCloser={() => void count(here.folder.path, trail.slice(0, -1))}
          onError={setError}
        />
      ) : (
        counting === null && (
          <Card>
            <EmptyState icon={<FolderTree />} title={t("folders.start")} hint={t("folders.startHint")} />
          </Card>
        )
      )}
    </>
  );
}

function Place({ place, disabled, onCount }: { place: FolderPlace; disabled: boolean; onCount: () => void }) {
  const { path, kind, total_bytes: total, free_bytes: free } = place;
  const Icon = kind === "home" ? House : HardDrive;
  return (
    <li className="flex items-center gap-4 px-5 py-3">
      <Icon aria-hidden className="w-4 h-4 text-faint flex-shrink-0" />
      <div className="flex-1 min-w-0 text-sm">
        <div className="flex flex-wrap items-baseline gap-x-3">
          <span className="font-medium text-fg">{kind === "home" ? t("folders.home") : <bdi dir="ltr">{path}</bdi>}</span>
          <span className="text-muted tabular-nums break-all">
            {total !== null && free !== null ? (
              t("hardware.free", { free: formatSize(free), size: formatSize(total) })
            ) : (
              <bdi dir="ltr">{path}</bdi>
            )}
          </span>
        </div>
        {total !== null && free !== null && total > 0 && (
          <div className="mt-2">
            <Meter label={t("hardware.used", { disk: path })} value={1 - free / total} />
          </div>
        )}
      </div>
      <Button size="sm" disabled={disabled} aria-label={t("folders.countName", { name: path })} onClick={onCount}>
        {t("folders.count")}
      </Button>
    </li>
  );
}

function Counting({ path, stopping, onStop }: { path: string; stopping: boolean; onStop: () => void }) {
  const [seen, setSeen] = useState<FoldersProgressEvent | null>(null);
  useEffect(() => safeListen<FoldersProgressEvent>("folders-progress", (e) => setSeen(e.payload)), []);
  return (
    <Card>
      <div className="flex items-center gap-4">
        <div className="flex-1 min-w-0 text-sm">
          <p role="status" className="font-medium text-fg break-all">{t("folders.counting", { name: path })}</p>
          <p className="text-muted tabular-nums">
            {seen
              ? t("folders.soFar", { files: tn("word.files", seen.files), size: formatSize(seen.bytes) })
              : t("folders.countingHint")}
          </p>
        </div>
        <Button size="sm" busy={stopping} icon={<X className="w-3.5 h-3.5" />} onClick={onStop}>
          {t("folders.stop")}
        </Button>
      </div>
    </Card>
  );
}

function Contents({
  trail,
  busy,
  onOpen,
  onBack,
  onCloser,
  onError,
}: {
  trail: Step[];
  busy: boolean;
  onOpen: (folder: Folder) => void;
  onBack: (length: number) => void;
  onCloser: () => void;
  onError: (message: string) => void;
}) {
  const [shown, setShown] = useState(STEP);
  const { folder, counted } = trail[trail.length - 1];
  const smaller = smallerBytes(folder);
  const unseen = Math.max(0, (counted?.used_bytes ?? 0) - folder.bytes);
  const whole = folder.bytes + unseen;
  const atLeast = trail.some((s) => s.counted?.truncated);

  const reveal = (path: string) =>
    api
      .revealPath(path)
      .catch((e: unknown) => onError(t("large.showFailed", { name: path, error: errorText(e) })));

  return (
    <>
      {atLeast && !busy && <InfoBar message={t("folders.stopped")} />}
      <Card padded={false}>
        <div className="flex items-center gap-4 px-5 py-4">
          <div className="flex-1 min-w-0">
            <nav aria-label={t("folders.trail")} className="flex flex-wrap items-center gap-1 text-sm">
              {trail.map((s, i) =>
                i === trail.length - 1 ? (
                  <h2 key={s.folder.path} className="font-semibold text-fg break-all">
                    <bdi dir="ltr">{s.folder.name}</bdi>
                  </h2>
                ) : (
                  <span key={s.folder.path} className="inline-flex items-center gap-1 min-w-0">
                    <button
                      type="button"
                      className="text-accent hover:underline break-all text-start"
                      onClick={() => onBack(i + 1)}
                    >
                      <bdi dir="ltr">{s.folder.name}</bdi>
                    </button>
                    <ChevronRight aria-hidden className="w-3.5 h-3.5 text-faint flex-shrink-0 rtl:-scale-x-100" />
                  </span>
                ),
              )}
            </nav>
            <p className="text-sm text-muted tabular-nums">
              {t("folders.total", { files: tn("word.files", folder.files), size: formatSize(folder.bytes) })}
            </p>
          </div>
          <Button
            size="sm"
            variant="ghost"
            icon={<FolderOpen className="w-3.5 h-3.5" />}
            aria-label={t("large.showName", { name: folder.path })}
            onClick={() => void reveal(folder.path)}
          >
            {t("large.show")}
          </Button>
        </div>
        <ul className="divide-y divide-line border-t border-line">
          {folder.folders.slice(0, shown).map((f) => {
            const deeper = f.folders.length > 0 || f.bytes > f.own_bytes;
            return (
              <li key={f.path} className="flex items-center gap-2 pe-5">
                <Row
                  name={f.name}
                  bytes={f.bytes}
                  whole={whole}
                  hint={tn("word.files", f.files)}
                  onOpen={deeper ? () => onOpen(f) : undefined}
                  disabled={busy && f.folders.length === 0}
                />
                <Button
                  size="sm"
                  variant="ghost"
                  icon={<FolderOpen className="w-3.5 h-3.5" />}
                  aria-label={t("large.showName", { name: f.path })}
                  title={t("large.show")}
                  onClick={() => void reveal(f.path)}
                />
              </li>
            );
          })}
        </ul>
        {shown < folder.folders.length && <More onMore={() => setShown((n) => n + STEP)} />}
        <ul className="divide-y divide-line border-t border-line">
          {smaller > 0 && (
            <li className="flex items-center gap-2 pe-5">
              <Row quiet name={t("folders.smaller")} bytes={smaller} whole={whole} hint={t("folders.smallerHint")} />
              {counted === null && (
                <Button size="sm" variant="ghost" disabled={busy} onClick={onCloser}>
                  {t("folders.closer")}
                </Button>
              )}
            </li>
          )}
          {folder.own_bytes > 0 && (
            <li>
              <Row quiet name={t("folders.own")} bytes={folder.own_bytes} whole={whole} />
            </li>
          )}
          {unseen > 0 && !atLeast && (
            <li>
              <Row quiet name={t("folders.unseen")} bytes={unseen} whole={whole} hint={t("folders.unseenHint")} />
            </li>
          )}
        </ul>
        <p className="px-5 py-3 border-t border-line text-xs text-faint">
          {t("folders.note")}
          {counted !== null && counted.unreadable > 0 && <> {tn("folders.unreadable", counted.unreadable)}</>}
        </p>
      </Card>
    </>
  );
}

function Row({
  name,
  bytes,
  whole,
  hint,
  quiet = false,
  disabled = false,
  onOpen,
}: {
  name: string;
  bytes: number;
  whole: number;
  hint?: string;
  /** Not a folder, but what is left beside them. */
  quiet?: boolean;
  disabled?: boolean;
  onOpen?: () => void;
}) {
  const share = whole > 0 ? bytes / whole : 0;
  const inside = (
    <>
      <span className="w-4 flex-shrink-0">
        {!quiet && <FolderIcon aria-hidden className="w-4 h-4 text-faint" />}
      </span>
      <span className="flex-1 min-w-0">
        <span className="flex items-baseline gap-3">
          <bdi className={`flex-1 min-w-0 truncate ${quiet ? "text-muted" : "font-medium text-fg"}`} title={name}>
            {name}
          </bdi>
          <span className="tabular-nums text-fg whitespace-nowrap">{formatSize(bytes)}</span>
          <span className="w-12 text-end tabular-nums text-faint whitespace-nowrap">{formatPercent(share)}</span>
        </span>
        <span aria-hidden className="block mt-1.5 h-1 rounded-full bg-raised overflow-hidden">
          <span
            className={`block h-full rounded-full ${quiet ? "bg-faint/50" : "bg-accent"}`}
            style={{ width: `${share * 100}%` }}
          />
        </span>
        {hint && <span className="block mt-1 text-xs text-faint">{hint}</span>}
      </span>
      <span className="w-4 flex-shrink-0">
        {onOpen && <ChevronRight aria-hidden className="w-4 h-4 text-faint rtl:-scale-x-100" />}
      </span>
    </>
  );
  const look = "flex flex-1 min-w-0 w-full items-center gap-3 ps-5 pe-2 py-2.5 text-sm text-start";
  return onOpen ? (
    <button type="button" disabled={disabled} onClick={onOpen} className={`${look} hover:bg-raised/50 disabled:opacity-60`}>
      {inside}
    </button>
  ) : (
    <div className={look}>{inside}</div>
  );
}
