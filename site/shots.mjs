// Takes the pictures of the site from the app's demo data.
//   npm --prefix apps/gui run dev        (in another terminal)
//   node site/shots.mjs [path to Chrome or Edge] [es,fr]
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const browser = process.argv[2] ?? "C:/Program Files/Google/Chrome/Application/chrome.exe";
const out = new URL("./img/", import.meta.url);
const profile = mkdtempSync(join(tmpdir(), "odysync-shots-"));
// The page's language, and the app's name for it where that differs.
const languages = process.argv[3]?.split(",")
  ?? "en de es fr pt it nl pl cs ru uk tr ar zh ja ko hi id".split(" ");
const inApp = { pt: "pt-BR", zh: "zh-Hans" };
const pages = { home: "dashboard", updates: "updates", cleanup: "maintenance" };

const child = spawn(browser, [
  "--headless=new", "--remote-debugging-port=0", "--hide-scrollbars", "--no-first-run",
  `--user-data-dir=${profile}`, "about:blank",
], { windowsHide: true, stdio: ["ignore", "ignore", "pipe"] });

try {
  const port = await new Promise((resolve, reject) => {
    let text = "";
    child.stderr.on("data", (part) => {
      const found = (text += part).match(/127\.0\.0\.1:(\d+)/);
      if (found) resolve(found[1]);
    });
    child.on("exit", () => reject(new Error("the browser did not start")));
  });
  const [target] = (await (await fetch(`http://127.0.0.1:${port}/json`)).json())
    .filter((item) => item.type === "page");
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve) => socket.addEventListener("open", resolve, { once: true }));
  const waiting = new Map();
  let last = 0;
  socket.addEventListener("message", ({ data }) => {
    const answer = JSON.parse(data);
    waiting.get(answer.id)?.(answer.result);
    waiting.delete(answer.id);
  });
  const send = (method, params = {}) => new Promise((resolve) => {
    waiting.set(++last, resolve);
    socket.send(JSON.stringify({ id: last, method, params }));
  });
  const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

  await send("Emulation.setDeviceMetricsOverride", {
    width: 1080, height: 720, deviceScaleFactor: 1.5, mobile: false,
  });
  for (const theme of ["light", "dark"]) {
    await send("Emulation.setEmulatedMedia", {
      features: [
        { name: "prefers-color-scheme", value: theme },
        { name: "prefers-reduced-motion", value: "reduce" },
      ],
    });
    for (const lang of languages) {
      for (const [name, tab] of Object.entries(pages)) {
        await send("Page.navigate", { url: `http://localhost:5173/?lang=${inApp[lang] ?? lang}&p=${name}#${tab}` });
        await pause(3500);
        const { data } = await send("Page.captureScreenshot", { format: "webp", quality: 82 });
        writeFileSync(new URL(`${name}-${lang}-${theme}.webp`, out), Buffer.from(data, "base64"));
      }
    }
  }
  await send("Browser.close");
} finally {
  child.kill();
  await new Promise((resolve) => setTimeout(resolve, 800));
  try { rmSync(profile, { recursive: true, force: true }); } catch { /* still in use, the system clears it */ }
}
