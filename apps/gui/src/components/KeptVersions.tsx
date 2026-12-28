import { useState } from "react";
import { Undo2 } from "lucide-react";
import * as api from "../api";
import { errorText, formatDay, formatSize } from "../format";
import { t, tn } from "../i18n";
import { said } from "../i18n/backend";
import { useOnDemand, useStore } from "../store-context";
import type { KeptVersion } from "../types";
import { Button, Card, ConfirmBar, ErrorBar, SuccessBar, VersionJump } from "./ui";

/** Old versions kept after an update, for as long as one can still go back. */
export function KeptVersions() {
  const { kept, history, apply } = useStore();
  useOnDemand(kept);
  const [asked, setAsked] = useState<{ id: string; what: "undo" | "forget" } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [done, setDone] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const { entries, bytes, days } = kept.data;

  const run = async (entry: KeptVersion, work: () => Promise<string>) => {
    setAsked(null);
    setBusy(entry.id);
    setDone(null);
    setError(null);
    try {
      setDone(await work());
    } catch (e) {
      setError(errorText(e));
    }
    // Also after an error: the kept version may be gone.
    await Promise.allSettled([kept.reload(), history.reload()]);
    setBusy(null);
  };
  const undo = (entry: KeptVersion) =>
    run(entry, async () => {
      const { name, to } = await api.undoUpdate(entry.id);
      return t("kept.undone", { name, version: to });
    });
  const forget = (entry: KeptVersion) =>
    run(entry, async () => {
      await api.forgetKeptVersion(entry.id);
      return t("kept.forgotten", { name: entry.name, version: entry.from });
    });

  if (entries.length === 0 && !done && !error && !kept.error) return null;
  return (
    <>
      {done && <SuccessBar message={done} />}
      {error && <ErrorBar message={error} />}
      {kept.error && <ErrorBar message={t("kept.failed", { error: kept.error })} />}
      {entries.length > 0 && (
        <Card
          title={t("kept.title")}
          description={tn("kept.hint", days, { size: formatSize(bytes) })}
          padded={false}
        >
          <ul className="divide-y divide-line border-t border-line">
            {entries.map((k) => (
              <li key={k.id} className="px-5 py-3">
                <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                  <div className="flex-1 min-w-44 text-sm">
                    <div className="flex flex-wrap items-center gap-x-3">
                      <bdi className="font-medium text-fg">{k.name}</bdi>
                      <VersionJump from={k.from} to={k.to} quiet />
                    </div>
                    <p className="text-muted">
                      {t("kept.until", { day: formatDay(k.until), size: formatSize(k.bytes) })}
                    </p>
                    {k.why && <p className="text-muted">{said(k.why)}</p>}
                  </div>
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={busy !== null || apply.running}
                    aria-label={t("kept.forgetName", { name: k.name, version: k.from })}
                    onClick={() => setAsked({ id: k.id, what: "forget" })}
                  >
                    {t("kept.forget")}
                  </Button>
                  {k.can && (
                    <Button
                      size="sm"
                      busy={busy === k.id}
                      disabled={busy !== null || apply.running}
                      aria-label={t("kept.undoName", { name: k.name, version: k.from })}
                      icon={<Undo2 className="w-3.5 h-3.5 rtl:-scale-x-100" />}
                      onClick={() => setAsked({ id: k.id, what: "undo" })}
                    >
                      {t("kept.undo")}
                    </Button>
                  )}
                </div>
                {asked?.id === k.id && (
                  <ConfirmBar
                    className="mt-3"
                    message={
                      asked.what === "undo"
                        ? t("kept.undoAsk", { name: k.name, version: k.from, newer: k.to })
                        : t("kept.forgetAsk", { name: k.name, version: k.from })
                    }
                    confirmLabel={t(asked.what === "undo" ? "kept.undo" : "kept.forget")}
                    onConfirm={() => void (asked.what === "undo" ? undo(k) : forget(k))}
                    onCancel={() => setAsked(null)}
                  />
                )}
              </li>
            ))}
          </ul>
        </Card>
      )}
    </>
  );
}
