/**
 * Which languages there are, and which one a system asks for.
 *
 * A language is offered as soon as its file lies in this folder, named by its
 * tag: `fr.json`, `pt-BR.json`, `zh-Hant.json`. Nothing else has to list it.
 */

type Messages = Record<string, string>;

const FILES = import.meta.glob<Messages>("./*.json", { import: "default" });

const FILE_OF = new Map(
  Object.entries(FILES).map(([path, load]) => [path.slice(2, -".json".length), load]),
);

/** The tag of a language file. */
export type Language = string;

export const LANGUAGES: readonly Language[] = [...FILE_OF.keys()];

export const loadMessages = (language: Language): Promise<Messages> => {
  const load = FILE_OF.get(language);
  return load ? load() : Promise.reject(new Error(`no texts for ${language}`));
};

/** Languages that are asked for under another tag than their file has. */
const SAME: Record<string, string> = { no: "nb", nn: "nb" };

function parse(tag: string) {
  try {
    // Fills in what the tag leaves out: zh-TW is written in Hant, pt is pt-BR.
    const { language, script, region } = new Intl.Locale(tag).maximize();
    return { language: SAME[language] ?? language, script, region };
  } catch {
    return null;
  }
}

/** The offered language that serves `tag`, or null when there is none. */
export function matchLanguage(
  tag: string,
  offered: readonly Language[] = LANGUAGES,
): Language | null {
  const wanted = parse(tag);
  if (!wanted) return null;
  // Another script is not the same language to whoever has to read it.
  const near = offered
    .map((id) => ({ id, ...parse(id) }))
    .filter((o) => o.language === wanted.language && o.script === wanted.script);
  // Portuguese outside Brazil follows Portugal.
  const region = wanted.language === "pt" && wanted.region !== "BR" ? "PT" : wanted.region;
  return (near.find((o) => o.region === region) ?? near[0])?.id ?? null;
}

/** The first language of the system there is a file for, else English. */
export function resolveLanguage(
  wanted: "system" | Language,
  system: readonly string[],
  offered: readonly Language[] = LANGUAGES,
): Language {
  if (wanted !== "system" && offered.includes(wanted)) return wanted;
  for (const tag of system) {
    const match = matchLanguage(tag, offered);
    if (match) return match;
  }
  return "en";
}

/** What is written in Arabic or Hebrew letters runs from right to left: Persian and Urdu too. */
export function directionOf(language: Language): "ltr" | "rtl" {
  const script = parse(language)?.script;
  return script === "Arab" || script === "Hebr" ? "rtl" : "ltr";
}

/** The browser engine of the window has no names, dates or lists in Georgian. */
const OWN_NAME: Record<string, string> = { ka: "ქართული" };

/** A language in its own words, "Deutsch", for the choice in Settings. */
export function languageName(language: Language): string {
  if (Object.hasOwn(OWN_NAME, language)) return OWN_NAME[language];
  const name = new Intl.DisplayNames(language, { type: "language" }).of(language) ?? language;
  return name.charAt(0).toLocaleUpperCase(language) + name.slice(1);
}
