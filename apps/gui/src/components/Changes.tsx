import { useState } from "react";
import { Undo2 } from "lucide-react";
import * as api from "../api";
import { errorText, formatRecent } from "../format";
import { t } from "../i18n";
import { said } from "../i18n/backend";
import { useOnDemand, useStore } from "../store-context";
import type { ChangeDto } from "../types";
import { Button, Card, ConfirmBar, ErrorBar } from "./ui";

/** Enough to take back a mistake; the rest is one click away. */
const SHOWN = 5;

/** What the user changed through Odysync, newest first, each with its way back. */
export function Changes({
  only,
  onUndone,
}: {
  /** Which of them belong to the page. */
  only: (c: ChangeDto) => boolean;
  onUndone?: () => Promise<void>;
}) {
  const { changes } = useStore();
  useOnDemand(changes);
  const [all, setAll] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [asking, setAsking] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const undo = async (id: string, anyway: boolean) => {
    setAsking(null);
    setBusy(id);
    setError(null);
    try {
      await api.undoChange(id, anyway);
    } catch (e) {
      setError(errorText(e));
    }
    await Promise.allSettled([changes.reload(), onUndone?.()]);
    setBusy(null);
  };

  const failed = error ?? (changes.error && t("changes.unreadable", { error: changes.error }));
  const mine = changes.data.filter(only);
  if (mine.length === 0 && !failed) return null;
  const rows = all ? mine : mine.slice(0, SHOWN);

  return (
    <Card title={t("changes.title")} description={t("changes.hint")} padded={false}>
      {failed && (
        <div className="px-5 pb-4">
          <ErrorBar message={failed} />
        </div>
      )}
      <ul className="divide-y divide-line border-t border-line">
        {rows.map((c) => (
          <li key={c.id} className="px-5 py-3">
            <div className="flex items-center gap-4 text-sm">
              <div className="flex-1 min-w-0">
                <div className={c.undone ? "text-muted" : "text-fg"}>{said(c.said)}</div>
                <div className="text-faint mt-0.5">{formatRecent(c.at)}</div>
              </div>
              {c.undone ? (
                <span className="text-faint">{t("changes.undone")}</span>
              ) : c.undoable || c.changed_since ? (
                <Button
                  size="sm"
                  aria-label={t("changes.undoName", { what: said(c.said) })}
                  busy={busy === c.id}
                  disabled={busy !== null || asking === c.id}
                  onClick={() => (c.undoable ? void undo(c.id, false) : setAsking(c.id))}
                  icon={<Undo2 className="w-3.5 h-3.5 rtl:-scale-x-100" />}
                >
                  {t("changes.undo")}
                </Button>
              ) : (
                <span className="text-faint">{t("word.needsAdmin")}</span>
              )}
            </div>
            {asking === c.id && (
              <ConfirmBar
                className="mt-3"
                message={t("changes.since")}
                confirmLabel={t("changes.anyway")}
                onConfirm={() => void undo(c.id, true)}
                onCancel={() => setAsking(null)}
              />
            )}
          </li>
        ))}
      </ul>
      {!all && mine.length > SHOWN && (
        <div className="px-5 py-3 border-t border-line">
          <Button size="sm" variant="ghost" onClick={() => setAll(true)}>
            {t("changes.older")}
          </Button>
        </div>
      )}
    </Card>
  );
}
