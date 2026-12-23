import type { ChangeDto } from "./types";

const REMOVALS = ["change.shortcutRemoved", "change.entryRemoved"];

/** A change made on the cleanup page, and not on the startup page. */
export const isRemoval = (c: ChangeDto): boolean => REMOVALS.includes(c.said.id);
