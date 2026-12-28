import { formatDate, formatSeconds } from "../format";
import { t, tn } from "../i18n";
import { said } from "../i18n/backend";
import { useOnDemand, useStore } from "../store-context";
import type { StartDto, TypicalStart } from "../types";
import { Card, ErrorBar } from "./ui";

type Times = Pick<StartDto, "windows_ms" | "sign_in_ms" | "startup_ms">;

/**
 * How long Windows takes to start, from its own log. A full start and a fast
 * one are different things and are never put together or compared.
 */
export function BootTimes() {
  const { boot } = useStore();
  useOnDemand(boot);
  const times = boot.data;
  if (times && !times.supported) return null;
  if (times === null && boot.error === null) return null;
  return (
    <Card title={t("boot.title")} description={t("boot.hint")} padded={false}>
      {boot.error !== null && (
        <div className="px-5 pb-4">
          <ErrorBar message={boot.error} />
        </div>
      )}
      {times?.unreadable && <p className="px-5 pb-4 text-sm text-muted">{said(times.unreadable)}</p>}
      {times && times.starts.length === 0 && !times.unreadable && (
        <p className="px-5 py-4 border-t border-line text-sm text-muted">{t("boot.none")}</p>
      )}
      {times && (times.full || times.fast) && (
        <div className="grid sm:grid-cols-2 border-t border-line">
          {times.full && <Typical label={t("boot.full")} hint={t("boot.fullHint")} times={times.full} />}
          {times.fast && <Typical label={t("boot.fast")} hint={t("boot.fastHint")} times={times.fast} />}
        </div>
      )}
      {times && times.starts.length > 0 && (
        <details className="border-t border-line text-sm">
          <summary className="cursor-pointer px-5 py-3 text-muted">{tn("boot.last", times.starts.length)}</summary>
          <p className="px-5 pb-3 text-muted">{t("boot.note")}</p>
          <ul className="divide-y divide-line border-t border-line">
            {times.starts.map((s) => (
              <li key={s.at} className="flex flex-wrap items-baseline gap-x-4 px-5 py-2.5">
                <span className="text-fg tabular-nums">{formatDate(s.at)}</span>
                <span className="text-faint">{t(s.kind === "full" ? "boot.full" : "boot.fast")}</span>
                <span className="w-full text-muted tabular-nums">{parts(s).join(" · ") || t("word.unknown")}</span>
              </li>
            ))}
          </ul>
        </details>
      )}
    </Card>
  );
}

/** Each stretch that is known; one that is not is left out, never zero. */
function parts({ windows_ms: windows, sign_in_ms: signIn, startup_ms: startup }: Times): string[] {
  return [
    windows !== null ? t("boot.windows", { time: formatSeconds(windows) }) : "",
    signIn !== null ? t("boot.signIn", { time: formatSeconds(signIn) }) : "",
    startup !== null ? t("boot.programs", { time: formatSeconds(startup) }) : "",
  ].filter(Boolean);
}

function Typical({ label, hint, times }: { label: string; hint: string; times: TypicalStart }) {
  const { windows_ms: windows, sign_in_ms: signIn } = times;
  // The programs are not waited for: Windows holds them back on purpose.
  const whole = windows !== null && signIn !== null ? windows + signIn : null;
  return (
    <div className="px-5 py-4 text-sm">
      <div className="font-medium text-fg">{label}</div>
      {whole !== null && (
        <div className="mt-1 text-lg font-semibold text-fg tabular-nums">{formatSeconds(whole)}</div>
      )}
      <ul className="mt-1 text-muted tabular-nums">
        {parts(times).map((p) => <li key={p}>{p}</li>)}
      </ul>
      <p className="mt-1 text-xs text-faint">
        {hint} {tn("boot.typical", times.starts)}
      </p>
    </div>
  );
}
