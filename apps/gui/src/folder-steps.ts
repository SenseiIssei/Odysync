import type { Folder, FolderReport } from "./types";

/** One folder on the way down, and what is known where counting began there. */
export interface Step {
  folder: Folder;
  counted: Pick<FolderReport, "used_bytes" | "unreadable" | "truncated"> | null;
}

/** What the folders take together that are too small to be listed. */
export const smallerBytes = (f: Folder): number =>
  Math.max(0, f.bytes - f.own_bytes - f.folders.reduce((sum, x) => sum + x.bytes, 0));
