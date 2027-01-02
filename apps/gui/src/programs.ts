/** The list of installed programs, put together from Windows' own and the update sources'. */
import { getLocale } from "./i18n";
import type { InstalledPackageDto, InstalledProgramDto, Updater } from "./types";

export interface ProgramRow {
  /** Tells the rows apart. */
  row: string;
  /** What to uninstall it by; null for a package only an update source knows. */
  key: string | null;
  name: string;
  version: string | null;
  publisher: string | null;
  size: number | null;
  /** YYYY-MM-DD */
  date: string | null;
  canUninstall: boolean;
  /** The id updates have, `backend:id`. */
  id: string | null;
  /** The source of a package that is no program of its own. */
  source: string | null;
  /** Whether Odysync updates it. */
  cared: boolean;
  /** Who updates it if Odysync does not; null when nobody is known. */
  updater: Updater | null;
  /** The publisher's page. */
  page: string | null;
}

export type SortBy = "name" | "publisher" | "size" | "date";

/** `backend:id`, whether or not the id already starts with its source. */
export const fullId = (p: { backend: string; id: string }) =>
  p.id.startsWith(`${p.backend}:`) ? p.id : `${p.backend}:${p.id}`;

/** Nothing said is nothing known, and no program takes up zero bytes. */
const known = <T,>(value: T | null | undefined): T | null => value || null;

/**
 * `cared` counts the programs Odysync updates, of `total` programs. It is null
 * where that cannot be told: without a list of programs, or when it does not
 * say which package a program is.
 */
export function programRows(
  programs: InstalledProgramDto[],
  packages: InstalledPackageDto[],
): { all: ProgramRow[]; cared: number | null; total: number } {
  const byId = new Map(packages.map((p) => [fullId(p), p]));
  // Sources like winget list the same programs under the same name.
  const byName = new Map(packages.map((p) => [p.name.toLowerCase(), p]));
  const used = new Set<string>();
  const all = programs.map((p): ProgramRow => {
    const same = byName.get(p.name.toLowerCase());
    const id = known(p.package) ?? (same ? fullId(same) : null);
    if (id !== null) used.add(id);
    if (same) used.add(fullId(same));
    return {
      row: `program:${p.key}`,
      key: p.key,
      name: p.name,
      version: known(p.version) ?? known(id === null ? null : byId.get(id)?.version),
      publisher: known(p.publisher),
      size: known(p.size_bytes),
      date: known(p.installed_on),
      canUninstall: p.can_uninstall,
      id,
      source: null,
      cared: id !== null,
      updater: id === null ? known(p.updater) : null,
      page: known(p.page),
    };
  });
  const cared = all.filter((r) => r.cared).length;
  const seen = new Set<string>();
  for (const p of packages) {
    const id = fullId(p);
    if (used.has(id) || seen.has(id)) continue;
    seen.add(id);
    all.push({
      row: `package:${id}`,
      key: null,
      name: p.name,
      version: known(p.version),
      publisher: null,
      size: null,
      date: null,
      canUninstall: false,
      id,
      source: p.backend,
      cared: true,
      updater: null,
      page: null,
    });
  }
  const tells = programs.some((p) => p.package !== undefined);
  return { all, cared: tells ? cared : null, total: programs.length };
}

/** What is unknown comes last, whichever way round. */
export function sortRows(rows: ProgramRow[], by: SortBy, down: boolean): ProgramRow[] {
  const { compare } = new Intl.Collator(getLocale(), { numeric: true, sensitivity: "base" });
  const sign = down ? -1 : 1;
  return rows.toSorted((a, b) => {
    const x = a[by];
    const y = b[by];
    if (x !== y) {
      if (x === null) return 1;
      if (y === null) return -1;
      const order = typeof x === "number" ? x - (y as number) : compare(x, y as string);
      if (order !== 0) return sign * order;
    }
    return compare(a.name, b.name);
  });
}
