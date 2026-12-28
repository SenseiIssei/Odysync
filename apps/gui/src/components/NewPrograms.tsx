/** Programs from the built-in catalogue: chosen by hand or from a list of another PC, shown, then installed. */

import { useCallback, useDeferredValue, useEffect, useRef, useState, type ChangeEvent } from "react";
import { Download, ExternalLink, FileDown, FileUp, ListChecks } from "lucide-react";
import * as api from "../api";
import { errorText, formatSize, joinSentences } from "../format";
import { t, tn } from "../i18n";
import { said, saidOr } from "../i18n/backend";
import { useStore } from "../store-context";
import type { ApplyResultDto, InstallChoice, InstallPlan } from "../types";
import { OutcomeIcon } from "./OutcomeIcon";
import { ApplyProgressView } from "./Progress";
import { Badge, Button, Card, Checkbox, EmptyState, ErrorBar, InfoBar, SearchInput } from "./ui";

const NOTHING: ReadonlySet<string> = new Set();
/** The Rust side takes no more; a larger file is no list of programs. */
const MAX_BYTES = 64 * 1024;

const free = (c: InstallChoice) => c.installed === null && c.blocked === null;

export function NewPrograms() {
  const { apply, config } = useStore();
  const [choices, setChoices] = useState<InstallChoice[] | null>(null);
  const [picked, setPicked] = useState(NOTHING);
  const [plan, setPlan] = useState<InstallPlan[] | null>(null);
  const [planning, setPlanning] = useState(false);
  const [result, setResult] = useState<ApplyResultDto | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [restoreChoice, setRestoreChoice] = useState<boolean | null>(null);
  const restorePoint = restoreChoice ?? config.data?.restore_point ?? true;
  const file = useRef<HTMLInputElement>(null);

  const load = useCallback(
    () => api.installablePrograms().then(setChoices, (e: unknown) => setError(errorText(e))),
    [],
  );
  useEffect(() => void load(), [load]);

  const begin = () => {
    setError(null);
    setNote(null);
    setResult(null);
  };

  const save = async () => {
    begin();
    try {
      const { file_name, text, count } = await api.exportProgramList();
      const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
      const link = document.createElement("a");
      link.href = url;
      link.download = file_name;
      link.click();
      // The browser has to have taken it before it is let go.
      setTimeout(() => URL.revokeObjectURL(url), 10_000);
      setNote(tn("fresh.saved", count));
    } catch (e) {
      setError(errorText(e));
    }
  };

  const open = async (e: ChangeEvent<HTMLInputElement>) => {
    const chosen = e.target.files?.[0];
    // The same file again is a choice too.
    e.target.value = "";
    if (!chosen) return;
    begin();
    try {
      // Before it is in memory, not after.
      if (chosen.size > MAX_BYTES) throw new Error(t("rust.programList.tooLarge"));
      const { ids, unknown } = await api.readProgramList(await chosen.text());
      const listed = new Set(ids);
      const now = await api.installablePrograms();
      const fresh = now.filter((c) => listed.has(c.id) && free(c));
      setChoices(now);
      setPicked(new Set(fresh.map((c) => c.id)));
      setSearch("");
      setNote(
        joinSentences([
          tn("fresh.read", fresh.length),
          ids.length > fresh.length ? tn("fresh.readOthers", ids.length - fresh.length) : "",
          unknown > 0 ? tn("fresh.readUnknown", unknown) : "",
        ]),
      );
    } catch (x) {
      setError(errorText(x));
    }
  };

  const look = async () => {
    begin();
    setPlanning(true);
    try {
      setPlan(await api.planInstalls([...picked]));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setPlanning(false);
    }
  };

  const install = async (items: { id: string; version: string }[]) => {
    begin();
    setPlan(null);
    try {
      setResult(await apply.newPrograms(items, restorePoint));
      setPicked(NOTHING);
    } catch (e) {
      setError(errorText(e));
    }
    await load();
  };

  const toggle = (id: string, on: boolean) =>
    setPicked((before) => {
      const next = new Set(before);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });

  const needle = useDeferredValue(search).trim().toLowerCase();
  const found = (choices ?? []).filter((c) => c.name.toLowerCase().includes(needle));
  const busy = planning || apply.running;

  return (
    <>
      <ApplyProgressView />
      {error && <ErrorBar message={error} />}
      {note && (
        <div role="status">
          <InfoBar message={note} />
        </div>
      )}
      {result && <Results result={result} />}
      {plan ? (
        <Plan
          plan={plan}
          homepages={new Map(choices?.map((c) => [c.id, c.homepage]))}
          busy={busy}
          restorePoint={restorePoint}
          onRestorePoint={setRestoreChoice}
          onInstall={(items) => void install(items)}
          onBack={() => setPlan(null)}
          onPage={(id) => {
            setError(null);
            api.openProgramPage(id).catch((e: unknown) => setError(errorText(e)));
          }}
        />
      ) : (
        <Card
          title={t("fresh.title")}
          description={t("fresh.hint")}
          padded={false}
          actions={
            <>
              <Button size="sm" disabled={busy} icon={<FileDown className="w-3.5 h-3.5" />} onClick={() => void save()}>
                {t("fresh.save")}
              </Button>
              <Button
                size="sm"
                disabled={busy || choices === null}
                icon={<FileUp className="w-3.5 h-3.5" />}
                onClick={() => file.current?.click()}
              >
                {t("fresh.open")}
              </Button>
              <input
                ref={file}
                type="file"
                accept=".json,application/json"
                hidden
                aria-label={t("fresh.open")}
                onChange={(e) => void open(e)}
              />
            </>
          }
        >
          <p className="px-5 pb-3 text-sm text-muted">{t("fresh.listHint")}</p>
          <div className="flex px-5 pb-4">
            <SearchInput value={search} onChange={setSearch} placeholder={t("fresh.filter")} />
          </div>
          {found.length === 0 && !error && (
            <EmptyState icon={<Download />} title={t(choices === null ? "fresh.loading" : "filter.none")} />
          )}
          <ul className="divide-y divide-line border-t border-line">
            {found.map((c) => (
              <li key={c.id} className="flex items-start gap-3 px-5 py-2.5 text-sm">
                <span className="w-4 flex-shrink-0 mt-0.5">
                  {free(c) && (
                    <Checkbox
                      label={t("files.pick", { name: c.name })}
                      checked={picked.has(c.id)}
                      disabled={busy}
                      onChange={(on) => toggle(c.id, on)}
                    />
                  )}
                </span>
                <div className="flex-1 min-w-0">
                  <bdi className={free(c) ? "font-medium text-fg" : "text-muted"}>{c.name}</bdi>
                  {c.installed === null && c.blocked && <p className="text-xs text-faint">{said(c.blocked)}</p>}
                </div>
                {c.installed !== null && (
                  <span className="text-xs text-faint tabular-nums">{t("fresh.there", { version: c.installed })}</span>
                )}
              </li>
            ))}
          </ul>
          <div className="sticky bottom-0 flex flex-wrap items-center justify-between gap-3 px-5 py-3 border-t border-line bg-surface rounded-b-xl">
            <span className="flex-1 min-w-52 text-sm text-muted">{t("fresh.nextHint")}</span>
            <Button
              variant="primary"
              busy={planning}
              disabled={picked.size === 0 || busy}
              icon={<ListChecks className="w-4 h-4" />}
              onClick={() => void look()}
            >
              {picked.size === 0 ? t("files.nonePicked") : tn("fresh.next", picked.size)}
            </Button>
          </div>
        </Card>
      )}
    </>
  );
}

