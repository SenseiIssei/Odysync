import { t } from "../i18n";
import { useStore } from "../store-context";
import { Button, Segmented, Switch } from "./ui";

/**
 * The switch that makes Odysync look after the machine on its own. On Home it
 * comes with a way to its settings, there with the settings themselves.
 */
export function AutomaticCareRow({ onSettings }: { onSettings?: () => void }) {
  const { enabled, frequency, working, error, change } = useStore().automaticCare;
  return (
    <>
      <div className="flex flex-wrap items-center gap-x-5 gap-y-3">
        <div className="flex-1 min-w-[260px]">
          <h2 className="text-[15px] font-semibold text-fg">{t("auto.title")}</h2>
          <p className="text-sm text-muted mt-0.5">
            {t(enabled ? (frequency === "daily" ? "auto.onDaily" : "auto.onWeekly") : "auto.off")}
          </p>
        </div>
        {onSettings ? (
          <Button size="sm" variant="ghost" onClick={onSettings}>
            {t("auto.settings")}
          </Button>
        ) : (
          enabled && (
            <Segmented
              label={t("schedule.howOften")}
              value={frequency}
              options={[
                { value: "daily", label: t("schedule.daily") },
                { value: "weekly", label: t("schedule.weekly") },
              ]}
              onChange={(v) => void change(true, v)}
            />
          )
        )}
        <Switch
          label={t("auto.title")}
          checked={!!enabled}
          disabled={enabled === null || working}
          onChange={(v) => void change(v, frequency)}
        />
      </div>
      {error && (
        <p role="alert" className="mt-3 text-sm text-danger break-words">
          {error}
        </p>
      )}
    </>
  );
}
