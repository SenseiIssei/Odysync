/** The words the window's engine lacks, against the language data Node has. */
import { afterAll, describe, expect, it } from "vitest";
import { formatAge, formatDate, formatDay, formatList, formatPercent, formatSeconds, formatSize } from "../format";
import { setLanguage } from "../i18n";
import { OWN_WORDS } from "../i18n/own-words";

const GB = 1024 ** 3;
const plain = (text: string) => text.replace(/[\u00a0\u202f]/g, " ");

describe.each(Object.keys(OWN_WORDS))("own words for %s", (language) => {
  afterAll(() => setLanguage("en"));

  it("are those of the language data", async () => {
    await setLanguage(language);
    const date = new Intl.DateTimeFormat(language, { dateStyle: "medium" });
    for (let month = 0; month < 12; month++) {
      const day = new Date(2026, month, 15);
      expect(formatDay(day.getTime())).toBe(plain(date.format(day)));
    }
    const list = new Intl.ListFormat(language, { type: "conjunction" });
    for (const items of [[], ["A"], ["A", "B"], ["A", "B", "C"]]) {
      expect(formatList(items)).toBe(list.format(items));
    }
    const ago = new Intl.RelativeTimeFormat(language, { numeric: "auto" });
    for (const days of [0, 1, 3, 25]) {
      const then = new Date();
      then.setDate(then.getDate() - days);
      expect(formatAge(then.toISOString())).toBe(plain(ago.format(-days, "day")));
    }
    expect(formatPercent(0.5)).toBe(plain((0.5).toLocaleString(language, { style: "percent" })));
  });

  it("leave nothing out in a size, a duration or a date with its time", async () => {
    await setLanguage(language);
    const number = (1.5).toLocaleString(language);
    expect(formatSize(1.5 * GB)).toContain(number);
    expect(formatSeconds(1500)).toContain(number);
    expect(formatDate(new Date(2026, 9, 5, 14, 2).getTime())).toMatch(/2026.*\d:02/);
    expect(formatSize(7)).toMatch(/^7 \S+$/);
  });
});
