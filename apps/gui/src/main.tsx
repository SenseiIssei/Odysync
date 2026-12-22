import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import App from "./App.tsx";
import { reportFrontendError } from "./api";
import { loadLanguage } from "./i18n";
import { applySavedTheme, followSystemTheme } from "./theme";

// Before the first render, so the window never flashes the wrong theme.
applySavedTheme();
followSystemTheme();

// A release webview has no console the user can open, so anything that escapes
// React's error boundaries is forwarded to odysync.log instead of vanishing.
window.addEventListener("error", (e) => {
  void reportFrontendError("window.onerror", e.error?.stack ?? e.message);
});

window.addEventListener("unhandledrejection", (e) => {
  const reason: unknown = e.reason;
  void reportFrontendError(
    "unhandledrejection",
    reason instanceof Error ? (reason.stack ?? reason.message) : String(reason),
  );
});

const root = document.getElementById("root");
if (!root) {
  throw new Error("index.html is missing its #root element");
}

// The texts are a file of the app, so this takes no time worth a splash screen.
await loadLanguage().catch((e: unknown) => reportFrontendError("language", String(e)));
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
