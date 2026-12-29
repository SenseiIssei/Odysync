/** What an uninstaller left on the disk: folders to look at, moved only when picked. */

import { useEffect, useRef, useState } from "react";
import { AlertTriangle, FileSearch, FolderOpen, Trash2 } from "lucide-react";
import * as api from "../api";
import { errorText, formatDay, formatSize, joinSentences } from "../format";
import { t, tn } from "../i18n";
import { said } from "../i18n/backend";
import type { Leftover, LeftoverReport, MovedFileDto } from "../types";
import { Badge, Button, Checkbox, ConfirmBar, ErrorBar, SuccessBar, WarningBar } from "./ui";

const NOTHING: ReadonlySet<number> = new Set();

/** Losing it may lose money, so it is shown louder and asked about. */
const WALLET = "leftover.caution.wallet";
const hasWallet = (f: Leftover) => f.cautions.some((c) => c.id === WALLET);

export function LeftBehind({
  programKey,
  name,
  gone,
  onGone,
}: {
  programKey: string;
  name: string;
  /** Whether it is known to be gone. Otherwise the search waits for a click. */
  gone: boolean;
  /** The search found that it is gone after all. */
  onGone: () => void;
}) {
  const [report, setReport] = useState<LeftoverReport | null>(null);
  const [picked, setPicked] = useState(NOTHING);
  const [moved, setMoved] = useState<MovedFileDto[] | null>(null);
  const [busy, setBusy] = useState<"find" | "move" | null>(gone ? "find" : null);
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const ask = async () => {
    try {
      const found = await api.findLeftovers(programKey);
      setReport(found);
      if (!gone && !found.problem) onGone();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };
  // Once, for the program that is gone when this appears.
  const first = useRef(gone ? ask : null);
  useEffect(() => {
    void first.current?.();
    first.current = null;
  }, []);

  const again = () => {
    setAsking(false);
    setBusy("find");
    setPicked(NOTHING);
    setMoved(null);
    setError(null);
    void ask();
  };

  const move = async () => {
    setAsking(false);
    setBusy("move");
    setMoved(null);
    setError(null);
    try {
      const result = await api.trashLeftovers([...picked]);
      const away = new Set(result.filter((m) => m.stays === null).map((m) => m.id));
      setMoved(result);
      setPicked(NOTHING);
      setReport((r) => r && { ...r, folders: r.folders.filter((f) => !away.has(f.id)) });
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const toggle = (id: number, on: boolean) => {
    // The question was about another choice.
    setAsking(false);
    setPicked((before) => {
      const next = new Set(before);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });
  };

  const show = (path: string) => {
    setError(null);
    api
      .revealPath(path)
      .catch((e: unknown) => setError(t("large.showFailed", { name: path, error: errorText(e) })));
  };

  const folders = report?.folders ?? [];
  const bytes = folders.reduce((sum, f) => (picked.has(f.id) ? sum + f.bytes : sum), 0);
  const inBin = moved?.filter((m) => m.stays === null) ?? [];
  const stayed = (moved?.length ?? 0) - inBin.length;
  const outcome = joinSentences([
    inBin.length > 0 ? t("behind.moved", { size: formatSize(inBin.reduce((sum, m) => sum + m.bytes, 0)) }) : "",
    stayed > 0 ? t("behind.stayed", { n: stayed }) : "",
  ]);

  return (
    <div className="mt-3 space-y-3 text-sm">
      {busy === "find" && <p role="status" className="text-muted">{t("behind.looking", { name })}</p>}
      {error && <ErrorBar message={error} />}
      {report?.problem && <p className="text-muted">{said(report.problem)}</p>}
      {report && !report.problem && folders.length === 0 && moved === null && busy === null && (
        <p className="text-muted">{t("behind.none", { name })}</p>
      )}
      {outcome && (stayed > 0 ? <WarningBar message={outcome} /> : <SuccessBar message={outcome} />)}

      {folders.length > 0 && (
        <section aria-label={t("behind.title", { name })} className="rounded-lg border border-line bg-canvas">
          <div className="px-4 py-3">
            <h3 className="font-medium text-fg">{t("behind.title", { name })}</h3>
            <p className="text-muted">{t("behind.hint")}</p>
          </div>
          <ul className="divide-y divide-line border-t border-line">
            {folders.map((f) => {
              const refused = moved?.find((m) => m.id === f.id)?.stays;
              return (
                <li key={f.id} className="flex items-start gap-3 px-4 py-3">
                  <span className="w-4 flex-shrink-0 mt-0.5">
                    {f.stays === null && (
                      <Checkbox
                        label={t("files.pick", { name: f.path })}
                        checked={picked.has(f.id)}
                        disabled={busy !== null}
                        onChange={(on) => toggle(f.id, on)}
                      />
                    )}
                  </span>
                  <div className="flex-1 min-w-0">
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                      <bdi dir="ltr" className="font-mono text-xs text-fg break-all selectable">{f.path}</bdi>
                      <Badge>{t(f.kind === "program" ? "behind.program" : "behind.data")}</Badge>
                    </div>
                    <p className="text-xs text-faint tabular-nums mt-0.5">
                      {[
                        formatSize(f.bytes),
                        tn("word.files", f.files),
                        f.changed && t("behind.changed", { when: formatDay(f.changed) }),
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </p>
                    {f.cautions.map((c) =>
                      c.id === WALLET ? (
                        <p key={c.id} className="flex items-start gap-2 my-1.5 font-semibold text-danger">
                          <AlertTriangle aria-hidden className="w-4 h-4 mt-0.5 flex-shrink-0" />
                          {said(c)}
                        </p>
                      ) : (
                        <p key={c.id} className="text-warning mt-0.5">{said(c)}</p>
                      ),
                    )}
                    {f.stays && <p className="text-muted mt-0.5">{said(f.stays)}</p>}
                    {refused && <p className="text-warning mt-0.5">{said(refused)}</p>}
                  </div>
                  <Button
                    size="sm"
                    variant="ghost"
                    icon={<FolderOpen className="w-3.5 h-3.5" />}
                    aria-label={t("large.showName", { name: f.path })}
                    onClick={() => show(f.path)}
                  >
                    {t("large.show")}
                  </Button>
                </li>
              );
            })}
          </ul>
          <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 border-t border-line">
            <span className="flex-1 min-w-52 text-muted">{t("behind.bin")}</span>
            <Button
              size="sm"
              variant="primary"
              busy={busy === "move"}
              disabled={picked.size === 0 || busy !== null || asking}
              icon={<Trash2 className="w-3.5 h-3.5" />}
              onClick={() => {
                if (folders.some((f) => picked.has(f.id) && hasWallet(f))) setAsking(true);
                else void move();
              }}
            >
              {picked.size === 0 ? t("files.nonePicked") : t("behind.toBin", { size: formatSize(bytes) })}
            </Button>
          </div>
          {asking && (
            <ConfirmBar
              className="mx-4 mb-4"
              message={t("behind.walletAsk")}
              confirmLabel={t("behind.walletGo")}
              onConfirm={() => void move()}
              onCancel={() => setAsking(false)}
            />
          )}
        </section>
      )}

      {busy !== "find" && (!gone || report?.problem || error || stayed > 0) && (
        <Button size="sm" disabled={busy !== null} icon={<FileSearch className="w-3.5 h-3.5" />} onClick={again}>
          {t(report || error ? "large.again" : "behind.look")}
        </Button>
      )}
    </div>
  );
}
