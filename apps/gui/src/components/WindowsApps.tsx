/** Apps from the Store and those that came with Windows, for the user who is signed in. */

import { useCallback, useDeferredValue, useEffect, useState } from "react";
import { AppWindow, RefreshCw, Trash2 } from "lucide-react";
import * as api from "../api";
import { errorText, formatDay, joinSentences, labelled } from "../format";
import { t } from "../i18n";
import { useStore } from "../store-context";
import type { UninstallResult, WindowsApp } from "../types";
import { More } from "./More";
import { Button, Card, ConfirmBar, EmptyState, ErrorBar, SearchInput, SuccessBar, WarningBar } from "./ui";

const ROWS = 60;

export function WindowsApps() {
  const { apply } = useStore();
  const [apps, setApps] = useState<WindowsApp[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [rows, setRows] = useState(ROWS);
  const [asked, setAsked] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const [last, setLast] = useState<{ app: WindowsApp; result: UninstallResult } | null>(null);
  const more = useCallback(() => setRows((n) => n + ROWS), []);

  const load = useCallback(
    () =>
      api
        .windowsApps()
        .then(setApps, (e: unknown) => setError(errorText(e)))
        .finally(() => setLoading(false)),
    [],
  );
  useEffect(() => void load(), [load]);

  const refresh = () => {
    setLoading(true);
    setError(null);
    setLast(null);
    setAsked(null);
    void load();
  };

  const remove = async (app: WindowsApp) => {
    setAsked(null);
    setLast(null);
    setRemoving(app.key);
    try {
      const result = await api.removeWindowsApp(app.key);
      setLast({ app, result });
      if (result.outcome === "gone") setApps((all) => all?.filter((a) => a.key !== app.key) ?? null);
    } catch (e) {
      setLast({ app, result: { outcome: "failed", detail: errorText(e) } });
    } finally {
      setRemoving(null);
    }
  };

  const needle = useDeferredValue(search).trim().toLowerCase();
  const found = (apps ?? []).filter((a) =>
    [a.name, a.publisher].some((text) => text?.toLowerCase().includes(needle)),
  );

  return (
    <Card
      title={t("apps.title")}
      description={t("apps.hint")}
      padded={false}
      actions={
        <Button
          size="sm"
          busy={loading}
          disabled={removing !== null}
          icon={<RefreshCw className="w-3.5 h-3.5" />}
          onClick={refresh}
        >
          {t("action.refresh")}
        </Button>
      }
    >
      <div className="flex px-5 pb-4">
        <SearchInput
          value={search}
          onChange={(v) => {
            setSearch(v);
            setRows(ROWS);
          }}
          placeholder={t("apps.filter")}
        />
      </div>
      {error && (
        <div className="px-5 pb-4">
          <ErrorBar message={error} />
        </div>
      )}
      {last && (
        <div role="status" className="px-5 pb-4">
          <Outcome name={last.app.name} result={last.result} />
        </div>
      )}
      {found.length === 0 && !error && (
        <EmptyState
          icon={<AppWindow />}
          title={t(apps === null ? "apps.loading" : apps.length > 0 ? "filter.none" : "packages.none")}
        />
      )}
      {found.length > 0 && (
        <ul className="divide-y divide-line border-t border-line">
          {found.slice(0, rows).map((a) => (
            <li key={a.key} className="px-5 py-3 text-sm">
              <div className="flex items-center gap-4">
                <div className="flex-1 min-w-0">
                  <div className="flex flex-wrap items-baseline gap-x-2">
                    <bdi className="font-medium text-fg break-words min-w-0">{a.name}</bdi>
                    <bdi className="font-mono text-xs text-muted selectable">{a.version}</bdi>
                  </div>
                  <p className="text-xs text-faint">
                    {[
                      a.publisher ?? labelled(t("source.publisher"), t("word.unknown")),
                      a.installed_on && labelled(t("packages.date"), formatDay(`${a.installed_on}T00:00:00`)),
                      !a.from_store && t("apps.notStore"),
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </p>
                </div>
                <Button
                  size="sm"
                  variant="ghost"
                  busy={removing === a.key}
                  disabled={removing !== null || apply.running || asked === a.key}
                  aria-label={labelled(t("uninstall.button"), a.name)}
                  icon={<Trash2 className="w-3.5 h-3.5" />}
                  onClick={() => {
                    setLast(null);
                    setAsked(a.key);
                  }}
                >
                  {t("uninstall.button")}
                </Button>
              </div>
              {asked === a.key && (
                <ConfirmBar
                  className="mt-3"
                  message={joinSentences([
                    t("apps.ask", { name: a.name }),
                    t(a.from_store ? "apps.fromStore" : "apps.noWayBack"),
                  ])}
                  confirmLabel={t("uninstall.button")}
                  onConfirm={() => void remove(a)}
                  onCancel={() => setAsked(null)}
                />
              )}
            </li>
          ))}
        </ul>
      )}
      {rows < found.length && <More key={rows} onMore={more} />}
    </Card>
  );
}

function Outcome({ name, result }: { name: string; result: UninstallResult }) {
  if (result.outcome === "gone") return <SuccessBar message={t("uninstall.gone", { name })} />;
  if (result.detail) return <ErrorBar message={errorText(result.detail)} />;
  return <WarningBar message={t("apps.still", { name })} />;
}
