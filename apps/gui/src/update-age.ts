import { formatAge } from "./format";
import { t } from "./i18n";
import type { ScanResult, UpdateDto } from "./types";

/** "Released 2 days ago", or since when Odysync knows it; nothing if neither is known. */
export function ageOf({ released, first_seen }: UpdateDto): string | null {
  if (released) return t("updates.released", { when: formatAge(released) });
  return first_seen ? t("updates.firstSeen", { when: formatAge(first_seen) }) : null;
}

const urgentFirst = <T extends { exploited?: unknown[] }>(rows: T[]): T[] =>
  rows.some((r) => r.exploited?.length)
    ? [...rows.filter((r) => r.exploited?.length), ...rows.filter((r) => !r.exploited?.length)]
    : rows;

/** What closes a hole attackers use comes first; otherwise the order stays. */
export const inOrder = (scan: ScanResult): ScanResult => ({
  ...scan,
  actionable: urgentFirst(scan.actionable),
  skipped: urgentFirst(scan.skipped),
});
