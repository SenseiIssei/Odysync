import { useCallback, useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import * as api from "../api";
import {
  Badge,
  Button,
  Card,
  ErrorBar,
  PageHeader,
  Segmented,
  SuccessBar,
} from "../components/ui";
import { errorText } from "../format";
import { t } from "../i18n";
import { AutomaticCareRow } from "../components/AutomaticCareRow";
import { CareReports } from "../components/CareReports";
import { useStore } from "../store-context";

export default function Schedule() {
  const { automaticCare } = useStore();
  const [frequency, setFrequency] = useState("daily");
  const [time, setTime] = useState("09:00");
  const [taskName, setTaskName] = useState("Odysync");
  const [scheduled, setScheduled] = useState<boolean | null>(null);
  const [checking, setChecking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const check = useCallback(async (name: string) => {
    if (!name.trim()) {
      setScheduled(null);
      return;
    }
    setChecking(true);
    try {
      setScheduled(await api.checkSchedule(name));
    } catch (e) {
      setError(errorText(e));
      setScheduled(null);
    } finally {
      setChecking(false);
    }
  }, []);

  // Debounced so typing in the name field does not query the scheduler per
  // keystroke.
  useEffect(() => {
    const id = setTimeout(() => void check(taskName), 400);
    return () => clearTimeout(id);
  }, [taskName, check]);

  const create = async () => {
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      await api.createSchedule({ frequency, time, task_name: taskName.trim() || null });
      setMessage(t(frequency === "daily" ? "schedule.setDaily" : "schedule.setWeekly", { time }));
      await check(taskName);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      const existed = await api.removeSchedule(taskName);
      setMessage(t(existed ? "schedule.removed" : "schedule.nothing"));
      await check(taskName);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <PageHeader
        title={t("nav.automatic")}
        subtitle={t("schedule.subtitle")}
      />

      <Card>
        <AutomaticCareRow />
      </Card>
      {automaticCare.status?.quiet && <CareReports />}

      {message && <SuccessBar message={message} />}
      {error && <ErrorBar message={error} />}

      <Card
        title={t("schedule.title")}
        description={t("schedule.hint")}
        actions={
          <Badge tone={scheduled ? "success" : "neutral"}>
            {t(
              checking
                ? "action.checking"
                : scheduled === null
                  ? "word.unknown"
                  : scheduled
                    ? "schedule.active"
                    : "schedule.inactive",
            )}
          </Badge>
        }
      >
        <div className="grid gap-5 sm:grid-cols-3">
          <div>
            <div className="text-sm font-medium mb-1.5">{t("schedule.howOften")}</div>
            <Segmented
              label={t("schedule.howOften")}
              value={frequency}
              onChange={setFrequency}
              options={[
                { value: "daily", label: t("schedule.daily") },
                { value: "weekly", label: t("schedule.weekly") },
              ]}
            />
          </div>
          <div>
            <label htmlFor="time" className="block text-sm font-medium mb-1.5">
              {t("schedule.at")}
            </label>
            <input
              id="time"
              type="time"
              value={time}
              onChange={(e) => setTime(e.target.value)}
              className="w-full h-9 px-3 rounded-lg border border-control bg-canvas text-sm outline-none focus:border-accent"
            />
          </div>
          <div>
            <label htmlFor="task" className="block text-sm font-medium mb-1.5">
              {t("schedule.taskName")}
            </label>
            <input
              id="task"
              type="text"
              value={taskName}
              onChange={(e) => setTaskName(e.target.value)}
              className="w-full h-9 px-3 rounded-lg border border-control bg-canvas text-sm outline-none focus:border-accent"
            />
          </div>
        </div>
        <div className="flex gap-2 mt-5">
          <Button
            onClick={() => void create()}
            busy={busy}
            disabled={!taskName.trim()}
          >
            {t(scheduled ? "schedule.update" : "schedule.create")}
          </Button>
          {scheduled && (
            <Button variant="ghost" onClick={() => void remove()} disabled={busy} icon={<Trash2 className="w-4 h-4" />}>
              {t("schedule.remove")}
            </Button>
          )}
        </div>
      </Card>
    </>
  );
}
