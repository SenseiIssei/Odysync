import { useEffect, useState } from "react";
import { Play } from "lucide-react";
import * as api from "../api";
import { errorText, formatRecent, formatSize, joinSentences } from "../format";
import { driveFull } from "../care";
import { ENDS } from "../automatic-care";
import { t, tn } from "../i18n";
import { said } from "../i18n/backend";
import { useStore } from "../store-context";
import type { AutoReport, Reason } from "../types";
import { Button, Card, ErrorBar, VersionJump } from "./ui";

/** The run in one or two sentences. */
function summary(r: AutoReport): string {
  const idle = r.end === "complete" && r.updated.length + r.failed.length === 0 && r.reclaimed_bytes === 0;
  return joinSentences([
    t(ENDS[r.end]),
    idle ? t("auto.nothing") : "",
    r.reclaimed_bytes > 0 ? t("auto.reclaimed", { size: formatSize(r.reclaimed_bytes) }) : "",
    r.dry_run ? t("auto.dryRun") : "",
  ]);
}

/** What automatic care did last, and the runs before in a line each. */
export function CareReports() {
  const { status, running, runNow } = useStore().automaticCare;
  const [runs, setRuns] = useState<AutoReport[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  // A new status is also the sign that a run has ended.
  useEffect(() => {
    let live = true;
    api
      .automationReports()
      .then((r) => {
        if (!live) return;
        setRuns(r);
        setError(null);
      })
      .catch((e: unknown) => live && setError(t("auto.reportsUnreadable", { error: errorText(e) })));
    return () => {
      live = false;
    };
  }, [status]);

  const last = runs?.[0];
  return (
    <Card
      title={t("auto.last")}
      description={running ? t("auto.running") : last ? formatRecent(last.finished) : undefined}
      actions={
        <Button busy={running} onClick={() => void runNow()} icon={<Play className="w-4 h-4 rtl:-scale-x-100" />}>
          {t("auto.runNow")}
        </Button>
      }
    >
      {error && <ErrorBar message={error} />}
      {runs && !last && <p className="text-sm text-muted">{t("auto.never")}</p>}
      {last && (
        <div className="space-y-4 text-sm">
          <p className="text-fg">{summary(last)}</p>
          {last.reboot_required && <p className="text-warning">{t("auto.reboot")}</p>}
          {(last.full_drives ?? []).map((d) => (
            <p key={d.path} className="text-fg">
              {joinSentences([
                t("word.sentence", { text: driveFull(d) }),
                t("word.sentence", {
                  text: t("hardware.free", { free: formatSize(d.free_bytes), size: formatSize(d.total_bytes) }),
                }),
              ])}
            </p>
          ))}
          {last.updated.length > 0 && (
            <section>
              <h3 className="font-medium text-fg mb-1.5">{t("auto.updated")}</h3>
              <ul className="space-y-1">
                {last.updated.map((u) => (
                  <li key={u.name} className="flex flex-wrap items-center gap-x-3 text-muted">
                    <bdi>{u.name}</bdi>
                    <VersionJump from={u.from} to={u.to} quiet />
                  </li>
                ))}
              </ul>
            </section>
          )}
          <Reasons title={t("auto.failed")} rows={last.failed} />
          <Reasons title={t("auto.waiting")} rows={last.waiting} />
          <Reasons title={t("auto.unreachable")} rows={last.unreachable} />
        </div>
      )}
      {runs && runs.length > 1 && (
        <details className="mt-5 text-sm text-muted">
          <summary className="cursor-pointer w-fit">{t("auto.earlier")}</summary>
          <ul className="mt-2 space-y-1.5">
            {runs.slice(1).map((r) => (
              <li key={r.started} className="flex flex-wrap gap-x-4">
                <span className="w-32 text-faint tabular-nums">{formatRecent(r.finished)}</span>
                <span className="flex-1 min-w-[200px]">
                  {summary(r)}
                  {r.updated.length > 0 && ` (${tn("auto.updates", r.updated.length)})`}
                </span>
              </li>
            ))}
          </ul>
        </details>
      )}
    </Card>
  );
}

function Reasons({ title, rows }: { title: string; rows: { name: string; reason: Reason }[] }) {
  if (rows.length === 0) return null;
  return (
    <section>
      <h3 className="font-medium text-fg mb-1.5">{title}</h3>
      <ul className="space-y-1">
        {rows.map((r, i) => (
          <li key={i} className="break-words">
            <bdi className="text-muted">{r.name}</bdi>
            <span className="block text-faint">{said(r.reason)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}
