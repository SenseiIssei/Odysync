/** The running scan and the running install, shown the same on every page. */

import { useState } from "react";
import { X } from "lucide-react";
import { errorText } from "../format";
import { t, tn } from "../i18n";
import { applyText, scanText } from "../progress-text";
import { useStore } from "../store-context";
import { Button, Card, ErrorBar, Meter } from "./ui";

/** A cancel button that says so when the cancel itself fails. */
export function CancelButton({
  label,
  cancelling,
  onCancel,
  size = "sm",
}: {
  label: string;
  cancelling: boolean;
  onCancel: () => Promise<void>;
  size?: "sm" | "lg";
}) {
  const [error, setError] = useState<string | null>(null);
  return (
    <div className="flex flex-wrap items-center gap-3">
      <Button
        size={size}
        aria-label={label}
        busy={cancelling}
        icon={<X className="w-3.5 h-3.5" />}
        onClick={() => {
          setError(null);
          onCancel().catch((e: unknown) => setError(errorText(e)));
        }}
      >
        {t(cancelling ? "progress.cancelling" : "action.cancel")}
      </Button>
      {error && <ErrorBar message={t("progress.cancelFailed", { error })} />}
    </div>
  );
}

export function ScanProgressView() {
  const { scan } = useStore();
  if (!scan.loading) return null;
  const p = scan.progress;
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <span className="text-sm text-muted">{scanText(p)}</span>
        <CancelButton
          label={t("progress.cancelCheck")}
          cancelling={scan.cancelling}
          onCancel={scan.cancel}
        />
      </div>
      <Meter
        label={t("progress.scanLabel")}
        value={p && p.total > 0 ? p.done / p.total : 0}
      />
    </div>
  );
}

/** What is being installed, with a way to stop after it. */
export function ApplyProgressView() {
  const { apply } = useStore();
  if (!apply.running) return null;
  const p = apply.progress;
  return (
    <Card>
      <div className="flex flex-wrap items-center justify-between gap-3 mb-3">
        <span className="text-sm text-fg min-w-0 break-words tabular-nums">{applyText(apply)}</span>
        <span className="flex items-center gap-3">
          {p && p.total > 0 && (
            <span className="text-sm text-muted flex-shrink-0 tabular-nums">
              {t("progress.of", { n: p.current, total: p.total })}
            </span>
          )}
          <CancelButton
            label={t("progress.cancelInstall")}
            cancelling={apply.cancelling}
            onCancel={apply.cancel}
          />
        </span>
      </div>
      <Meter
        label={t("progress.installLabel")}
        value={p && p.total > 0 ? (p.percent ?? (p.current / p.total) * 100) / 100 : 0}
      />
    </Card>
  );
}

/**
 * Speaks the progress of a scan or an install. Mounted once, outside the
 * pages, so it is heard on whichever page is open.
 *
 * A scan reports dozens of steps; only every quarter is worth interrupting
 * somebody for.
 */
export function ProgressAnnouncer() {
  const { scan, apply } = useStore();
  let text = "";
  if (apply.running) {
    const p = apply.progress;
    if (apply.step) {
      text = applyText(apply);
    } else if (p?.phase === "downloading") {
      // Without the bytes, which change several times a second.
      text = apply.cancelling ? t("progress.cancelling") : t("progress.downloading", { name: p.package });
    } else if (apply.cancelling) {
      text = t("progress.stopping");
    } else {
      text = p?.package
        ? t("progress.sayInstalling", { name: p.package, n: p.current, total: p.total })
        : t("home.installing");
    }
  } else if (scan.loading) {
    const p = scan.progress;
    const quarter = p && p.total > 0 ? Math.floor((p.done / p.total) * 4) * 25 : 0;
    text = quarter > 0 ? t("progress.sayPercent", { percent: quarter }) : t("progress.sayChecking");
  } else if (scan.health.state === "failed") {
    text = t("care.scanFailed");
  } else if (scan.data && !scan.fromCache) {
    text = tn("progress.sayFinished", scan.data.actionable.length);
    if (scan.health.state === "partial") text += ` ${t("progress.sayPartial")}`;
  }
  return (
    <div role="status" aria-live="polite" className="sr-only">
      {text}
    </div>
  );
}
