/** Automatic care: the scheduled `odysync care` run, read and switched. */
import { useCallback, useEffect, useState } from "react";
import * as api from "./api";
import { errorText } from "./format";
import { t } from "./i18n";

/** The schedule automatic care runs under, separate from a plain update schedule. */
const CARE_TASK = "OdysyncCare";
const CARE_TIME = "12:00";
const FREQUENCY_KEY = "odysync.careFrequency";

export type CareFrequency = "daily" | "weekly";

export interface AutomaticCare {
  /** Null until the system scheduler has answered. */
  enabled: boolean | null;
  frequency: CareFrequency;
  working: boolean;
  error: string | null;
  change: (on: boolean, frequency: CareFrequency) => Promise<void>;
}

export function useAutomaticCare(): AutomaticCare {
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [frequency, setFrequency] = useState<CareFrequency>(() => {
    try {
      return localStorage.getItem(FREQUENCY_KEY) === "weekly" ? "weekly" : "daily";
    } catch {
      return "daily";
    }
  });
  const [working, setWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    api
      .checkSchedule(CARE_TASK)
      .then((v) => live && setEnabled(v))
      .catch((e: unknown) => {
        if (!live) return;
        // The switch stays usable: turning it on writes the schedule anew.
        setEnabled(false);
        setError(t("auto.unreadable", { error: errorText(e) }));
      });
    return () => {
      live = false;
    };
  }, []);

  const change = useCallback(async (on: boolean, next: CareFrequency) => {
    setFrequency(next);
    try {
      localStorage.setItem(FREQUENCY_KEY, next);
    } catch {
      /* a remembered choice is a convenience */
    }
    setWorking(true);
    setError(null);
    try {
      if (on) {
        await api.createSchedule({
          frequency: next,
          time: CARE_TIME,
          task_name: CARE_TASK,
          care: true,
        });
      } else {
        await api.removeSchedule(CARE_TASK);
      }
      setEnabled(on);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWorking(false);
    }
  }, []);

  return { enabled, frequency, working, error, change };
}
