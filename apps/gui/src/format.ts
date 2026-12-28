/** Formatting helpers shared by every page. */

import { getLocale, isolate, t, type Key } from "./i18n";
import { said } from "./i18n/backend";
import type { Said } from "./types";

const UNITS = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"];

/** "5.0 MB", and what a language makes of it: "5,0 Mo", "5,0 МБ". */
export function formatSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "-";
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  // Whole kilobytes, one decimal from megabytes up.
  const digits = unit >= 2 ? 1 : 0;
  const text = value.toLocaleString(getLocale(), {
    style: "unit",
    unit: UNITS[unit],
    unitDisplay: unit === 0 ? "long" : "short",
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
  // Windows writes it with a capital.
  return text.replace("kB", "KB");
}

/** A part of 1 as "50%", "50 %" or "%50". */
export const formatPercent = (part: number): string =>
  part.toLocaleString(getLocale(), { style: "percent" });

export const formatCelsius = (degrees: number): string =>
  degrees.toLocaleString(getLocale(), { style: "unit", unit: "celsius" });

/** How long something took, "1.4 sec". */
export const formatSeconds = (ms: number): string =>
  (ms / 1000).toLocaleString(getLocale(), {
    style: "unit",
    unit: "second",
    maximumFractionDigits: 1,
  });

/** "a, b, and c", the way the language joins a list. */
export const formatList = (items: string[]): string =>
  new Intl.ListFormat(getLocale(), { type: "conjunction" }).format(items.map(isolate));

/** Whole sentences one after the other; Chinese and Japanese put no space. */
export const joinSentences = (sentences: string[]): string =>
  sentences.reduce((all, next) =>
    !all || !next ? all + next : /[\u3002\uff01\uff1f]$/.test(all) ? all + next : `${all} ${next}`,
  "");

/** Dates coming out of PowerShell/WMI are not always parseable — never throw. */
export function formatDate(value: string | number): string {
  if (!value) return "-";
  const d = new Date(value);
  if (Number.isNaN(d.getTime())) return String(value);
  return d.toLocaleString(getLocale(), { dateStyle: "medium", timeStyle: "short" });
}

/** The day alone. */
export const formatDay = (value: string | number): string =>
  new Date(value).toLocaleDateString(getLocale(), { dateStyle: "medium" });

/** "winget: no answer", a name and what there is to say about it. */
export const labelled = (label: string, text: string): string => t("word.labelled", { label, text });

/** "today, 14:02" and "yesterday, 09:10"; the plain date before that. */
export function formatRecent(value: string | number): string {
  const d = new Date(value);
  if (Number.isNaN(d.getTime())) return String(value);
  const midnight = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((midnight(d) - midnight(new Date())) / 86_400_000);
  if (days !== 0 && days !== -1) {
    return d.toLocaleDateString(getLocale(), { dateStyle: "medium" });
  }
  const day = new Intl.RelativeTimeFormat(getLocale(), { numeric: "auto" }).format(days, "day");
  return t("word.dayTime", {
    day,
    time: d.toLocaleTimeString(getLocale(), { timeStyle: "short" }),
  });
}

/** "today", "2 days ago"; the plain date after a month. */
export function formatAge(value: string): string {
  const d = new Date(value);
  if (Number.isNaN(d.getTime())) return value;
  const midnight = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  // A clock that is wrong does not make it come from the future.
  const days = Math.max(0, Math.round((midnight(new Date()) - midnight(d)) / 86_400_000));
  if (days > 30) return formatDay(value);
  return new Intl.RelativeTimeFormat(getLocale(), { numeric: "auto" }).format(-days, "day");
}

/** Codes the command layer rejects with, in words. */
const ERROR_CODES: Record<string, Key> = {
  "apply-running": "error.applyRunning",
  "other-run": "rust.apply.otherRun",
  cancelled: "error.cancelled",
};

/** Whether a command was refused because an update is being installed. */
export function isApplyRunning(e: unknown): boolean {
  return e === "apply-running" || (e instanceof Error && e.message === "apply-running");
}

/** A reason the Rust side sends with an id of its own. */
const isSaid = (e: unknown): e is Said =>
  typeof e === "object" && e !== null && "id" in e && "en" in e;

export function errorText(e: unknown): string {
  if (e instanceof Error) return errorText(e.message);
  if (typeof e === "string") return Object.hasOwn(ERROR_CODES, e) ? t(ERROR_CODES[e]) : e;
  if (isSaid(e)) return said(e);
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}
