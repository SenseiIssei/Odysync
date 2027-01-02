import { useCallback, useDeferredValue, useMemo, useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp, ExternalLink, Layers, RefreshCw, Trash2 } from "lucide-react";
import * as api from "../api";
import { LeftBehind } from "../components/LeftBehind";
import { More } from "../components/More";
import { NewPrograms } from "../components/NewPrograms";
import { WindowsApps } from "../components/WindowsApps";
import { useOnDemand, useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  ConfirmBar,
  EmptyState,
  ErrorBar,
  InfoBar,
  PageHeader,
  SearchInput,
  Segmented,
  SuccessBar,
  WarningBar,
} from "../components/ui";
import { errorText, formatDay, formatSize, labelled } from "../format";
import { t, type Key } from "../i18n";
import { programRows, sortRows, type ProgramRow, type SortBy } from "../programs";
import type { UninstallResult, Updater } from "../types";

/** Names, the same in every language. */
const LAUNCHER: Record<Exclude<Updater, "itself">, string> = {
  steam: "Steam",
  ubisoft: "Ubisoft Connect",
  battle_net: "Battle.net",
  office: "Microsoft Office",
};

/** Rows drawn at first, and added whenever the end of them comes into view. */
const ROWS = 60;

type Show = "all" | "cared" | "uncared";
const SHOW: [Show, Key][] = [
  ["all", "packages.all"],
  ["cared", "packages.cared"],
  ["uncared", "packages.uncared"],
];

type View = "programs" | "apps" | "fresh";

/** Programs, and on Windows its apps and what could be installed, each only read when chosen. */
export default function Packages() {
  const { sysInfo } = useStore();
  const [view, setView] = useState<View>("programs");
  // Kept once opened: an installation takes minutes, and its result is shown there.
  const [fresh, setFresh] = useState(false);
  const choice = sysInfo.data?.platform === "windows" && (
    <Segmented
      label={t("nav.installed")}
      value={view}
      onChange={(v: View) => {
        setView(v);
        if (v === "fresh") setFresh(true);
      }}
      options={[
        { value: "programs", label: t("apps.programs") },
        { value: "apps", label: t("apps.title") },
        { value: "fresh", label: t("fresh.tab") },
      ]}
    />
  );
  return (
    <>
      {view === "programs" ? (
        <Programs choice={choice} />
      ) : (
        <PageHeader title={t("nav.installed")} actions={choice} />
      )}
      {view === "apps" && <WindowsApps />}
      {fresh && (
        <div hidden={view !== "fresh"} className="space-y-5">
          <NewPrograms />
        </div>
      )}
    </>
  );
}

