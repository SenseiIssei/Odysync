import type { ChangeDto } from "./types";

const REMOVALS = ["change.shortcutRemoved", "change.entryRemoved"];

/** A change made on the cleanup page. */
export const isRemoval = (c: ChangeDto): boolean => REMOVALS.includes(c.said.id);

/** A change made on the privacy page. */
export const isPrivacy = (c: ChangeDto): boolean => c.said.id.startsWith("change.privacy");
