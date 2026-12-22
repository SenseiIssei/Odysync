/** Every page once in German: a key or an English text that got through shows here. */
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { act, render } from "@testing-library/react";
import en from "../i18n/en.json";
import de from "../i18n/de.json";
import { setLanguage } from "../i18n";
import { TABS } from "../nav";
import App from "../App";

const german: Record<string, string> = de;

describe("every page in German", () => {
  beforeAll(() => setLanguage("de"));
  afterAll(() => setLanguage("en"));

  it.each(TABS)("%s shows words, not keys or empty places", async (tab) => {
    localStorage.setItem("odysync.activeTab", tab);
    const { container, unmount } = render(<App />);
    // The page is loaded, and the demo has answered.
    await act(() => new Promise((resolve) => setTimeout(resolve, 900)));
    const heading = container.querySelector("h1");
    expect(heading?.textContent).toBeTruthy();
    const attributes = [...container.querySelectorAll("[aria-label], [title], [placeholder]")].flatMap((e) =>
      ["aria-label", "title", "placeholder"].map((a) => e.getAttribute(a) ?? ""),
    );
    const walker = document.createTreeWalker(container, NodeFilter.SHOW_TEXT);
    const texts = [...attributes];
    while (walker.nextNode()) texts.push(walker.currentNode.textContent ?? "");
    const english = new Set(
      Object.entries(en).filter(([k, v]) => german[k] !== v).map(([, v]) => v),
    );
    // Words that are German as well, or a name in the demo's data.
    for (const word of Object.values(de)) english.delete(word);
    for (const text of texts.map((x) => x.trim())) {
      expect(Object.hasOwn(en, text), `the key ${text}`).toBe(false);
      expect(text).not.toMatch(/\{\w+\}/);
      expect(english.has(text), `still English: ${text}`).toBe(false);
    }
    unmount();
  });
});
