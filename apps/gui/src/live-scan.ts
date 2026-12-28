/**
 * The list while a check is running: what each source has answered so far, over
 * what was known before. The finished check stays the final word.
 */
import type { ScanResult, SourceAnswer } from "./types";

export type Answers = ReadonlyMap<string, SourceAnswer>;

/** A source's current answer replaces what it said earlier in the same check. */
export const withAnswer = (answers: Answers, answer: SourceAnswer): Answers =>
  // One that could not be asked has nothing to say: what is there stays.
  answer.origin === "failed" ? answers : new Map(answers).set(answer.backend, answer);

/** Sources that were really asked in this check. Everything else is from before. */
export const askedSources = (answers: Answers): ReadonlySet<string> =>
  new Set([...answers.values()].filter((a) => a.origin === "checked").map((a) => a.backend));

/** Every source keeps its place in the list, so rows do not jump about. */
function replaced<T extends { backend: string }>(
  before: T[],
  answers: Answers,
  of: (answer: SourceAnswer) => T[],
): T[] {
  const placed = new Set<string>();
  const rows = before.flatMap((row) => {
    const answer = answers.get(row.backend);
    if (!answer) return [row];
    if (placed.has(row.backend)) return [];
    placed.add(row.backend);
    return of(answer);
  });
  for (const [backend, answer] of answers) if (!placed.has(backend)) rows.push(...of(answer));
  return rows;
}

export function liveScan(before: ScanResult | null, answers: Answers): ScanResult | null {
  if (answers.size === 0) return before;
  const actionable = replaced(before?.actionable ?? [], answers, (a) => a.actionable);
  const skipped = replaced(before?.skipped ?? [], answers, (a) => a.skipped);
  // Nothing found yet is not "nothing found".
  if (before === null && actionable.length + skipped.length === 0) return null;
  return {
    actionable,
    skipped,
    total: actionable.length + skipped.length,
    failed_backends: before?.failed_backends ?? [],
    exploited_checked: before?.exploited_checked,
  };
}
