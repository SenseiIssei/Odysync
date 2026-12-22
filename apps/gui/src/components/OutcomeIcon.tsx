import { CheckCircle2, Clock, XCircle } from "lucide-react";
import { t, type Key } from "../i18n";
import type { ApplyStatus } from "../types";

const WORDS: Record<ApplyStatus, Key> = {
  updated: "status.updated",
  "did-not-converge": "status.failed",
  "verification-failed": "status.failed",
  failed: "status.failed",
  skipped: "status.skipped",
};

/** How an update went, as an icon for the eye and a word for a screen reader. */
export function OutcomeIcon({ status }: { status: ApplyStatus }) {
  const icon =
    status === "updated" ? (
      <CheckCircle2 aria-hidden className="w-4 h-4 text-success" />
    ) : status === "skipped" ? (
      <Clock aria-hidden className="w-4 h-4 text-faint" />
    ) : (
      <XCircle aria-hidden className="w-4 h-4 text-danger" />
    );
  return (
    <span className="flex-shrink-0 mt-0.5">
      {icon}
      <span className="sr-only">{t(WORDS[status])}: </span>
    </span>
  );
}
