/// <reference types="node" />
/** The language files, and that the code takes every word from them. */
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import en from "../i18n/en.json";
import { waitFor } from "@testing-library/react";
import { adoptLanguage, languageChoice, setLanguage, t, tn } from "../i18n";
import { directionOf, languageName, LANGUAGES, matchLanguage, resolveLanguage } from "../i18n/languages";
import { backendReason, cleanupLabel, verifiedBy } from "../i18n/backend";
import { formatList, formatPercent, formatSize, joinSentences } from "../format";

const files = Object.fromEntries(
  Object.entries(
    import.meta.glob<Record<string, string>>("../i18n/*.json", { import: "default", eager: true }),
  ).map(([path, texts]) => [path.slice("../i18n/".length, -".json".length), texts]),
);
const others = Object.keys(files).filter((l) => l !== "en");

/** Every source file outside the tests and the demo's made-up data. */
const sources = import.meta.glob<string>(
  ["../**/*.{ts,tsx}", "!../test/**", "!../demo/**", "!../vite-env.d.ts"],
  { query: "?raw", import: "default", eager: true },
);
const code = Object.values(sources).join("\n");
/** What stands in quotes anywhere: keys are always written out in full. */
const literals = new Set([...code.matchAll(/"([\w-]+(?:\.[\w-]+)+)"/g)].map((m) => m[1]));

const FORMS = /\.(zero|one|two|few|many|other)$/;
const baseOf = (key: string) => key.replace(FORMS, "");
const placeholders = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

/** The plural forms a language tells apart, each with how many counts up to 200 take it. */
function formsOf(language: string): Map<string, number> {
  const rules = new Intl.PluralRules(language);
  const forms = new Map<string, number>(rules.resolvedOptions().pluralCategories.map((f) => [f, 0]));
  for (let n = 0; n <= 200; n++) {
    const form = rules.select(n);
    forms.set(form, (forms.get(form) ?? 0) + 1);
  }
  return forms;
}

/** What a file must hold: every plain text of English, and of every plural its own forms. */
function wantedKeys(language: string): string[] {
  const forms = [...formsOf(language).keys()];
  return [
    ...new Set(
      Object.keys(en).flatMap((k) => (FORMS.test(k) ? forms.map((f) => `${baseOf(k)}.${f}`) : [k])),
    ),
  ].sort();
}

/** The values a text leaves out or makes up, compared with the English one. */
function wrongPlaces(language: string, texts: Record<string, string>): string[] {
  const forms = formsOf(language);
  const english: Record<string, string> = en;
  return wantedKeys(language).filter((key) => {
    const form = FORMS.exec(key)?.[1];
    const wanted = placeholders(english[form ? `${baseOf(key)}.other` : key]);
    const own = placeholders(texts[key] ?? "");
    // "one update" may do without the number, but only where the form stands
    // for a single number: the Russian `one` is also 21.
    const single = form !== undefined && forms.get(form) === 1;
    const drop = (list: string[]) => (single ? list.filter((p) => p !== "n") : list);
    return drop(own).join() !== drop(wanted).join();
  });
}

