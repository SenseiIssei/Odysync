import { useState } from "react";
import { CheckCircle2, HardDriveDownload, RefreshCw, ShieldCheck, Trash2, XCircle } from "lucide-react";
import * as api from "../api";
import { useOnDemand, useStore } from "../store-context";
import {
  Button,
  Card,
  ConfirmBar,
  EmptyState,
  ErrorBar,
  PageHeader,
  ResourceView,
  SuccessBar,
} from "../components/ui";
import { errorText, formatDate, formatSize, joinSentences } from "../format";
import { t, tn } from "../i18n";

export default function Offline() {
  const { offline, backends } = useStore();
  useOnDemand(offline);
  const [verifying, setVerifying] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  /** Verification result keyed by `backend\u0000package_id`, so it survives reordering. */
  const [verified, setVerified] = useState<Record<string, boolean>>({});
  const [confirmClear, setConfirmClear] = useState(false);

  const { status, entries } = offline.data;
  const nameOf = (kind: string) => backends.data.find((b) => b.kind === kind)?.name ?? kind;
  const key = (backend: string, id: string) => `${backend}\u0000${id}`;

  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await work();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const verify = async () => {
    setVerifying(true);
    setError(null);
    try {
      const results = await api.verifyOfflineCache();
      const map: Record<string, boolean> = {};
      entries.forEach((e, i) => {
        map[key(e.backend, e.package_id)] = results[i] ?? false;
      });
      setVerified(map);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setVerifying(false);
    }
  };

  const clearAll = () => {
    setConfirmClear(false);
    void run(async () => {
      await api.clearOfflineManifest();
      setVerified({});
      await offline.reload();
    });
  };

  const prune = () =>
    void run(async () => {
      const dropped = await api.pruneOfflineCache();
      setNotice(
        dropped === 0
          ? t("offline.nothingMissing")
          : tn("offline.pruned", dropped),
      );
      await offline.reload();
    });

  return (
    <>
      <PageHeader
        title={t("nav.offline")}
        subtitle={joinSentences([
          t("offline.subtitle"),
          t("word.sentence", {
            text: tn("offline.count", entries.length, { size: formatSize(status?.cache_size_bytes ?? 0) }),
          }),
        ])}
        actions={
          <Button
            onClick={() => void offline.refresh()}
            busy={offline.loading}
            icon={<RefreshCw className="w-4 h-4" />}
          >
            {t("action.refresh")}
          </Button>
        }
      />

      {error && <ErrorBar message={error} />}
      {notice && <SuccessBar message={notice} />}

      <ResourceView resource={offline} loadingLabel={t("offline.loading")}>
        <Card
          padded={false}
          title={t("offline.title")}
          description={t("offline.hint")}
          actions={
            entries.length > 0 ? (
              <>
                <Button size="sm" onClick={() => void verify()} busy={verifying} disabled={busy} icon={<ShieldCheck className="w-3.5 h-3.5" />}>
                  {t("offline.verify")}
                </Button>
                <Button size="sm" variant="ghost" onClick={prune} disabled={busy || verifying}>
                  {t("offline.prune")}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => setConfirmClear(true)} disabled={busy || confirmClear} icon={<Trash2 className="w-3.5 h-3.5" />}>
                  {t("offline.clear")}
                </Button>
              </>
            ) : undefined
          }
        >
          {confirmClear && entries.length > 0 && (
            <div className="px-5 pb-4">
              <ConfirmBar
                message={tn("offline.clearAsk", entries.length)}
                confirmLabel={t("offline.clearConfirm")}
                onConfirm={clearAll}
                onCancel={() => setConfirmClear(false)}
              />
            </div>
          )}
          {entries.length === 0 ? (
            <div className="border-t border-line">
              <EmptyState
                icon={<HardDriveDownload />}
                title={t("offline.none")}
                hint={t("offline.noneHint")}
              />
            </div>
          ) : (
            <ul className="divide-y divide-line border-t border-line">
              {entries.map((e) => {
                const v = verified[key(e.backend, e.package_id)];
                return (
                  <li key={key(e.backend, e.package_id)} className="flex items-center gap-3 px-5 py-3">
                    {v === true && <CheckCircle2 aria-hidden className="w-4 h-4 text-success" />}
                    {v === false && <XCircle aria-hidden className="w-4 h-4 text-danger" />}
                    <div className="flex-1 min-w-0">
                      <div className="text-sm font-medium text-fg truncate">
                        <bdi>{e.package_id}</bdi>
                        {v === true && <span className="sr-only">: {t("offline.ok")}</span>}
                        {v === false && (
                          <span className="text-danger font-normal">: {t("offline.bad")}</span>
                        )}
                      </div>
                      <div className="text-sm text-muted">
                        {nameOf(e.backend)} · {e.version} · {formatSize(e.size_bytes)} · {formatDate(e.cached_at)}
                      </div>
                    </div>
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={busy}
                      aria-label={t("offline.removeName", { name: e.package_id })}
                      onClick={() =>
                        void run(async () => {
                          await api.removeOfflineEntry(e.package_id, e.backend);
                          await offline.reload();
                        })
                      }
                    >
                      {t("offline.remove")}
                    </Button>
                  </li>
                );
              })}
            </ul>
          )}
        </Card>
      </ResourceView>
    </>
  );
}
