import { afterEach, beforeAll, vi } from "vitest";
import { cleanup, configure } from "@testing-library/react";
import { setLanguage } from "../i18n";

// jsdom has no matchMedia; the theme code asks it for the system preference.
if (!window.matchMedia) {
  window.matchMedia = (query: string) =>
    ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: () => {},
      removeEventListener: () => {},
      addListener: () => {},
      removeListener: () => {},
      dispatchEvent: () => false,
    }) as MediaQueryList;
}

// Pages are loaded when they are opened, which takes a moment on a busy machine.
configure({ asyncUtilTimeout: 8000 });
vi.setConfig({ testTimeout: 30_000 });

// The tests read the English texts, whatever the machine they run on speaks.
beforeAll(async () => {
  await setLanguage("en");
  localStorage.clear();
});

afterEach(() => {
  cleanup();
  localStorage.clear();
});