function Programs({ choice }: { choice: ReactNode }) {
  const { packages, programs, backends, uninstall, apply } = useStore();
  useOnDemand(packages);
  useOnDemand(programs);
  const [search, setSearch] = useState("");
  const [show, setShow] = useState<Show>("all");
  const [sort, setSort] = useState<{ by: SortBy; down: boolean }>({ by: "name", down: false });
  const [rows, setRows] = useState(ROWS);
  const more = useCallback(() => setRows((n) => n + ROWS), []);

  const [asking, setAsking] = useState<string | null>(null);
  const { running: removing, last: result, gone } = uninstall;
  const [pageError, setPageError] = useState<string | null>(null);

  const openPage = async (key: string | null) => {
    if (key === null) return;
    setPageError(null);
    try {
      await api.openInstalledPage(key);
    } catch (e) {
      setPageError(errorText(e));
    }
  };

  const nameOf = (kind: string) => backends.data.find((b) => b.kind === kind)?.name ?? kind;
  const { all, cared, total } = useMemo(
    () => programRows(programs.data, packages.data),
    [programs.data, packages.data],
  );
  const isGone = (r: ProgramRow) => gone.has(r.row);
  const left = all.filter((r) => !isGone(r));
  const removed = all.length - left.length;

  // Typing stays quick: the list may be a moment behind.
  const needle = useDeferredValue(search).trim().toLowerCase();
  const found = useMemo(
    () =>
      sortRows(
        all.filter(
          (r) =>
            (show === "all" || r.cared === (show === "cared")) &&
            (needle === "" ||
              [r.name, r.publisher, r.id].some((text) => text?.toLowerCase().includes(needle))),
        ),
        sort.by,
        sort.down,
      ),
    [all, needle, show, sort],
  );

  const loading = packages.loading || programs.loading;
  const waitingForFirst =
    loading && (packages.loadedAt === null || programs.loadedAt === null) && all.length === 0;
  const error = programs.error ?? packages.error;

  const refresh = () => {
    uninstall.clear();
    setAsking(null);
    void programs.refresh();
    void packages.refresh();
  };

  const sortBy = (by: SortBy) => {
    setRows(ROWS);
    // Largest and newest first is what one looks for.
    setSort((s) => (s.by === by ? { by, down: !s.down } : { by, down: by === "size" || by === "date" }));
  };

  const start = (r: ProgramRow) => {
    setAsking(null);
    void uninstall.run(r);
  };

  const column = (by: SortBy, label: string) => (
    <button
      type="button"
      onClick={() => sortBy(by)}
      className={`inline-flex items-center gap-1 whitespace-nowrap rounded hover:text-fg ${sort.by === by ? "text-fg" : ""}`}
    >
      {label}
      {sort.by === by &&
        (sort.down ? <ArrowDown aria-hidden className="w-3 h-3" /> : <ArrowUp aria-hidden className="w-3 h-3" />)}
    </button>
  );
  const sorted = (...by: SortBy[]) =>
    by.includes(sort.by) ? (sort.down ? "descending" : "ascending") : undefined;

  return (
    <>
      <PageHeader
        title={t("nav.installed")}
        subtitle={
          cared === null
            ? t("packages.subtitle")
            : t("packages.cares", {
                n: cared - all.filter((r) => r.cared && r.key !== null && isGone(r)).length,
                total: total - removed,
              })
        }
        actions={
          <>
            {choice}
            <Button
              onClick={refresh}
              busy={loading}
              disabled={removing !== null}
              icon={<RefreshCw className="w-4 h-4" />}
            >
              {t("action.refresh")}
            </Button>
          </>
        }
      />

      {error && <ErrorBar message={error} />}
      {pageError && <ErrorBar message={pageError} />}

      <Card padded={false}>
        <div className="flex flex-wrap items-center gap-3 px-5 py-3 border-b border-line">
          <SearchInput
            value={search}
            onChange={(v) => {
              setSearch(v);
              setRows(ROWS);
            }}
            placeholder={t("packages.filter")}
          />
          {cared !== null && (
            <select
              value={show}
              onChange={(e) => {
                setShow(e.target.value as Show);
                setRows(ROWS);
              }}
              aria-label={t("nav.installed")}
              className="h-9 px-3 rounded-lg border border-control bg-canvas text-sm outline-none focus:border-accent"
            >
              {SHOW.map(([value, label]) => (
                <option key={value} value={value}>
                  {t(label)}
                </option>
              ))}
            </select>
          )}
          <span className="text-sm text-faint tabular-nums">
            {t("progress.of", { n: found.filter((r) => !isGone(r)).length, total: left.length })}
          </span>
        </div>

        {found.length === 0 ? (
          <EmptyState
            icon={<Layers />}
            title={t(
              waitingForFirst
                ? "packages.loading"
                : all.length > 0
                  ? "filter.none"
                  : error
                    ? "packages.unreadable"
                    : "packages.none",
            )}
          />
        ) : (
          <>
            <table className="w-full text-sm">
              <thead>
                <tr className="text-start text-xs text-faint">
                  <th aria-sort={sorted("name", "publisher")} className="w-full py-2.5 ps-5 font-medium">
                    <span className="flex gap-3">
                      {column("name", t("col.name"))}
                      {column("publisher", t("source.publisher"))}
                    </span>
                  </th>
                  <th aria-sort={sorted("size")} className="py-2.5 pe-4 font-medium text-end">
                    {column("size", t("col.size"))}
                  </th>
                  <th aria-sort={sorted("date")} className="py-2.5 pe-4 font-medium">
                    {column("date", t("packages.date"))}
                  </th>
                  <th className="py-2.5 pe-5">
                    <span className="sr-only">{t("uninstall.button")}</span>
                  </th>
                </tr>
              </thead>
              {found.slice(0, rows).map((r) => (
                <tbody key={r.row} className="border-t border-line">
                  {isGone(r) ? null : (
                    <tr>
                      <td className="py-2.5 ps-5 pe-4 min-w-0">
                        {/* A few languages need a whole line for it. */}
                        <div className="flex flex-wrap items-center gap-x-2 gap-y-1 [&>span]:whitespace-normal">
                          <bdi className="font-medium text-fg break-words [overflow-wrap:anywhere]">{r.name}</bdi>
                          {r.version && (
                            <bdi className="font-mono text-xs text-muted selectable">{r.version}</bdi>
                          )}
                          {r.source !== null && <Badge>{nameOf(r.source)}</Badge>}
                          {r.key !== null && r.cared && <Badge tone="success">{t("packages.cared")}</Badge>}
                          {r.updater !== null && (
                            <span className="text-xs text-muted">
                              {r.updater === "itself"
                                ? t("packages.ownUpdater")
                                : t("packages.updatedBy", { name: LAUNCHER[r.updater] })}
                            </span>
                          )}
                          {r.key !== null && !r.cared && r.page !== null && (
                            <button
                              type="button"
                              title={r.page}
                              aria-label={t("parts.pageName", { name: r.name })}
                              onClick={() => void openPage(r.key)}
                              className="grid h-6 w-6 place-items-center rounded text-muted hover:bg-raised hover:text-fg"
                            >
                              <ExternalLink aria-hidden className="w-3.5 h-3.5" />
                            </button>
                          )}
                        </div>
                        <div className="text-xs text-faint [overflow-wrap:anywhere]">
                          {r.publisher !== null ? (
                            <bdi>{r.publisher}</bdi>
                          ) : (
                            labelled(t("source.publisher"), t("word.unknown"))
                          )}
                        </div>
                      </td>
                      <td className="py-2.5 pe-4 text-end tabular-nums whitespace-nowrap">
                        {r.size !== null ? formatSize(r.size) : <Unknown />}
                      </td>
                      <td className="py-2.5 pe-4 tabular-nums whitespace-nowrap">
                        {/* The day as it was written down, in no time zone. */}
                        {r.date !== null ? formatDay(`${r.date}T00:00:00`) : <Unknown />}
                      </td>
                      <td className="py-2.5 pe-5 text-end whitespace-nowrap">
                        {r.key !== null && r.canUninstall && (
                          <Button
                            size="sm"
                            variant="ghost"
                            busy={removing === r.row}
                            disabled={removing !== null || apply.running || asking === r.row}
                            aria-label={labelled(t("uninstall.button"), r.name)}
                            icon={<Trash2 className="w-3.5 h-3.5" />}
                            onClick={() => {
                              uninstall.clear();
                              setAsking(r.row);
                            }}
                          >
                            {t("uninstall.button")}
                          </Button>
                        )}
                      </td>
                    </tr>
                  )}
                  {(asking === r.row || removing === r.row || result?.row === r.row) && (
                    <tr>
                      <td colSpan={4} className="px-5 py-3">
                        {asking === r.row && (
                          <ConfirmBar
                            message={t("uninstall.confirm", { name: r.name })}
                            confirmLabel={t("uninstall.button")}
                            onConfirm={() => start(r)}
                            onCancel={() => setAsking(null)}
                          />
                        )}
                        {removing === r.row && (
                          <div role="status">
                            <InfoBar message={t("uninstall.running", { name: r.name })} />
                          </div>
                        )}
                        {result?.row === r.row && (
                          <>
                            <Outcome name={r.name} result={result.result} />
                            {r.key !== null && ["gone", "still_there"].includes(result.result.outcome) && (
                              <LeftBehind
                                programKey={r.key}
                                name={r.name}
                                gone={result.result.outcome === "gone"}
                                onGone={() => uninstall.confirmGone(r)}
                              />
                            )}
                          </>
                        )}
                      </td>
                    </tr>
                  )}
                </tbody>
              ))}
            </table>
            {rows < found.length && <More key={rows} onMore={more} />}
          </>
        )}
      </Card>
    </>
  );
}

const Unknown = () => <span className="text-faint">{t("word.unknown")}</span>;

function Outcome({ name, result }: { name: string; result: UninstallResult }) {
  switch (result.outcome) {
    case "gone":
      return <SuccessBar message={t("uninstall.gone", { name })} />;
    case "still_there":
      return <WarningBar message={t("uninstall.still", { name })} />;
    case "cancelled":
      return <InfoBar message={t("uninstall.cancelled", { name })} />;
    default:
      return (
        <ErrorBar
          message={
            result.detail
              ? t("uninstall.failed", { name, error: errorText(result.detail) })
              : t("uninstall.still", { name })
          }
        />
      );
  }
}
