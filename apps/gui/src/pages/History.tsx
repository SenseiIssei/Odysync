import { useState } from "react";
import { History as HistoryIcon, RefreshCw, Trash2 } from "lucide-react";
import * as api from "../api";
import { KeptVersions } from "../components/KeptVersions";
import { Receipt } from "../components/Receipt";
import { OutcomeIcon } from "../components/OutcomeIcon";
import { useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  ConfirmBar,
  EmptyState,
  ErrorBar,
  PageHeader,
  SearchInput,
} from "../components/ui";
import { errorText, formatDate } from "../format";
import { t, tn } from "../i18n";

export default function History() {
  const { history, backends } = useStore();
  const [search, setSearch] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [clearing, setClearing] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);

  const entries = history.data;
  const nameOf = (kind: string) => backends.data.find((b) => b.kind === kind)?.name ?? kind;
  const needle = search.trim().toLowerCase();
  const filtered = needle
    ? entries.filter(
        (e) =>
          e.package.toLowerCase().includes(needle) ||
          nameOf(e.backend).toLowerCase().includes(needle),
      )
    : entries;

  const ok = entries.filter((e) => e.status === "updated").length;
  const failed = entries.filter((e) => e.status !== "updated" && e.status !== "skipped").length;

  const clear = async () => {
    setConfirmClear(false);
    setClearing(true);
    setError(null);
    try {
      await api.clearUpdateHistory();
      await history.reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setClearing(false);
    }
  };

  return (
    <>
      <PageHeader
        title={t("nav.history")}
        subtitle={
          entries.length > 0
            ? [
                tn("result.updated", ok),
                tn("result.failed", failed),
                tn("history.total", entries.length),
              ].join(" · ")
            : t("history.subtitle")
        }
        actions={
          <>
            <Button
              onClick={() => void history.refresh()}
              busy={history.loading}
              icon={<RefreshCw className="w-4 h-4" />}
            >
              {t("action.refresh")}
            </Button>
            {entries.length > 0 && (
              <Button
                variant="ghost"
                onClick={() => setConfirmClear(true)}
                busy={clearing}
                disabled={confirmClear}
                icon={<Trash2 className="w-4 h-4" />}
              >
                {t("history.clear")}
              </Button>
            )}
          </>
        }
      />

      {confirmClear && entries.length > 0 && (
        <ConfirmBar
          message={tn("history.clearAsk", entries.length)}
          confirmLabel={t("history.clearConfirm")}
          onConfirm={() => void clear()}
          onCancel={() => setConfirmClear(false)}
        />
      )}
      {error && <ErrorBar message={error} />}
      {history.error && <ErrorBar message={history.error} />}

      <KeptVersions />

      <Card padded={false}>
        {entries.length > 0 && (
          <div className="px-5 py-3 border-b border-line">
            <SearchInput value={search} onChange={setSearch} placeholder={t("history.filter")} />
          </div>
        )}
        {filtered.length === 0 ? (
          <EmptyState
            icon={<HistoryIcon />}
            title={
              history.loading && history.loadedAt === null
                ? t("history.loading")
                : entries.length === 0
                  ? history.error
                    ? t("history.unreadable")
                    : t("history.none")
                  : t("filter.none")
            }
          />
        ) : (
          <ul className="divide-y divide-line">
            {filtered.map((e, i) => (
              <li key={`${e.timestamp}-${e.package}-${i}`} className="flex items-start gap-3 px-5 py-3">
                <OutcomeIcon status={e.status} />
                <div className="flex-1 min-w-0">
                  <div className="flex flex-wrap items-center gap-2 text-sm font-medium text-fg">
                    <bdi>{e.package}</bdi>
                    {e.taken_back && <Badge>{t("history.takenBack")}</Badge>}
                  </div>
                  <div className="text-sm text-muted">
                    {/* Windows Update has no versions, only "not there" and "there". */}
                    {e.from_version === "" && e.status === "updated" && (
                      <span className="selectable">{t("history.fresh", { version: e.to_version })} · </span>
                    )}
                    {e.from_version !== "0" && e.from_version !== "" && (
                      <span className="selectable">
                        {t("home.versionJump", { from: e.from_version, to: e.to_version })} ·{" "}
                      </span>
                    )}
                    {nameOf(e.backend)} · {formatDate(e.timestamp)}
                  </div>
                  {e.status !== "updated" && e.detail && (
                    <div className="text-sm text-danger mt-0.5 selectable"><bdi>{e.detail}</bdi></div>
                  )}
                  {e.status === "updated" && <Receipt entry={e} />}
                </div>
              </li>
            ))}
          </ul>
        )}
      </Card>
    </>
  );
}
