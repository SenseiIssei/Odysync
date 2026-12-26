/** What can be done about an update that failed because its program is open. */

import { useEffect, useState } from "react";
import { X } from "lucide-react";
import * as api from "../api";
import { errorText, joinSentences, labelled } from "../format";
import { t } from "../i18n";
import { said } from "../i18n/backend";
import { useStore } from "../store-context";
import type { ApplyEntryDto, OpenProgram, OpenProgramResult } from "../types";
import { Button, Card, ConfirmBar, ErrorBar, SuccessBar, VersionJump, WarningBar } from "./ui";

/** The id to ask with, when the program being open is what stood in the way. */
const openId = (e: ApplyEntryDto): string | null =>
  e.said?.id === "apply.running" && e.id ? e.id : null;

/** Buttons for one entry of a finished run; nothing for any other entry. */
export function OpenProgramActions({
  entry,
  restorePoint,
}: {
  entry: ApplyEntryDto;
  restorePoint: boolean;
}) {
  const id = openId(entry);
  return id === null ? null : <Actions key={id} id={id} restorePoint={restorePoint} />;
}

function Actions({ id, restorePoint }: { id: string; restorePoint: boolean }) {
  const { apply, openPrograms } = useStore();
  const [program, setProgram] = useState<OpenProgram | null>(null);
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const result = openPrograms.results.get(id);
  const waiting = openPrograms.waiting.some((w) => w.id === id);
  const installing = openPrograms.installing.has(id);

  // Asked again after every try: the program may be closed by then.
  useEffect(() => {
    let current = true;
    api.openProgram(id).then(
      (p) => current && setProgram(p),
      (e: unknown) => current && setError(errorText(e)),
    );
    return () => {
      current = false;
    };
  }, [id, result]);

  const act = async (work: (p: OpenProgram, restorePoint: boolean) => Promise<void>) => {
    if (!program) return;
    setAsking(false);
    setBusy(true);
    setError(null);
    try {
      await work(program, restorePoint);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  if (result?.outcome === "updated") return <Result result={result} />;
  const free = !busy && !waiting && !installing && !apply.running;
  return (
    <div className="mt-2 space-y-2 text-sm">
      {error && <ErrorBar message={error} />}
      {result && <Result result={result} />}
      {waiting && <p className="text-muted">{t("word.sentence", { text: t("open.waitTitle") })}</p>}
      {installing && program && (
        <p className="text-muted">{t("progress.installingName", { name: program.name })}</p>
      )}
      {program && free && !asking && (
        <>
          {program.running && program.why && <p className="text-muted">{said(program.why)}</p>}
          <div className="flex flex-wrap items-center gap-2">
            {!program.running ? (
              <Button size="sm" variant="primary" onClick={() => void act(openPrograms.closeAndUpdate)}>
                {t("open.now")}
              </Button>
            ) : (
              <>
                {program.can_close && (
                  <Button size="sm" onClick={() => setAsking(true)}>
                    {t("open.close")}
                  </Button>
                )}
                {program.can_wait && (
                  <Button size="sm" variant="ghost" onClick={() => void act(openPrograms.wait)}>
                    {t("open.wait")}
                  </Button>
                )}
              </>
            )}
          </div>
        </>
      )}
      {program && free && asking && (
        <ConfirmBar
          message={joinSentences([
            t("open.save", { name: program.name }),
            t(program.restarts ? "open.restarts" : "open.startYourself"),
          ])}
          confirmLabel={t("open.close")}
          onConfirm={() => void act(openPrograms.closeAndUpdate)}
          onCancel={() => setAsking(false)}
        />
      )}
    </div>
  );
}

function Result({ result }: { result: OpenProgramResult }) {
  const text = joinSentences([
    result.outcome === "updated"
      ? t("word.sentence", { text: labelled(result.name, t("status.updated")) })
      : result.said
        ? said(result.said)
        : t("outcome.failed", { name: result.name }),
    result.reboot_required ? t("word.sentence", { text: t("result.restart") }) : "",
  ]);
  return result.outcome === "updated" ? <SuccessBar message={text} /> : <WarningBar message={text} />;
}

/** The updates that wait for their program to be closed. Nothing while there are none. */
export function WaitingUpdates() {
  const { waiting, stopWaiting } = useStore().openPrograms;
  const [error, setError] = useState<string | null>(null);
  if (waiting.length === 0) return null;
  return (
    <Card title={t("open.waitTitle")} description={t("open.waitHint")} padded={false}>
      {error && (
        <div className="px-5 pb-4">
          <ErrorBar message={error} />
        </div>
      )}
      <ul className="divide-y divide-line border-t border-line">
        {waiting.map((w) => (
          <li key={w.id} className="flex flex-wrap items-center gap-x-4 gap-y-2 px-5 py-3 text-sm">
            <span className="flex-1 min-w-0 text-fg break-words"><bdi>{w.name}</bdi></span>
            <VersionJump from={w.from} to={w.to} quiet />
            <Button
              size="sm"
              variant="ghost"
              icon={<X className="w-3.5 h-3.5" />}
              aria-label={labelled(t("open.stop"), w.name)}
              onClick={() => {
                setError(null);
                stopWaiting(w.id).catch((e: unknown) => setError(errorText(e)));
              }}
            >
              {t("open.stop")}
            </Button>
          </li>
        ))}
      </ul>
    </Card>
  );
}

/**
 * How updates went that had waited: the row that offered to wait may be long
 * gone, and the window may have been closed meanwhile.
 */
export function WaitedResults({ shown }: { shown: ApplyEntryDto[] }) {
  const { results, dismiss } = useStore().openPrograms;
  const elsewhere = [...results.values()].filter((r) => !shown.some((e) => openId(e) === r.id));
  return elsewhere.map((r) => (
    <div key={r.id} className="flex items-start gap-2">
      <div className="flex-1 min-w-0">
        <Result result={r} />
      </div>
      <Button
        size="sm"
        variant="ghost"
        icon={<X className="w-3.5 h-3.5" />}
        aria-label={labelled(t("shell.dismiss"), r.name)}
        onClick={() => dismiss(r.id)}
      />
    </div>
  ));
}
