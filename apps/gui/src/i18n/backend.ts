/**
 * Words the Rust side sends in English. The fixed ones are translated here by
 * their id or their exact text; whatever is not known is shown as it came.
 *
 * The translations are the `rust.` keys of a language file. English has none:
 * there the original is the text. Comparing texts is the way out for as long
 * as the Rust side sends no id for them.
 */
import { t, tOr } from "./index";
import type { CleanupItemDto } from "../types";

/** Why an update was held back; the wording is `SkipReason` in odysync-core. */
const REASONS: Record<string, string> = {
  "requires administrator privileges": "admin",
  "held by policy": "held",
  "excluded by configuration": "excluded",
  "offered version is not newer": "notNewer",
  "installed version could not be determined": "installedUnknown",
  "offered version could not be determined": "offeredUnknown",
  "Microsoft Store apps cannot be updated from an elevated process": "storeElevated",
  "cancelled before it was started": "cancelled",
  cancelled: "cancelled",
  "released, offered again after the next scan": "released",
};

export function backendReason(reason: string): string {
  // A hold can carry a note of the user's own.
  const note = /^held by policy: (.*)$/s.exec(reason);
  if (note) return tOr("rust.reason.heldNote", reason, { note: note[1] });
  const id = Object.hasOwn(REASONS, reason) ? REASONS[reason] : null;
  return id ? tOr(`rust.reason.${id}`, reason) : reason;
}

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