describe("language files", () => {
  it.each(Object.keys(files))("%s has every key, with exactly the plural forms of the language", (language) => {
    const own = Object.keys(files[language]).filter((k) => !k.startsWith("rust."));
    expect(own.sort()).toEqual(wantedKeys(language));
  });

  it.each(Object.keys(files))("%s fills in the same values", (language) => {
    expect(wrongPlaces(language, files[language])).toEqual([]);
  });

  it.each(others)("%s translates the same words of the Rust side", (language) => {
    const rust = (l: string) => Object.keys(files[l]).filter((k) => k.startsWith("rust.")).sort();
    expect(rust(language)).toEqual(rust("de"));
  });

  it("would notice a form or a number that is missing", () => {
    expect([...formsOf("pl").keys()].sort()).toEqual(["few", "many", "one", "other"]);
    expect([...formsOf("ar").keys()]).toHaveLength(6);
    expect([...formsOf("ja").keys()]).toEqual(["other"]);
    expect(wantedKeys("ar")).toContain("word.files.two");
    const filled = (language: string, one: string) => ({
      ...Object.fromEntries(
        wantedKeys(language).map((k) => {
          const english: Record<string, string> = en;
          return [k, english[FORMS.test(k) ? `${baseOf(k)}.other` : k]];
        }),
      ),
      "word.files.one": one,
    });
    expect(wrongPlaces("ar", filled("ar", "one file"))).toEqual([]);
    expect(wrongPlaces("ru", filled("ru", "one file"))).toEqual(["word.files.one"]);
  });

  it("have no key that nothing uses", () => {
    expect(Object.keys(en).filter((k) => !literals.has(k) && !literals.has(baseOf(k)))).toEqual([]);
  });

  it("have every key the code asks for", () => {
    const known = new Set(Object.keys(en).flatMap((k) => [k, baseOf(k)]));
    const asked = [...code.matchAll(/\btn?\(\s*"([^"]+)"/g)].map((m) => m[1]);
    expect(asked.length).toBeGreaterThan(300);
    expect(asked.filter((k) => !known.has(k))).toEqual([]);
  });

  it.each(Object.keys(files))("%s has no empty text and no dash as punctuation", (language) => {
    for (const [key, text] of Object.entries(files[language])) {
      expect(text.trim(), key).not.toBe("");
      expect(text, key).not.toMatch(/[–—]/);
    }
  });
});

describe("words from the Rust side", () => {
  const rust = (file: string) => readFileSync(`../../crates/odysync-core/src/${file}`, "utf8");

  it("are translated for every cleanup category there is", () => {
    const ids = [...rust("cleanup.rs").matchAll(/CleanupCategory::\w+ => "([a-z-]+)",/g)].map((m) => m[1]);
    expect(ids.length).toBeGreaterThan(10);
    for (const language of others) {
      for (const id of ids) {
        expect(files[language], id).toHaveProperty([`rust.cleanup.${id}`]);
        expect(files[language], id).toHaveProperty([`rust.cleanup.${id}.cost`]);
      }
    }
  });

  it("are recognised by the text the Rust side really sends", async () => {
    const reasons = [...rust("model.rs").matchAll(/SkipReason::[^\n]*=> (?:\{\s*)?f\.write_str\("([^"]+)"\)/g)]
      .map((m) => m[1]);
    expect(reasons.length).toBeGreaterThan(5);
    await setLanguage("de");
    for (const reason of reasons) expect(backendReason(reason), reason).not.toBe(reason);
    expect(backendReason("held by policy: too new")).toMatch(/: too new$/);
    expect(verifiedBy("verified by winget")).toContain("winget");
    await setLanguage("en");
    expect(verifiedBy("verified by the Windows Update Agent")).toBe("verified by the Windows Update Agent");
  });

  it("stay as they came when they are not known", async () => {
    await setLanguage("de");
    expect(backendReason("exit code 1603")).toBe("exit code 1603");
    expect(cleanupLabel({ id: "new-category", label: "Something new" })).toBe("Something new");
    await setLanguage("en");
  });
});

describe("choosing a language", () => {
  const offered = ["en", "de", "nb", "pt-BR", "pt-PT", "zh-Hans", "zh-Hant", "he", "id"];

  it("follows the first language of the system there is a file for", () => {
    expect(resolveLanguage("system", ["de-AT", "en-US"], offered)).toBe("de");
    expect(resolveLanguage("system", ["fr-FR", "de-DE", "en"], offered)).toBe("de");
    expect(resolveLanguage("system", ["fr-FR"], offered)).toBe("en");
    expect(resolveLanguage("en", ["de-DE"], offered)).toBe("en");
    // A choice from a version that had more languages.
    expect(resolveLanguage("xx", ["de-DE"], offered)).toBe("de");
  });

  it.each([
    ["pt-BR", "pt-BR"],
    ["pt", "pt-BR"],
    ["pt-PT", "pt-PT"],
    ["pt-AO", "pt-PT"],
    ["zh-CN", "zh-Hans"],
    ["zh-SG", "zh-Hans"],
    ["zh", "zh-Hans"],
    ["zh-TW", "zh-Hant"],
    ["zh-HK", "zh-Hant"],
    ["zh-Hant-TW", "zh-Hant"],
    ["no", "nb"],
    ["nn-NO", "nb"],
    ["nb-NO", "nb"],
    ["iw-IL", "he"],
    ["in-ID", "id"],
    ["en-GB", "en"],
    ["fr-CA", null],
    ["", null],
    ["not a tag", null],
  ])("takes %s for %s", (tag, language) => {
    expect(matchLanguage(tag, offered)).toBe(language);
  });

  it("does not hand simplified signs to who reads traditional ones", () => {
    expect(matchLanguage("zh-TW", ["en", "zh-Hans"])).toBeNull();
  });

  it("knows which way a language runs and what it calls itself", () => {
    for (const language of ["ar", "he"]) expect(directionOf(language)).toBe("rtl");
    for (const language of ["en", "ja", "zh-Hant"]) expect(directionOf(language)).toBe("ltr");
    expect(LANGUAGES.map(languageName)).toEqual(expect.arrayContaining(["Deutsch", "English"]));
  });

  it("joins lists, sentences and percent the way of the language", async () => {
    expect(formatList(["a", "b"])).toBe("a and b");
    expect(joinSentences(["One.", "", "Two."])).toBe("One. Two.");
    expect(joinSentences(["\u4e00\u3002", "\u4e8c\u3002"])).toBe("\u4e00\u3002\u4e8c\u3002");
    await setLanguage("de");
    expect(formatList(["a", "b", "c"])).toBe("a, b und c");
    expect(formatPercent(0.5)).toBe("50\u00a0%");
    await setLanguage("en");
  });

  it("remembers a choice, forgets it for System, and writes numbers its way", async () => {
    await setLanguage("de");
    expect(localStorage.getItem("odysync.language")).toBe("de");
    expect(document.documentElement.lang).toBe("de");
    expect(tn("home.readyUpdates", 1)).toBe("1 Update bereit");
    expect(tn("home.readyUpdates", 1200)).toBe("1.200 Updates bereit");
    expect(formatSize(5 * 1024 * 1024)).toMatch(/^5,0\sMB$/);
    await setLanguage("system");
    expect(localStorage.getItem("odysync.language")).toBeNull();
    await setLanguage("en");
    expect(t("nav.home")).toBe("Home");
  });
});

/** Names that are the same in every language. */
const NAMES = /^(Odysync|Windows Update|Microsoft Defender|http:\/\/proxy\.example\.com:8080)$/;

describe("the config file", () => {
  it("decides over what the window remembered", async () => {
    await setLanguage("en");
    adoptLanguage("de");
    await waitFor(() => expect(document.documentElement.lang).toBe("de"));
    // A language this version has no texts for: the system's.
    adoptLanguage("xx");
    await waitFor(() => expect(languageChoice()).toBe("system"));
    await setLanguage("en");
  });
});

describe("the source", () => {
  it("names no left and no right, so that it can run the other way", () => {
    const side = /(?<=[\s"`])-?(?:(?:m|p)[lr]-(?:\d|\[|px|auto)|(?:left|right)-(?:\d|\[|px|auto)|(?:border|rounded)-[lr](?=[-\s"`])|text-(?:left|right)(?=[\s"`]))/;
    const found = Object.entries(sources)
      .filter(([file]) => file.endsWith(".tsx"))
      .flatMap(([file, text]) => text.split("\n").map((line) => `${file}: ${line.trim()}`))
      // The macOS window buttons stay on the left.
      .filter((line) => side.test(line) && !line.includes("pl-[84px]"));
    expect(found).toEqual([]);
  });

  it("writes no text of its own", () => {
    const found: string[] = [];
    for (const [file, text] of Object.entries(sources)) {
      if (!file.endsWith(".tsx")) continue;
      const plain = text.replace(/\/\*[^]*?\*\/|^\s*\/\/.*$/gm, "");
      for (const m of plain.matchAll(
        /\b(?:title|label|hint|message|description|subtitle|placeholder|aria-label|confirmLabel|cancelLabel|loadingLabel)="([^"]*[A-Za-z][^"]*)"/g,
      )) {
        found.push(`${file}: ${m[1]}`);
      }
      // Between two tags: a letter that is not inside braces. What starts with
      // a comma is a type parameter followed by code.
      for (const m of plain.matchAll(/(?<![=-])>(?!,)([^<>{}();=]*[A-Za-z]{2}[^<>{}();=]*)<\/?[A-Za-z]/g)) {
        found.push(`${file}: ${m[1].trim()}`);
      }
    }
    expect(found.filter((f) => !NAMES.test(f.slice(f.indexOf(": ") + 2)))).toEqual([]);
  });
});
