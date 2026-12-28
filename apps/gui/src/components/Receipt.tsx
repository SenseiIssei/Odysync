import { formatDate } from "../format";
import { t } from "../i18n";
import type { HistoryEntryDto } from "../types";
import { Facts } from "./ui";

/** What is known about one update afterwards: where from, what, by whom. */
export function Receipt({ entry }: { entry: HistoryEntryDto }) {
  const { receipt, confirmed_version: confirmed, taken_back: back } = entry;
  const code = (text: string) => (
    <bdi dir="ltr" className="font-mono text-xs break-all">
      {text}
    </bdi>
  );
  const facts: [string, React.ReactNode][] = [];
  if (confirmed) facts.push([t("receipt.confirmed"), <bdi key="v">{confirmed}</bdi>]);
  if (back) facts.push([t("receipt.takenBack"), formatDate(back)]);
  if (receipt) {
    facts.push([t("receipt.url"), code(receipt.url)], [t("receipt.sha256"), code(receipt.sha256)]);
    if (receipt.signer) facts.push([t("receipt.signer"), code(receipt.signer)]);
  }
  return (
    <details className="mt-1 text-sm">
      <summary className="cursor-pointer text-muted">
        {t("receipt.show")}
        <span className="sr-only"> <bdi>{entry.package}</bdi></span>
      </summary>
      <div className="mt-2 space-y-2">
        {facts.length > 0 && <Facts items={facts} />}
        {!receipt && <p className="text-muted">{t("receipt.none")}</p>}
      </div>
    </details>
  );
}
