import { useRef, useState } from "react";
import { Download, Search, X } from "lucide-react";
import * as api from "../api";
import { errorText, formatDay, joinSentences } from "../format";
import { t } from "../i18n";
import { said, saidOr } from "../i18n/backend";
import { useStore } from "../store-context";
import type { ApplyResultDto, OptionalDriver, OptionalDriversDto } from "../types";
import { OutcomeIcon } from "./OutcomeIcon";
import { Badge, Button, Card, ConfirmBar, ErrorBar } from "./ui";

/** A day without a time is midnight in London, the day before in America. */
const day = (date: string) => formatDay(`${date}T00:00`);

/**
 * What Windows Update has but does not install on its own. Looked for only when
 * asked, and installed one at a time: no scan and no care ever sees these.
 */
export function OptionalDrivers({ elevated }: { elevated: boolean }) {
  const { apply } = useStore();
  const [report, setReport] = useState<OptionalDriversDto | null>(null);
  const [looking, setLooking] = useState(false);
  const [stopped, setStopped] = useState(false);
  /** Which search is waited for; the answer to any other is not wanted. */
  const search = useRef(0);
  const [asked, setAsked] = useState<string | null>(null);
  const [result, setResult] = useState<ApplyResultDto | null>(null);
  const [error, setError] = useState<string | null>(null);

  const look = async () => {
    const mine = ++search.current;
    setLooking(true);
    setStopped(false);
    setAsked(null);
    try {
      const found = await api.optionalDrivers();
      if (search.current === mine) setReport(found);
    } catch (e) {
      if (search.current === mine) setError(errorText(e));
    } finally {
      if (search.current === mine) setLooking(false);
    }
  };

  // Windows itself cannot be interrupted. It goes on, and the next search
  // gets its answer.
  const stop = () => {
    search.current++;
    setLooking(false);
    setStopped(true);
  };

  const install = async ({ id }: OptionalDriver) => {
    setAsked(null);
    setError(null);
    setResult(null);
    try {
      // Hardware changes are the ones you most want to be able to roll back.
      setResult(await apply.optionalDriver(id, true));
    } catch (e) {
      setError(errorText(e));
    }
    // Also after an error: Windows Update may no longer offer it.
    await look();
  };

  return (
    <Card
      title={t("optional.title")}
      description={t("optional.hint")}
      padded={false}
      actions={
        <Button
          size="sm"
          busy={looking}
          disabled={apply.running}
          icon={<Search className="w-3.5 h-3.5" />}
          onClick={() => {
            setError(null);
            setResult(null);
            void look();
          }}
        >
          {t("optional.look")}
        </Button>
      }
    >
      {error && (
        <div className="px-5 pb-4">
          <ErrorBar message={error} />
        </div>
      )}
      {result && (
        <ul className="px-5 pb-4 space-y-1">
          {result.entries.map((e) => (
            <li key={e.name} className="flex items-start gap-3 text-sm">
              <OutcomeIcon status={e.status} />
              <span className="flex-1 min-w-0">
                <bdi className="text-fg">{e.name}</bdi>
                <span className="block text-muted">
                  {[
                    e.said || e.detail ? saidOr(e.said, e.detail) : t("status.updated"),
                    // Said already where the entry itself speaks of it.
                    result.reboot_required && e.said?.id !== "optionalDrivers.restart" ? t("result.restart") : null,
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </span>
            </li>
          ))}
        </ul>
      )}
      {looking && (
        <div className="flex flex-wrap items-center gap-3 px-5 py-4 border-t border-line text-sm text-muted">
          <p role="status" className="flex-1 min-w-52">{t("optional.looking")}</p>
          <Button size="sm" icon={<X className="w-3.5 h-3.5" />} onClick={stop}>
            {t("action.cancel")}
          </Button>
        </div>
      )}
      {stopped && (
        <p role="status" className="px-5 py-4 border-t border-line text-sm text-muted">{t("optional.stopped")}</p>
      )}
      {report && (
        <>
          {report.notes.map((n) => (
            <p key={n.en} className="px-5 pb-4 text-sm text-muted">{said(n)}</p>
          ))}
          <ul className="divide-y divide-line border-t border-line">
            {report.items.length === 0 && (
              <li className="px-5 py-4 text-sm text-muted">{t("optional.none")}</li>
            )}
            {report.items.map((d) => (
              <li key={d.id} className="px-5 py-3 text-sm">
                <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                  <div className="flex-1 min-w-52">
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                      <bdi className="font-medium text-fg break-words min-w-0">{d.name}</bdi>
                      {d.nature === "firmware" && <Badge>{t("group.firmware")}</Badge>}
                    </div>
                    <p className="text-fg tabular-nums"><Version version={d.version} date={d.date} /></p>
                    {d.devices.map((x, i) => (
                      <p key={`${x.name}-${i}`} className="text-muted">
                        <bdi>{x.name}</bdi>
                        {x.version !== null && <> · {t("optional.now")} <Version version={x.version} date={x.date} /></>}
                        {!x.connected && <> · {t("optional.notConnected")}</>}
                      </p>
                    ))}
                    {d.older === true && <p className="text-warning">{t("optional.older")}</p>}
                    <p className="text-muted">{said(d.said)}</p>
                  </div>
                  {d.installable && (
                    <Button
                      size="sm"
                      disabled={!elevated || apply.running || looking || asked === d.id}
                      title={elevated ? undefined : t("word.needsAdmin")}
                      aria-label={t("optional.installName", { name: d.name })}
                      icon={<Download className="w-3.5 h-3.5" />}
                      onClick={() => setAsked(d.id)}
                    >
                      {t("optional.install")}
                    </Button>
                  )}
                </div>
                {asked === d.id && (
                  <ConfirmBar
                    className="mt-3"
                    message={joinSentences([
                      t("optional.ask", { name: d.name }),
                      d.older === true ? t("optional.older") : "",
                    ])}
                    confirmLabel={t("optional.install")}
                    onConfirm={() => void install(d)}
                    onCancel={() => setAsked(null)}
                  />
                )}
              </li>
            ))}
          </ul>
        </>
      )}
    </Card>
  );
}

function Version({ version, date }: { version: string | null; date: string | null }) {
  return (
    <>
      <bdi>{version ?? t("parts.driverUnknown")}</bdi>
      {date !== null && <> · <bdi>{day(date)}</bdi></>}
    </>
  );
}
