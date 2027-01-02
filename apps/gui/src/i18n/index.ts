/**
 * The words of the app: one text file per language, and the few functions
 * that read them.
 *
 * Only the language in use is loaded. A sentence is always one text with places
 * for its values, never put together from parts: word order, commas and the
 * colon are different elsewhere. That every key exists in every file, is
 * used somewhere and has the same placeholders is asserted by
 * src/test/i18n.test.ts, and that a key exists at all by the compiler.
 *
 * What a program or a system tool said (an error, a log line, the name of an
 * update) is never translated.
 */
import { useSyncExternalStore } from "react";
import type en from "./en.json";
import {
  directionOf,
  LANGUAGES,
  loadMessages,
  matchLanguage,
  resolveLanguage,
  type Language,
} from "./languages";
import { OWN_WORDS, type OwnWords } from "./own-words";

export type Key = keyof typeof en;
/**
 * `"updates.ready"` for `updates.ready.one`, `updates.ready.other` and whatever
 * further forms a language has: Polish has a `few` and a `many`, Arabic all six.
 */
type PluralKey = Key extends infer K ? (K extends `${infer Base}.other` ? Base : never) : never;
type Params = Record<string, string | number>;

export type LanguageChoice = "system" | Language;

const STORAGE_KEY = "odysync.language";

let messages: Record<string, string> = {};
let current: Language = "en";
let locale = "en";
let numbers = "en";
let plurals = new Intl.PluralRules("en");
let rightToLeft = false;
let choice: LanguageChoice = "system";
const listeners = new Set<() => void>();

const isLanguage = (v: string | null): v is Language => v !== null && LANGUAGES.includes(v);

function readChoice(): LanguageChoice {
  // `?lang=de` pins a language for the browser demo and its screenshots.
  const forced = new URLSearchParams(window.location.search).get("lang");
  if (isLanguage(forced)) return forced;
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    return isLanguage(saved) ? saved : "system";
  } catch {
    return "system";
  }
}

async function apply(next: LanguageChoice) {
  const system = navigator.languages ?? [navigator.language];
  const language = resolveLanguage(next, system);
  messages = await loadMessages(language);
  choice = next;
  current = language;
  // The region decides how dates and numbers look: de-AT is not de-DE.
  const region = system.find((tag) => matchLanguage(tag) === language) ?? language;
  // Versions, the tray and the texts themselves are written with 0 to 9, so
  // Persian, Bengali and Marathi do not mix them with digits of their own.
  locale = new Intl.Locale(region, { numberingSystem: "latn" }).toString();
  const like = OWN_WORDS[language]?.numbers?.like;
  numbers = like ? `${like}-u-nu-latn` : locale;
  plurals = new Intl.PluralRules(language);
  const direction = directionOf(language);
  rightToLeft = direction === "rtl";
  document.documentElement.lang = language;
  document.documentElement.dir = direction;
  for (const listener of listeners) listener();
}

/** Load the saved or the system's language. Call before the first render. */
export const loadLanguage = () => apply(readChoice());

export function setLanguage(next: LanguageChoice): Promise<void> {
  try {
    if (next === "system") localStorage.removeItem(STORAGE_KEY);
    else localStorage.setItem(STORAGE_KEY, next);
  } catch {
    // The choice still applies to this session.
  }
  return apply(next);
}

/**
 * What the config file says, once it is read. It is the one that counts; the
 * browser storage only spares the window a flash of the wrong language.
 */
export function adoptLanguage(saved: string | null) {
  const next = isLanguage(saved) ? saved : "system";
  if (next !== choice) void setLanguage(next);
}

/** The language in use. Whatever is keyed by it renders anew when it changes. */
export function useLanguage(): Language {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => current,
  );
}

export const languageChoice = () => choice;
/** For `Intl` and the `toLocale…` functions. */
export const getLocale = () => locale;
/** The same for numbers and the time of day. */
export const getNumberLocale = () => numbers;
/** What the engine has no words for in this language. */
export const ownWords = (): OwnWords | undefined => OWN_WORDS[current];
export const isRightToLeft = () => rightToLeft;

/**
 * Keeps a program name or a path in one piece inside a sentence that runs the
 * other way (the Unicode marks "first strong isolate" and its end).
 */
export const isolate = (text: string) => (rightToLeft ? `\u2068${text}\u2069` : text);

function fill(message: string, params?: Params): string {
  // A command in backticks reads left to right in every language.
  const text = rightToLeft ? message.replace(/`[^`]+`/g, isolate) : message;
  if (!params) return text;
  return text.replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = params[name];
    if (value === undefined) return whole;
    if (typeof value === "number") return value.toLocaleString(numbers);
    return isolate(value);
  });
}

export function t(key: Key, params?: Params): string {
  return fill(messages[key] ?? key, params);
}

/** The form for `n`, which also fills `{n}`. */
export function tn(key: PluralKey, n: number, params?: Params): string {
  const text = messages[`${key}.${plurals.select(n)}`] ?? messages[`${key}.other`];
  return fill(text ?? key, { n, ...params });
}

/**
 * A text the Rust side sends in English next to a stable id. What it sends is
 * the fallback, so an id this version does not know still says something.
 */
export function tOr(key: string, fallback: string, params?: Params): string {
  const text = messages[key];
  return text === undefined ? fallback : fill(text, params);
}

/** `tOr` in the form for `n`, if the text has forms. */
export function tnOr(key: string, n: number, fallback: string, params?: Params): string {
  const form = [`${key}.${plurals.select(n)}`, `${key}.other`].find((k) => k in messages);
  return tOr(form ?? key, fallback, params);
}
