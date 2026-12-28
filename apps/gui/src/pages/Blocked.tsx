import { useRef, useState } from "react";
import { AppWindow, FileSearch, FolderSearch, RefreshCw, X } from "lucide-react";
import * as api from "../api";
import { Badge, Button, Card, ConfirmBar, EmptyState, ErrorBar, InfoBar, PageHeader, SuccessBar, WarningBar } from "../components/ui";
import { errorText } from "../format";
import { t, tn } from "../i18n";
import { said } from "../i18n/backend";
import type { Blocker, BlockingFound, ClosingResult } from "../types";

type Busy = { what: "find"; path: string } | { what: "close"; name: string };

/** Which programs hold a file or folder: found on request, and only asked to close. */
export default function Blocked() {
  const [picking, setPicking] = useState(false);
  const [path, setPath] = useState<string | null>(null);
  const [found, setFound] = useState<BlockingFound | null>(null);
  const [busy, setBusy] = useState<Busy | null>(null);
  const [stopping, setStopping] = useState(false);
  const [asked, setAsked] = useState<number | null>(null);
  const [closed, setClosed] = useState<ClosingResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  // A new search ends the one before, whose answer then no longer matters.
  const latest = useRef(0);

  const begin = (next: Busy) => {
    setBusy(next);
    setStopping(false);
    setAsked(null);
    setClosed(null);
    setError(null);
    return ++latest.current;
  };

  const find = async (where: string) => {
    const run = begin({ what: "find", path: where });
    setPath(where);
    setFound(null);
    try {
      const answer = await api.blockingFind(where);
      if (run === latest.current) setFound(answer);
    } catch (e) {
      if (run === latest.current) setError(errorText(e));
    } finally {
      if (run === latest.current) setBusy(null);
    }
  };

  const pick = async (folder: boolean) => {
    setPicking(true);
    try {
      const where = await api.blockingPick(folder);
      if (where !== null) void find(where);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setPicking(false);
    }
  };

  const close = async ({ number, name }: Blocker) => {
    const run = begin({ what: "close", name });
    try {
      const { results, now } = await api.blockingClose([number]);
      if (run !== latest.current) return;
      setClosed(results[0] ?? null);
      // Its numbers are the only ones that count from now on.
      setFound(now);
    } catch (e) {
      if (run !== latest.current) return;
      setError(errorText(e));
      setFound(null);
    } finally {
      if (run === latest.current) setBusy(null);
    }
  };

  const stop = async () => {
    setStopping(true);
    try {
      await api.blockingCancel();
    } catch (e) {
      setStopping(false);
      setError(errorText(e));
    }
  };

  return (
    <>
      <PageHeader
        title={t("nav.blocked")}
        subtitle={t("blocked.subtitle")}
        actions={
          <>
            <Button
              disabled={picking || busy !== null}
              icon={<FileSearch className="w-4 h-4" />}
              onClick={() => void pick(false)}
            >
              {t("blocked.file")}
            </Button>
            <Button
              disabled={picking || busy !== null}
              icon={<FolderSearch className="w-4 h-4" />}
              onClick={() => void pick(true)}
            >
              {t("blocked.folder")}
            </Button>
          </>
        }
      />
      {error && <ErrorBar message={error} />}
      {closed &&
        (closed.closed ? (
          <SuccessBar message={t("blocked.closed", { name: closed.name })} />
        ) : (
          <WarningBar message={closed.why ? said(closed.why) : t("blocked.notClosed", { name: closed.name })} />
        ))}

      {busy && (
        <Card>
          <div className="flex items-center gap-4 text-sm">
            <div className="flex-1 min-w-0">
              <p role="status" className="font-medium text-fg break-all">
                {busy.what === "find" ? t("blocked.finding", { path: busy.path }) : t("blocked.closing", { name: busy.name })}
              </p>
              <p className="text-muted">{t(busy.what === "close" ? "blocked.closingHint" : "blocked.findingHint")}</p>
            </div>
            <Button size="sm" busy={stopping} icon={<X className="w-3.5 h-3.5" />} onClick={() => void stop()}>
              {t("action.cancel")}
            </Button>
          </div>
        </Card>
      )}

      {path === null && busy === null && (
        <Card>
          <EmptyState icon={<FileSearch />} title={t("blocked.start")} hint={t("blocked.startHint")} />
        </Card>
      )}

      {path !== null && busy === null && (
        <Card
          padded={false}
          title={<bdi dir="ltr" className="break-all selectable">{path}</bdi>}
          description={found && found.programs.length > 0 ? tn("blocked.used", found.programs.length) : undefined}
          actions={
            <Button size="sm" icon={<RefreshCw className="w-3.5 h-3.5" />} onClick={() => void find(path)}>
              {t("large.again")}
            </Button>
          }
        >
          {found === null ? (
            <p className="px-5 pb-4 text-sm text-muted">{t("blocked.unknown")}</p>
          ) : (
            <Programs found={found} asked={asked} onAsk={setAsked} onClose={(p) => void close(p)} />
          )}
        </Card>
      )}
    </>
  );
}

