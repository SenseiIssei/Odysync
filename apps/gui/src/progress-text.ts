/** What the running check and the running install are doing, in one line. */
import { formatSize } from "./format";
import { t, tn } from "./i18n";
import { nameList } from "./scan-health";
import type { ApplyState, ScanProgress } from "./store-context";
import type { ApplyProgress } from "./types";

/** "Checked 12 of 21 sources, still waiting for Windows Update". */
export function scanText(p: ScanProgress | null): string {
  if (p === null) return t("progress.scanStarting");
  const { done, total } = p;
  return p.waiting.length > 0
    ? tn("progress.scanWaiting", total, { done, names: nameList(p.waiting) })
    : tn("progress.scanDone", total, { done });
}

/** The download with its bytes, as far as the server says how many there are. */
function downloadText({ package: name, bytes, total_bytes: size }: ApplyProgress): string {
  if (!bytes) return t("progress.downloading", { name });
  const done = formatSize(bytes);
  return size
    ? t("progress.downloadingOf", { name, done, size: formatSize(size) })
    : t("progress.downloadingSoFar", { name, done });
}

/** What the running install is doing right now. */
export function applyText({ cancelling, dryRun, progress: p, step }: ApplyState): string {
  if (step?.phase === "closing") {
    return cancelling ? t("progress.cancelling") : t("open.closing", { name: step.name });
  }
  if (step) return t("progress.finishingUp");
  const name = p?.package;
  // A download is broken off, and nothing is being installed yet.
  if (p?.phase === "downloading") return cancelling ? t("progress.cancelling") : downloadText(p);
  if (cancelling) return name ? t("progress.finishing", { name }) : t("progress.stopping");
  if (p?.phase === "done") return t("progress.finishingUp");
  if (name) return t(dryRun ? "progress.simulatingName" : "progress.installingName", { name });
  return t(dryRun ? "progress.simulating" : "progress.preparing");
}
