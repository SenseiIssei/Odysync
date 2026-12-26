/**
 * Updates of programs that are open: asked to close and updated, or updated
 * once the user closes them. The command layer does both and says so by event.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as api from "./api";
import { safeListen } from "./events";
import type { ApplyState } from "./store-context";
import type { OpenProgram, OpenProgramResult, WaitingUpdate } from "./types";

export interface OpenPrograms {
  /** What is updated once it is closed. */
  waiting: WaitingUpdate[];
  /** What waited and is installed right now, by id. */
  installing: ReadonlySet<string>;
  /** How the last try went, by id. */
  results: ReadonlyMap<string, OpenProgramResult>;
  /** Rejects with "apply-running" while something else is installed. */
  closeAndUpdate: (program: OpenProgram, restorePoint: boolean) => Promise<void>;
  wait: (program: OpenProgram, restorePoint: boolean) => Promise<void>;
  stopWaiting: (id: string) => Promise<void>;
  /** Forget a result that was read. */
  dismiss: (id: string) => void;
}

const NONE: ReadonlySet<string> = new Set();

export function useOpenPrograms(close: ApplyState["close"]): OpenPrograms {
  const [waiting, setWaiting] = useState<WaitingUpdate[]>([]);
  const [results, setResults] = useState<ReadonlyMap<string, OpenProgramResult>>(new Map());

  const [installing, setInstalling] = useState(NONE);
  /** The ids of `waiting`; one that leaves without being stopped is installed. */
  const ids = useRef<string[]>([]);

  const show = useCallback((list: WaitingUpdate[]) => {
    const left = ids.current.filter((id) => !list.some((w) => w.id === id));
    ids.current = list.map((w) => w.id);
    setWaiting(list);
    if (left.length > 0) setInstalling((all) => new Set([...all, ...left]));
  }, []);
  const keep = useCallback((r: OpenProgramResult) => {
    setInstalling((all) => (all.has(r.id) ? new Set([...all].filter((id) => id !== r.id)) : all));
    setResults((all) => new Map(all).set(r.id, r));
  }, []);
  const dismiss = useCallback(
    (id: string) =>
      setResults((all) => {
        const rest = new Map(all);
        rest.delete(id);
        return rest;
      }),
    [],
  );

  useEffect(() => {
    // An event is newer than the answer to the question asked before it.
    let heard = false;
    const stop = [
      safeListen<WaitingUpdate[]>("waiting-updates", (e) => {
        heard = true;
        show(e.payload);
      }),
      safeListen<OpenProgramResult>("waiting-update-done", (e) => keep(e.payload)),
    ];
    api.waitingUpdates().then(
      (list) => {
        if (!heard) show(list);
      },
      (e: unknown) => console.warn("[odysync] waiting updates could not be read:", e),
    );
    return () => {
      heard = true;
      for (const f of stop) f();
    };
  }, [keep, show]);

  const closeAndUpdate = useCallback(
    async (program: OpenProgram, restorePoint: boolean) => {
      dismiss(program.id);
      keep(await close(program, restorePoint));
    },
    [close, dismiss, keep],
  );
  const wait = useCallback(
    async (program: OpenProgram, restorePoint: boolean) => {
      dismiss(program.id);
      show(await api.waitAndUpdate(program.id, restorePoint));
    },
    [dismiss, show],
  );
  const stopWaiting = useCallback(
    async (id: string) => {
      const before = ids.current;
      ids.current = before.filter((other) => other !== id);
      try {
        show(await api.stopWaiting(id));
      } catch (e) {
        ids.current = before;
        throw e;
      }
    },
    [show],
  );

  return useMemo(
    () => ({ waiting, installing, results, closeAndUpdate, wait, stopWaiting, dismiss }),
    [waiting, installing, results, closeAndUpdate, wait, stopWaiting, dismiss],
  );
}