function Programs({
  found,
  asked,
  onAsk,
  onClose,
}: {
  found: BlockingFound;
  asked: number | null;
  onAsk: (number: number | null) => void;
  onClose: (program: Blocker) => void;
}) {
  const { programs, complete, unchecked } = found;
  const all = complete && unchecked === 0;
  return (
    <>
      {!all && (
        <div className="px-5 pb-4 space-y-2">
          {!complete && <InfoBar message={t("blocked.incomplete")} />}
          {unchecked > 0 && <InfoBar message={tn("blocked.unchecked", unchecked)} />}
        </div>
      )}
      {programs.length === 0 && (
        <p className="px-5 py-4 border-t border-line text-sm text-fg">{t(all ? "blocked.none" : "blocked.noneSeen")}</p>
      )}
      {programs.length > 0 && (
        <ul className="divide-y divide-line border-t border-line">
          {programs.map((p) => (
            <li key={p.number} className="px-5 py-3 text-sm">
              <div className="flex items-start gap-4">
                <AppWindow aria-hidden className="w-4 h-4 mt-0.5 text-faint flex-shrink-0" />
                <div className="flex-1 min-w-0">
                  <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                    <bdi className="font-medium text-fg break-words min-w-0">{p.name}</bdi>
                    {p.processes > 1 && <Badge>{tn("blocked.processes", p.processes)}</Badge>}
                  </div>
                  {p.exe && (
                    <div className="text-xs text-faint font-mono break-all selectable"><bdi dir="ltr">{p.exe}</bdi></div>
                  )}
                  {found.folder && p.files.length > 0 && (
                    <ul className="mt-1.5 text-xs text-muted">
                      {p.files.map((f) => (
                        <li key={f}><bdi dir="ltr" className="font-mono break-all selectable">{f}</bdi></li>
                      ))}
                      {p.file_count - p.files.length > 0 && <li>{tn("blocked.moreFiles", p.file_count - p.files.length)}</li>}
                    </ul>
                  )}
                  {p.why && <p className="text-muted mt-1.5">{said(p.why)}</p>}
                </div>
                {p.can_close && (
                  <Button
                    size="sm"
                    disabled={asked === p.number}
                    aria-label={t("blocked.closeName", { name: p.name })}
                    icon={<X className="w-3.5 h-3.5" />}
                    onClick={() => onAsk(p.number)}
                  >
                    {t("blocked.close")}
                  </Button>
                )}
              </div>
              {asked === p.number && (
                <ConfirmBar
                  className="mt-3"
                  message={t("blocked.ask", { name: p.name })}
                  confirmLabel={t("blocked.close")}
                  onConfirm={() => onClose(p)}
                  onCancel={() => onAsk(null)}
                />
              )}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
