import { useState } from "react";
import * as api from "../api";
import { errorText, formatList } from "../format";
import { t } from "../i18n";
import { said } from "../i18n/backend";
import { fullId } from "../programs";
import type { UndoOutlookDto, UpdateDto } from "../types";

/** Says before installing which of the ticked updates can be taken back. Asked only when opened. */
export function UndoOutlook({ selected }: { selected: UpdateDto[] }) {
  // Only what Odysync installs itself; winget and the others keep nothing.
  const own = selected.filter((u) => u.backend === "direct");
  const wanted = own.map(fullId).join("\n");
  const [answer, setAnswer] = useState<{ for: string; list: UndoOutlookDto[] } | null>(null);
  const [error, setError] = useState<string | null>(null);

  const ask = async () => {
    setError(null);
    try {
      setAnswer({ for: wanted, list: await api.undoOutlook(own.map(fullId)) });
    } catch (e) {
      setError(errorText(e));
    }
  };

  if (own.length === 0) return null;
  const nameOf = (id: string) => own.find((u) => fullId(u) === id)?.name ?? id;
  const list = answer?.for === wanted ? answer.list : null;
  const can = list?.filter((o) => o.can).map((o) => nameOf(o.id)) ?? [];
  return (
    // Another selection is another question: closed again until it is asked.
    <details
      key={wanted}
      className="px-5 py-3 border-b border-line text-sm"
      onToggle={(e) => {
        if (e.currentTarget.open && list === null) void ask();
      }}
    >
      <summary className="cursor-pointer w-fit text-muted">{t("undo.ask")}</summary>
      <div className="mt-2 space-y-1 text-muted">
        {error !== null && <p className="text-danger">{error}</p>}
        {error === null && list === null && <p>{t("action.checking")}</p>}
        {can.length > 0 && <p>{t("undo.can", { names: formatList(can) })}</p>}
        {list?.map((o) => o.why && <p key={o.id}>{said(o.why)}</p>)}
        {list !== null && own.length < selected.length && <p>{t("undo.others")}</p>}
      </div>
    </details>
  );
}
