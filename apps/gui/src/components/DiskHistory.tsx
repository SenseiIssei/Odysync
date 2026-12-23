import { formatDay, formatPercent, joinSentences, labelled } from "../format";
import { t, type Key } from "../i18n";
import type { DiskHealthDto, DiskReadingDto, HealthState } from "../types";

const REPORTED: Record<HealthState, { text: Key; mark: string }> = {
  good: { text: "health.good", mark: "text-success" },
  warning: { text: "health.warning", mark: "text-warning" },
  bad: { text: "health.bad", mark: "text-danger" },
  unknown: { text: "health.unknown", mark: "text-faint" },
};

const WIDTH = 480;
const LINE = 40;
const HEIGHT = 60;
const EDGE = 4;

/** A reading in words, for the tooltip of its mark and for screen readers. */
const inWords = (r: DiskReadingDto): string =>
  labelled(
    formatDay(r.at),
    [t(REPORTED[r.reported].text), r.wear_percent !== null && formatPercent(r.wear_percent / 100)]
      .filter(Boolean)
      .join(" · "),
  );

/**
 * What a disk said about itself before. Its wear is a line that breaks where
 * the value could not be read, its own verdict a mark for every reading.
 */
export function DiskHistory({ disk }: { disk: DiskHealthDto }) {
  const readings = disk.history ?? [];
  if (readings.length < 2) return null;

  const times = readings.map((r) => new Date(r.at).getTime());
  const start = times[0];
  const span = Math.max(times[times.length - 1] - start, 1);
  const x = (i: number) => EDGE + ((times[i] - start) / span) * (WIDTH - 2 * EDGE);
  const y = (percent: number) => EDGE + (1 - Math.min(percent, 100) / 100) * (LINE - 2 * EDGE);

  const known = readings.filter((r) => r.wear_percent !== null).length;
  const line = readings
    .map((r, i) =>
      r.wear_percent === null
        ? ""
        : `${i > 0 && readings[i - 1].wear_percent !== null ? "L" : "M"}${x(i)} ${y(r.wear_percent)}`,
    )
    .join("");
  const top = known > 0 ? 0 : LINE;

  return (
    <details className="mt-2 ps-7 text-sm text-muted" open={!!disk.worse}>
      <summary className="cursor-pointer w-fit">{t("health.history")}</summary>
      <div className="mt-2 max-w-[480px]">
        {/* Time runs the way the language reads. */}
        <svg viewBox={`0 ${top} ${WIDTH} ${HEIGHT - top}`} className="block w-full rtl:-scale-x-100" aria-hidden="true">
          {known > 0 && (
            <>
              <path d={`M0 ${EDGE}H${WIDTH}M0 ${LINE - EDGE}H${WIDTH}`} className="stroke-line" />
              <path d={line} fill="none" strokeWidth={2} strokeLinejoin="round" className="stroke-accent" />
              {readings.map(
                (r, i) =>
                  r.wear_percent !== null && (
                    <circle key={r.at} cx={x(i)} cy={y(r.wear_percent)} r={2.5} className="fill-accent" />
                  ),
              )}
            </>
          )}
          {readings.map((r, i) => {
            // Taller as well, so that a problem does not depend on its colour.
            const tall = r.reported === "warning" || r.reported === "bad";
            return (
              <g key={r.at} className={REPORTED[r.reported].mark}>
                <title>{inWords(r)}</title>
                <path d={`M${x(i)} ${HEIGHT - 2}V${HEIGHT - (tall ? 14 : 7)}`} stroke="currentColor" strokeWidth={3} strokeLinecap="round" />
              </g>
            );
          })}
        </svg>
        <div className="flex justify-between text-xs text-faint tabular-nums mt-1" aria-hidden="true">
          <span>{formatDay(readings[0].at)}</span>
          <span>{formatDay(readings[readings.length - 1].at)}</span>
        </div>
        <ul className="sr-only">
          {readings.map((r) => (
            <li key={r.at}>{inWords(r)}</li>
          ))}
        </ul>
        <p className="text-xs mt-1.5">
          {joinSentences([
            known > 0 ? t("health.historyWear") : "",
            t("health.historyMarks"),
            known > 0 && known < readings.length ? t("health.historyGap") : "",
          ])}
        </p>
      </div>
    </details>
  );
}