/** Exactly what would be installed, before anything is. */
function Plan({
  plan,
  homepages,
  busy,
  restorePoint,
  onRestorePoint,
  onInstall,
  onBack,
  onPage,
}: {
  plan: InstallPlan[];
  homepages: ReadonlyMap<string, string>;
  busy: boolean;
  restorePoint: boolean;
  onRestorePoint: (on: boolean) => void;
  onInstall: (items: { id: string; version: string }[]) => void;
  onBack: () => void;
  onPage: (id: string) => void;
}) {
  const ready = plan.flatMap(({ id, version, blocked }) => (version !== null && !blocked ? [{ id, version }] : []));
  return (
    <Card title={t("fresh.planTitle")} description={t("fresh.planHint")} padded={false}>
      <ul className="divide-y divide-line border-t border-line">
        {plan.map((p) => (
          <li key={p.id} className="px-5 py-3 text-sm">
            <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
              <bdi className={`font-medium ${p.blocked ? "text-muted" : "text-fg"}`}>{p.name}</bdi>
              {p.version !== null && <bdi className="font-mono text-xs text-muted selectable">{p.version}</bdi>}
              {!p.blocked && <Badge>{t(p.for_everyone ? "fresh.everyone" : "fresh.onlyYou")}</Badge>}
            </div>
            {p.blocked ? (
              <p className="text-muted">{said(p.blocked)}</p>
            ) : (
              <p className="text-xs text-faint">
                {p.size_bytes !== null && <>{formatSize(p.size_bytes)} · </>}
                <button
                  type="button"
                  aria-label={t("fresh.page", { name: p.name, url: homepages.get(p.id) ?? "" })}
                  onClick={() => onPage(p.id)}
                  className="text-accent hover:underline text-start"
                >
                  <bdi dir="ltr" className="break-all">{homepages.get(p.id)}</bdi>
                  <ExternalLink aria-hidden className="inline w-3 h-3 ms-1 -mt-0.5" />
                </button>
              </p>
            )}
          </li>
        ))}
      </ul>
      <div className="px-5 py-4 border-t border-line space-y-3 text-sm">
        <p className="text-muted">{t("fresh.license")}</p>
        {plan.some((p) => p.for_everyone && !p.blocked) && <p className="text-muted">{t("fresh.asksOnce")}</p>}
        <div className="flex flex-wrap items-center justify-between gap-3">
          <label className="flex items-center gap-2 text-muted cursor-pointer" title={t("updates.restoreHint")}>
            <Checkbox label={t("updates.restoreFirst")} checked={restorePoint} onChange={onRestorePoint} />
            {t("updates.restorePoint")}
          </label>
          <span className="flex gap-2">
            <Button onClick={onBack}>{t("action.cancel")}</Button>
            <Button
              variant="primary"
              disabled={busy || ready.length === 0}
              icon={<Download className="w-4 h-4" />}
              onClick={() => onInstall(ready)}
            >
              {ready.length === 0 ? t("fresh.nothing") : t("action.installN", { n: ready.length })}
            </Button>
          </span>
        </div>
      </div>
    </Card>
  );
}

function Results({ result }: { result: ApplyResultDto }) {
  return (
    <Card title={t("fresh.done")} description={result.reboot_required ? t("result.restart") : undefined} padded={false}>
      <ul className="divide-y divide-line border-t border-line">
        {result.entries.map((e, i) => (
          <li key={`${e.name}-${i}`} className="flex items-start gap-3 px-5 py-3 text-sm">
            <OutcomeIcon status={e.status} />
            <div className="flex-1 min-w-0">
              <bdi className="text-fg">{e.name}</bdi>
              <p className="text-muted break-words">
                {e.said || e.detail ? saidOr(e.said, e.detail) : e.status === "updated" ? t("fresh.installed") : ""}
              </p>
            </div>
          </li>
        ))}
      </ul>
    </Card>
  );
}
