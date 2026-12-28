/**
 * Uninstalling a program. Kept outside the page: the uninstaller asks its own
 * questions and may be open for minutes, while the user looks at other pages.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as api from "./api";
import { errorText } from "./format";
import type { ProgramRow } from "./programs";
import type { UninstallResult } from "./types";

export interface Uninstalling {
  /** The row whose uninstaller is open. */
  running: string | null;
  /** How the last one went, until it is cleared. */
  last: { row: string; result: UninstallResult } | null;
  /** Rows that are gone since the list was read. */
  gone: ReadonlySet<string>;
  run: (program: ProgramRow) => Promise<void>;
  /** It is gone after all: the uninstaller went on after it had answered. */
  confirmGone: (program: ProgramRow) => void;
  clear: () => void;
}

/** `loadedAt` is when the list was read; `onGone` hears what left it. */
export function useUninstall(
  loadedAt: number | null,
  onGone: (program: ProgramRow) => void,
): Uninstalling {
  const [running, setRunning] = useState<string | null>(null);
  const [last, setLast] = useState<Uninstalling["last"]>(null);
  const [removed, setRemoved] = useState<{ row: string; at: number }[]>([]);
  const busy = useRef(false);
  // The one of now, not of minutes ago when the uninstaller was opened.
  const tell = useRef(onGone);
  useEffect(() => {
    tell.current = onGone;
  }, [onGone]);

  const confirmGone = useCallback((program: ProgramRow) => {
    const { row } = program;
    setLast({ row, result: { outcome: "gone", detail: null } });
    setRemoved((all) => [...all, { row, at: Date.now() }]);
    tell.current(program);
  }, []);

  const run = useCallback(
    async (program: ProgramRow) => {
      if (program.key === null || busy.current) return;
      const { key, row } = program;
      busy.current = true;
      setLast(null);
      setRunning(row);
      try {
        const result = await api.uninstallProgram(key);
        if (result.outcome === "gone") confirmGone(program);
        else setLast({ row, result });
      } catch (e) {
        setLast({ row, result: { outcome: "failed", detail: errorText(e) } });
      } finally {
        busy.current = false;
        setRunning(null);
      }
    },
    [confirmGone],
  );
  const clear = useCallback(() => setLast(null), []);

  // A list read afterwards knows better: the program may be back.
  const gone = useMemo(
    () => new Set(removed.filter((r) => loadedAt === null || r.at >= loadedAt).map((r) => r.row)),
    [removed, loadedAt],
  );
  return useMemo(() => ({ running, last, gone, run, confirmGone, clear }), [running, last, gone, run, confirmGone, clear]);
}
