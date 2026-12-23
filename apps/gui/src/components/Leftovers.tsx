/** What programs that are gone left behind: found on request, removed only when picked. */

import { useState, type ReactNode } from "react";
import { FileSearch, FolderOpen, Trash2 } from "lucide-react";
import * as api from "../api";
import { errorText, joinSentences } from "../format";
import { t } from "../i18n";
import { said } from "../i18n/backend";
import { isRemoval } from "../removals";
import { useStore } from "../store-context";
import type { OrphansDto, RemovedOrphanDto, Said } from "../types";
import { Changes } from "./Changes";
import { Button, Card, Checkbox, ErrorBar, SuccessBar, WarningBar } from "./ui";

const NOTHING: ReadonlySet<number> = new Set();

export function Leftovers({ elevated }: { elevated: boolean }) {
  const { changes } = useStore();
  const [found, setFound] = useState<OrphansDto | null>(null);
  const [picked, setPicked] = useState<ReadonlySet<number>>(NOTHING);
  const [removed, setRemoved] = useState<RemovedOrphanDto[] | null>(null);
  const [busy, setBusy] = useState<"find" | "remove" | null>(null);
  const [error, setError] = useState<string | null>(null);

  const find = async () => {
    setBusy("find");
    setPicked(NOTHING);
    setRemoved(null);
    setError(null);
    try {
      setFound(await api.findOrphans());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const remove = async () => {
    setBusy("remove");
    setRemoved(null);
    setError(null);
    try {
      const result = await api.removeOrphans([...picked]);
      const gone = new Set(result.filter((r) => r.stays === null).map((r) => r.id));
      setRemoved(result);
      setPicked(NOTHING);
      setFound(
        (f) =>
          f && {
            ...f,
            shortcuts: f.shortcuts.filter((s) => !gone.has(s.id)),
            programs: f.programs.filter((p) => !gone.has(p.id)),
          },
      );
    } catch (e) {
      setError(errorText(e));
    }
    // Even a failed attempt may have removed something, and this is the way back.
    await Promise.allSettled([changes.reload()]);
    setBusy(null);
  };

  const toggle = (id: number, on: boolean) =>
    setPicked((prev) => {
      const next = new Set(prev);
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });

  const show = (path: string) => {
    setError(null);
    api
      .revealPath(path)
      .catch((e: unknown) => setError(t("large.showFailed", { name: path, error: errorText(e) })));
  };

  const row = (item: { id: number; needs_admin: boolean }, label: string) => ({
    label: t("files.pick", { name: label }),
    checked: picked.has(item.id),
    locked: item.needs_admin && !elevated,
    disabled: busy !== null,
    refused: removed?.find((r) => r.id === item.id)?.stays ?? null,
    onChange: (on: boolean) => toggle(item.id, on),
  });

  const stayed = removed?.filter((r) => r.stays !== null).length ?? 0;
  const gone = (removed?.length ?? 0) - stayed;
  const outcome = joinSentences([
    gone > 0 ? t("leftovers.removed", { n: gone }) : "",
    stayed > 0 ? t("leftovers.stayed", { n: stayed }) : "",
  ]);
  const any = found !== null && found.shortcuts.length + found.programs.length > 0;

  return (
    <>
      <Card
        title={t("leftovers.title")}
        description={t("leftovers.hint")}
        padded={false}
        actions={
          <Button
            size="sm"
            onClick={() => void find()}
            busy={busy === "find"}
            disabled={busy !== null}
            icon={<FileSearch className="w-3.5 h-3.5" />}
          >
            {t(found ? "large.again" : "leftovers.find")}
          </Button>
        }
      >
        {found && (
          <>
            {found.shortcuts.length > 0 && (
              <Group title={t("leftovers.shortcuts")}>
                {found.shortcuts.map((s) => (
                  <Row
                    key={s.id}
                    name={s.name}
                    details={<bdi dir="ltr" className="font-mono">{s.path}</bdi>}
                    missing={s.target}
                    {...row(s, s.path)}
                    action={
                      <Button
                        size="sm"
                        variant="ghost"
                        icon={<FolderOpen className="w-3.5 h-3.5" />}
                        aria-label={t("large.showName", { name: s.path })}
                        onClick={() => show(s.path)}
                      >
                        {t("large.show")}
                      </Button>
                    }
                  />
                ))}
              </Group>
            )}
            {found.programs.length > 0 && (
              <Group title={t("leftovers.entries")}>
                {found.programs.map((p) => (
                  <Row
                    key={p.id}
                    name={p.name}
                    details={[p.version, p.publisher].filter(Boolean).map((part, i) => (
                      <span key={i}>
                        {i > 0 && " · "}
                        <bdi>{part}</bdi>
                      </span>
                    ))}
                    missing={p.folder}
                    {...row(p, p.name)}
                  />
                ))}
              </Group>
            )}
            {!any && (
              <p className="px-5 py-4 border-t border-line text-sm text-muted">{t("leftovers.none")}</p>
            )}
            <p className="px-5 py-3 border-t border-line text-xs text-faint">
              {t("leftovers.looked", { shortcuts: found.shortcuts_seen, programs: found.programs_seen })}
            </p>
          </>
        )}
        {(any || removed || error) && (
          <div className="sticky bottom-0 border-t border-line bg-surface rounded-b-xl px-5 py-3 space-y-3">
            {error && <ErrorBar message={error} />}
            {removed && (stayed > 0 ? <WarningBar message={outcome} /> : <SuccessBar message={outcome} />)}
            {any && (
              <div className="flex flex-wrap items-center justify-between gap-3">
                <span className="flex-1 min-w-[240px] text-sm text-muted">{t("leftovers.undoHint")}</span>
                <Button
                  size="sm"
                  variant="primary"
                  busy={busy === "remove"}
                  disabled={picked.size === 0 || busy !== null}
                  onClick={() => void remove()}
                  icon={<Trash2 className="w-3.5 h-3.5" />}
                >
                  {picked.size === 0 ? t("files.nonePicked") : t("leftovers.remove", { n: picked.size })}
                </Button>
              </div>
            )}
          </div>
        )}
      </Card>
      <Changes only={isRemoval} />
    </>
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="border-t border-line py-2">
      <h3 className="px-5 py-1 text-sm font-medium text-fg">{title}</h3>
      <ul>{children}</ul>
    </section>
  );
}

function Row({
  name,
  details,
  missing,
  label,
  checked,
  locked,
  disabled,
  refused,
  onChange,
  action,
}: {
  name: string;
  details: ReactNode;
  /** What it leads to, or where the program was. */
  missing: string;
  label: string;
  checked: boolean;
  /** Needs administrator rights that are not there. */
  locked: boolean;
  disabled: boolean;
  refused: Said | null;
  onChange: (on: boolean) => void;
  action?: ReactNode;
}) {
  return (
    <li className="flex items-start gap-3 px-5 py-2.5 [content-visibility:auto] [contain-intrinsic-size:auto_80px]">
      <span className="w-4 flex-shrink-0 mt-0.5">
        <Checkbox label={label} checked={checked} disabled={disabled || locked} onChange={onChange} />
      </span>
      <div className="flex-1 min-w-0 text-sm">
        <bdi className="font-medium text-fg break-words selectable">{name}</bdi>
        <div className="text-xs text-muted break-all selectable">{details}</div>
        <div className="text-xs text-faint break-all selectable">
          {t("leftovers.missing")}{" "}
          <bdi dir="ltr" className="font-mono">{missing}</bdi>
        </div>
        {locked && <p className="text-xs text-muted mt-0.5">{t("leftovers.locked")}</p>}
        {refused && <p className="text-sm text-warning mt-0.5">{said(refused)}</p>}
      </div>
      {action}
    </li>
  );
}
