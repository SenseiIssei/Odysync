/** Automatic care: whether it is on, when it runs, and switching it. */
import { useCallback, useEffect, useState } from "react";
import * as api from "./api";
import { safeListen } from "./events";
import { errorText } from "./format";
import { t, type Key } from "./i18n";
import type { AutoReport, AutomationFrequency, AutomationStatus } from "./types";

export interface AutomaticCare {
  /** Null until the system scheduler has answered. */
  status: AutomationStatus | null;
  /** Something is being changed. */
  working: boolean;
  /** A run started here has not ended yet. */
  running: boolean;
  error: string | null;
  change: (to: { enabled?: boolean; frequency?: AutomationFrequency; time?: string }) => Promise<void>;
  /** Null goes on at once. */
  pause: (until: Date | null) => Promise<void>;
  runNow: () => Promise<void>;
}

/** How a run ended, or why it did not begin. */
export const ENDS: Record<AutoReport["end"], Key> = {
  complete: "auto.end.complete",
  paused: "auto.end.paused",
  battery: "auto.end.battery",
  fullscreen: "auto.end.fullscreen",
  metered: "auto.end.metered",
  "user-returned": "auto.end.userReturned",
  busy: "auto.end.busy",
  offline: "auto.end.offline",
  "settings-unreadable": "auto.end.settings",
};

/** Shown when the scheduler cannot be asked: switching on writes it anew. */
const UNKNOWN: AutomationStatus = {
  enabled: false,
  frequency: "daily",
  time: "12:00",
  quiet: false,
  paused_until: null,
  last_run: null,
  problems: [],
};

export function useAutomaticCare(): AutomaticCare {
  const [status, setStatus] = useState<AutomationStatus | null>(null);
  const [working, setWorking] = useState(false);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    api
      .automationStatus()
      .then((s) => live && setStatus(s))
      .catch((e: unknown) => {
        if (!live) return;
        setStatus((s) => s ?? UNKNOWN);
        setError(t("auto.unreadable", { error: errorText(e) }));
      });
    // Also when it was paused from the tray, or a run has ended.
    const stop = safeListen<AutomationStatus>("automation-changed", (e) => setStatus(e.payload));
    return () => {
      live = false;
      stop();
    };
  }, []);

  const act = useCallback(async (work: () => Promise<AutomationStatus>) => {
    setWorking(true);
    setError(null);
    try {
      setStatus(await work());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWorking(false);
    }
  }, []);

  const change = useCallback<AutomaticCare["change"]>(
    async (to) => {
      const { enabled, frequency, time } = { ...(status ?? UNKNOWN), ...to };
      await act(() => api.automationSet(enabled, frequency, time));
    },
    [act, status],
  );

  const pause = useCallback(
    (until: Date | null) => act(() => api.automationPause(until && until.toISOString())),
    [act],
  );

  const runNow = useCallback(async () => {
    setRunning(true);
    setError(null);
    try {
      await api.automationRunNow();
      setStatus(await api.automationStatus());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setRunning(false);
    }
  }, []);

  return { status, working, running, error, change, pause, runNow };
}
