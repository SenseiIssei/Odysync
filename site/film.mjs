// Films the app's demo data taking care of the computer, one file per language
// and theme. Needs ffmpeg.
//   npm --prefix apps/gui run dev        (in another terminal)
//   node site/film.mjs [path to Chrome or Edge] [es,fr]
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const browser = process.argv[2] || "C:/Program Files/Google/Chrome/Application/chrome.exe";
const out = fileURLToPath(new URL("./img/", import.meta.url));
const work = mkdtempSync(join(tmpdir(), "odysync-film-"));
const languages = process.argv[3]?.split(",")
  ?? "en de es fr pt it nl pl cs ru uk tr ar zh ja ko hi id".split(" ");
const inApp = { pt: "pt-BR", zh: "zh-Hans" };
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const child = spawn(browser, [
  "--headless=new", "--remote-debugging-port=0", "--hide-scrollbars", "--no-first-run",
  `--user-data-dir=${join(work, "profile")}`, "about:blank",
], { windowsHide: true, stdio: ["ignore", "ignore", "pipe"] });

// A pointer, so that it is clear what is being clicked.
const pointer = `(() => {
  const button = [...document.querySelectorAll("main button")].find((b) => b.className.includes("bg-accent"));
  if (!button) return false;
  const box = button.getBoundingClientRect();
  const p = document.createElement("div");
  p.innerHTML = '<svg width="26" height="26" viewBox="0 0 24 24"><path d="M5 2l14 11-6.5 1L9 20.5z" fill="#111" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/></svg>';
  p.style.cssText = "position:fixed;z-index:99999;pointer-events:none;left:0;top:0;transition:transform .9s cubic-bezier(.4,0,.2,1),opacity .3s;transform:translate(" + innerWidth * .62 + "px," + innerHeight * .8 + "px)";
  document.body.append(p);
  requestAnimationFrame(() => requestAnimationFrame(() => {
    p.style.transform = "translate(" + (box.left + box.width / 2) + "px," + (box.top + box.height / 2) + "px)";
  }));
  setTimeout(() => button.click(), 1300);
  setTimeout(() => { p.style.opacity = 0; }, 1900);
  return true;
})()`;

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

  await send("Emulation.setDeviceMetricsOverride", { width: 1000, height: 640, deviceScaleFactor: 1, mobile: false });
  for (const lang of languages) {
    for (const theme of ["light", "dark"]) {
      await send("Emulation.setEmulatedMedia", { features: [
        { name: "prefers-color-scheme", value: theme },
        { name: "prefers-reduced-motion", value: "no-preference" },
      ] });
      // The app remembers the last film otherwise.
      await send("Page.navigate", { url: "about:blank" });
      await send("Storage.clearDataForOrigin", { origin: "http://localhost:5173", storageTypes: "all" });
      await send("Page.navigate", { url: `http://localhost:5173/?lang=${inApp[lang] ?? lang}&film=${theme}#dashboard` });
      const ready = `!!document.querySelector("main button.bg-accent + button") && document.querySelector("main h1").textContent.includes("7") && location.search.includes("lang=${inApp[lang] ?? lang}&film=${theme}")`;
      for (let i = 0; !(await send("Runtime.evaluate", { expression: ready }))?.result?.value; i++) {
        if (i > 60) throw new Error(`${lang}: no button to click`);
        await pause(250);
      }
      await pause(1200);
      await send("Runtime.evaluate", { expression: pointer });

      const frames = [];
      const start = Date.now();
      let before = "";
      while (Date.now() - start < 9500) {
        const next = Date.now() + 100;
        const { data } = await send("Page.captureScreenshot", { format: "png", optimizeForSpeed: true });
        if (data !== before) {
          const file = join(work, `${frames.length}.png`);
          writeFileSync(file, Buffer.from(data, "base64"));
          frames.push([file, Date.now() - start]);
          before = data;
        }
        await pause(Math.max(0, next - Date.now()));
      }
      const done = `!!document.querySelector("main button.bg-accent") && !document.querySelector("main button.bg-accent + button")`;
      if (!(await send("Runtime.evaluate", { expression: done })).result.value) throw new Error(`${lang} ${theme}: not finished`);
      const seconds = frames.map(([, at], i) => ((frames[i + 1]?.[1] ?? at + 3000) - at) / 1000);
      const list = join(work, "list.txt");
      writeFileSync(list, frames.map(([file], i) => `file '${file.replaceAll("\\", "/")}'\nduration ${seconds[i]}`).join("\n")
        + `\nfile '${frames.at(-1)[0].replaceAll("\\", "/")}'\n`);
      execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", list,
        "-fps_mode", "vfr", "-c:v", "libwebp_anim", "-quality", "72", "-compression_level", "6", "-loop", "0",
        join(out, `care-${lang}-${theme}.webp`)], { windowsHide: true });
      console.log(lang, theme, frames.length, "frames");
    }
  }
  await send("Browser.close");
} finally {
  child.kill();
  await pause(800);
  try { rmSync(work, { recursive: true, force: true }); } catch { /* still in use, the system clears it */ }
}
