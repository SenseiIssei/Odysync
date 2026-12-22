import { formatRecent } from "../format";
import { t } from "../i18n";
import { said } from "../i18n/backend";
import { useStore } from "../store-context";
import { Button, Segmented, Switch } from "./ui";

const DAY = 86_400_000;
const inDays = (days: number) => new Date(Date.now() + days * DAY);

/**
 * The switch that makes Odysync look after the machine on its own. On Home it
 * comes with a way to its settings, there with the settings themselves.
 */
export function AutomaticCareRow({ onSettings }: { onSettings?: () => void }) {
  const { status, working, error, change } = useStore().automaticCare;
  const text = !status?.enabled
    ? t("auto.off")
    : status.paused_until
      ? t("auto.paused", { date: formatRecent(status.paused_until) })
      : t(status.frequency === "daily" ? "auto.onDaily" : "auto.onWeekly");
  return (
    <>
      <div className="flex flex-wrap items-center gap-x-5 gap-y-3">
        <div className="flex-1 min-w-[260px]">
          <h2 className="text-[15px] font-semibold text-fg">{t("auto.title")}</h2>
          <p className="text-sm text-muted mt-0.5">{text}</p>
        </div>
        {onSettings && (
          <Button size="sm" variant="ghost" onClick={onSettings}>
            {t("auto.settings")}
          </Button>
        )}
        <Switch
          label={t("auto.title")}
          checked={!!status?.enabled}
          disabled={status === null || working}
          onChange={(enabled) => void change({ enabled })}
        />
      </div>
      {!onSettings && status?.enabled && <Settings />}
      {status?.problems.map((problem) => (
        <p key={problem.id} className="mt-3 text-sm text-warning break-words">
          {said(problem)}
        </p>
      ))}
      {error && (
        <p role="alert" className="mt-3 text-sm text-danger break-words">
          {error}
        </p>
      )}
    </>
  );
}

/** How often, when, and a pause. */
function Settings() {
  const { status, change, pause } = useStore().automaticCare;
  if (!status) return null;
  const setTime = (time: string) => {
    if (time && time !== status.time) void change({ time });
  };
  return (
    <div className="mt-4 pt-4 border-t border-line">
      <div className="flex flex-wrap items-end gap-x-8 gap-y-4">
        <div>
          <div className="text-sm font-medium mb-1.5">{t("schedule.howOften")}</div>
          <Segmented
            label={t("schedule.howOften")}
            value={status.frequency}
            options={[
              { value: "daily", label: t("schedule.daily") },
              { value: "weekly", label: t("schedule.weekly") },
            ]}
            onChange={(frequency) => void change({ frequency })}
          />
        </div>
        <div>
          <label htmlFor="care-time" className="block text-sm font-medium mb-1.5">
            {t("schedule.at")}
          </label>
          {/* Taken over when leaving the field: every key in it is a time too. */}
          <input
            key={status.time}
            id="care-time"
            type="time"
            defaultValue={status.time}
            onBlur={(e) => setTime(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && setTime(e.currentTarget.value)}
            className="h-9 px-3 rounded-lg border border-control bg-canvas text-sm outline-none focus:border-accent"
          />
        </div>
        {status.quiet && (
          <div>
            <div className="text-sm font-medium mb-1.5">{t("auto.pause")}</div>
            {/* Never disabled: leaving the time field with a click on one of these
                saves the time first, and the click must still count. */}
            <div className="flex gap-2">
              {status.paused_until ? (
                <Button onClick={() => void pause(null)}>
                  {t("auto.resume")}
                </Button>
              ) : (
                <>
                  <Button onClick={() => void pause(inDays(1))}>
                    {t("auto.pauseDay")}
                  </Button>
                  <Button onClick={() => void pause(inDays(7))}>
                    {t("auto.pauseWeek")}
                  </Button>
                </>
              )}
            </div>
          </div>
        )}
      </div>
      {status.quiet && <p className="text-sm text-faint mt-3">{t("auto.later")}</p>}
    </div>
  );
}
