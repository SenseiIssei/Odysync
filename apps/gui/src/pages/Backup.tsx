import { useState } from "react";
import { DatabaseBackup, Plus, RefreshCw, RotateCcw } from "lucide-react";
import * as api from "../api";
import { useOnDemand, useStore } from "../store-context";
import {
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
import { errorText, formatDate } from "../format";
import { getLocale, t } from "../i18n";

export default function Backup() {
  const { backup, sysInfo } = useStore();
  useOnDemand(backup);
  const [creating, setCreating] = useState(false);
  const [description, setDescription] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState<string | null>(null);
  const [confirmRestore, setConfirmRestore] = useState<number | null>(null);
  const [restoring, setRestoring] = useState(false);

  const { backups, protectionEnabled } = backup.data;
  const elevated = sysInfo.data?.elevated ?? false;
  const platform = sysInfo.data?.platform ?? "windows";

  if (platform !== "windows") {
    return (
      <>
        <PageHeader title={t("nav.restorePoints")} />
        <Card>
          <EmptyState
            icon={<DatabaseBackup />}
            title={t("restore.windowsOnly")}
            hint={t(platform === "macos" ? "restore.macHint" : "restore.linuxHint")}
          />
        </Card>
      </>
    );
  }

  const create = async () => {
    setCreating(true);
    setError(null);
    setSuccess(null);
    try {
      const name = description.trim() || `Odysync, ${new Date().toLocaleString(getLocale())}`;
      await api.createBackup(name);
      setSuccess(t("restore.created"));
      setDescription("");
      await backup.reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setCreating(false);
    }
  };

  const restore = async (sequenceNumber: number, name: string) => {
    setConfirmRestore(null);
    setRestoring(true);
    setError(null);
    setSuccess(null);
    try {
      await api.restoreBackup(sequenceNumber);
      setSuccess(t("restore.started", { name }));
    } catch (e) {
      setError(t("restore.failed", { error: errorText(e) }));
    } finally {
      setRestoring(false);
    }
  };

  return (
    <>
      <PageHeader
        title={t("nav.restorePoints")}
        subtitle={t("restore.subtitle")}
        actions={
          <Button
            onClick={() => void backup.refresh()}
            busy={backup.loading}
            icon={<RefreshCw className="w-4 h-4" />}
          >
            {t("action.refresh")}
          </Button>
        }
      />

      {!elevated && (
        <InfoBar message={t("restore.needsAdmin")} />
      )}
      {elevated && !protectionEnabled && backup.loadedAt !== null && backup.error === null && (
        <WarningBar message={t("restore.off")} />
      )}
      {success && <SuccessBar message={success} />}
      {error && <ErrorBar message={error} />}
      {backup.error && <ErrorBar message={t("restore.unreadableBecause", { error: backup.error })} />}

      <Card title={t("restore.create")}>
        <div className="flex flex-wrap gap-3">
          <input
            type="text"
            aria-label={t("restore.description")}
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            className="flex-1 min-w-[240px] h-9 px-3 rounded-lg border border-control bg-canvas text-sm placeholder:text-faint outline-none focus:border-accent"
            placeholder={t("restore.example")}
          />
          <Button
            variant="primary"
            onClick={() => void create()}
            busy={creating}
            disabled={!elevated}
            icon={<Plus className="w-4 h-4" />}
          >
            {t("restore.createShort")}
          </Button>
        </div>
        <p className="text-sm text-muted mt-3">
          {t("restore.createHint")}
        </p>
      </Card>

      <Card title={t("restore.existing")} padded={false}>
        {backups.length === 0 ? (
          <div className="border-t border-line">
            <EmptyState
              icon={<DatabaseBackup />}
              title={
                backup.loading && backup.loadedAt === null
                  ? t("restore.loading")
                  : backup.error
                    ? t("restore.unreadable")
                    : backup.loadedAt === null
                      ? t("restore.notRead")
                      : t("restore.none")
              }
            />
          </div>
        ) : (
          <ul className="divide-y divide-line border-t border-line">
            {backups.map((b, i) => (
              <li key={`${b.sequence_number}-${i}`} className="px-5 py-3">
                <div className="flex items-center gap-4">
                  <div className="flex-1 min-w-0">
                    <div className="text-sm font-medium text-fg truncate"><bdi>{b.name}</bdi></div>
                    <div className="text-sm text-muted">
                      {formatDate(b.created_at)} · #{b.sequence_number}
                    </div>
                  </div>
                  <Button
                    size="sm"
                    variant="ghost"
                    icon={<RotateCcw className="w-3.5 h-3.5" />}
                    disabled={!elevated || restoring || confirmRestore === b.sequence_number}
                    aria-label={t("restore.restoreName", { name: b.name })}
                    onClick={() => setConfirmRestore(b.sequence_number)}
                  >
                    {t("action.restore")}
                  </Button>
                </div>
                {confirmRestore === b.sequence_number && (
                  <ConfirmBar
                    className="mt-3"
                    message={t("restore.ask", { name: b.name, when: formatDate(b.created_at) })}
                    confirmLabel={t("restore.confirm")}
                    onConfirm={() => void restore(b.sequence_number, b.name)}
                    onCancel={() => setConfirmRestore(null)}
                  />
                )}
              </li>
            ))}
          </ul>
        )}
      </Card>
    </>
  );
}
