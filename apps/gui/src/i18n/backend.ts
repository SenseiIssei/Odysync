/**
 * Words the Rust side sends. Every one comes with a stable id, and the texts
 * are the `rust.` keys of the language files. What a tool, Windows or a program
 * called itself said is a value inside them and stays as it is.
 *
 * An id without a text is shown in the English the Rust side sent along;
 * src/test/i18n.test.ts looks through the Rust sources so that this only
 * happens between two versions.
 */
import { formatCelsius, formatPercent, formatSize } from "../format";
import { t, tnOr, tOr } from "./index";
import type { CleanupItemDto, Reason, Said } from "../types";

/** Values that are written differently from language to language. */
const WRITTEN: Record<string, (value: number) => string> = {
  free: (value) => formatSize(value),
  needed: (value) => formatSize(value),
  percent: (value) => formatPercent(value / 100),
  before: (value) => formatPercent(value / 100),
  celsius: (value) => formatCelsius(value),
  // A name, not a number: no thousands separator.
  code: String,
};

/** A sentence from the Rust side in the chosen language. */
export function said(sentence: Said | Reason): string {
  const { id, args } = sentence;
  const values = Object.fromEntries(
    Object.entries(args ?? {}).map(([name, value]) => {
      if (typeof value === "number") {
        return [name, Object.hasOwn(WRITTEN, name) ? WRITTEN[name](value) : value];
      }
      const text = String(value);
      return [name, name === "source" ? sourceName(text, text) : text];
    }),
  );
  const key = id === "reason.held" && values.note ? "rust.reason.heldNote" : `rust.${id}`;
  // What decides between singular and plural.
  const count = Number(args?.n ?? args?.hours);
  const english = "en" in sentence ? sentence.en : String(values.detail ?? id);
  return Number.isNaN(count) ? tOr(key, english, values) : tnOr(key, count, english, values);
}

/** The same for a field that older versions sent without an id. */
export const saidOr = (sentence: Said | null | undefined, plain: string): string =>
  sentence ? said(sentence) : plain;

/** An update source; most of them are called by a product name. */
export const sourceName = (kind: string, name: string) => tOr(`rust.source.${kind}`, name);

export const cleanupLabel = (item: Pick<CleanupItemDto, "id" | "label">) =>
  tOr(`rust.cleanup.${item.id}`, item.label);

export const cleanupConsequence = (item: CleanupItemDto) =>
  tOr(`rust.cleanup.${item.id}.cost`, item.consequence);

/** The checkers that are a description and not a name. */
const CHECKERS: Record<string, string> = {
  "the Windows Update Agent": "windowsUpdateAgent",
  "the Microsoft Store": "microsoftStore",
};

/** "verified by winget", as `Verification::label` words it. */
export function verifiedBy(label: string): string {
  const by = /^verified by (.*)$/.exec(label);
  if (!by) return label === "not verified" ? tOr("rust.checker.none", label) : label;
  const id = Object.hasOwn(CHECKERS, by[1]) ? CHECKERS[by[1]] : null;
  return t("settings.verifiedBy", { name: id ? tOr(`rust.checker.${id}`, by[1]) : by[1] });
}
