import { useState } from "react";
import { useOnDemand, useStore } from "../store-context";
import { formatSize } from "../format";
import { t, tn, type Key } from "../i18n";
import { said } from "../i18n/backend";
import type { BackgroundItem } from "../types";
import { More } from "./More";
import { Badge, Card, ErrorBar } from "./ui";

const WHEN: Record<BackgroundItem["when"], Key> = {
  boot: "background.boot",
  sign_in: "background.signIn",
  delayed: "background.delayed",
};
const STEP = 25;

/** Tasks and services that start along. Only shown, there is nothing to switch. */
export function Background() {
  const { background } = useStore();
  useOnDemand(background);
  const [shown, setShown] = useState(STEP);
  const report = background.data;
  if (report && !report.supported) return null;
  return (
    <Card title={t("background.title")} description={t("background.hint")} padded={false}>
      {background.error && (
        <div className="px-5 pb-4">
          <ErrorBar message={background.error} />
        </div>
      )}
      {report === null ? (
        background.error === null && (
          <p className="px-5 py-4 border-t border-line text-sm text-muted">{t("background.loading")}</p>
        )
      ) : (
        <>
          {report.problem && <p className="px-5 pb-4 text-sm text-muted">{said(report.problem)}</p>}
          <ul className="divide-y divide-line border-t border-line">
            {report.items.length === 0 && (
              <li className="px-5 py-4 text-sm text-muted">{t("background.none")}</li>
            )}
            {report.items.slice(0, shown).map((i) => (
              <li key={`${i.kind}:${i.path}`} className="flex items-start gap-4 px-5 py-3 text-sm">
                <div className="flex-1 min-w-0">
                  <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                    <bdi className="font-medium text-fg break-words min-w-0">{i.name}</bdi>
                    {i.publisher && <bdi className="text-faint">{i.publisher}</bdi>}
                    <Badge>{t(i.kind === "task" ? "background.task" : "background.service")}</Badge>
                  </div>
                  <div className="text-muted mt-0.5">{t(WHEN[i.when])}</div>
                  {i.program && (
                    <div className="text-xs text-faint mt-0.5 truncate font-mono selectable" title={i.program}>
                      <bdi dir="ltr">{i.program}</bdi>
                    </div>
                  )}
                </div>
                <span className="text-muted tabular-nums whitespace-nowrap">
                  {i.memory_bytes !== null
                    ? formatSize(i.memory_bytes)
                    : t(i.running ? "background.running" : "background.notRunning")}
                </span>
              </li>
            ))}
          </ul>
          {shown < report.items.length && <More onMore={() => setShown((n) => n + STEP)} />}
          <p className="px-5 py-3 border-t border-line text-xs text-faint">
            {t("background.note")}
            {report.hidden > 0 && <> {tn("background.hidden", report.hidden)}</>}
          </p>
        </>
      )}
    </Card>
  );
}
