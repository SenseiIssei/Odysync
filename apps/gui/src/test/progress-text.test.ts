import { describe, expect, it } from "vitest";
import { applyText } from "../progress-text";
import type { ApplyState } from "../store-context";
import type { ApplyProgress } from "../types";

const MB = 1024 * 1024;
const say = (progress: Partial<ApplyProgress>, cancelling = false) =>
  applyText({
    running: true,
    dryRun: false,
    cancelling,
    progress: { package: "Editor", current: 0, total: 2, phase: "downloading", percent: 10, ...progress },
  } as ApplyState);

describe("what a download says", () => {
  it("names the bytes as far as they are known", () => {
    expect(say({ bytes: null, total_bytes: null })).toBe("Downloading Editor");
    expect(say({ bytes: 5 * MB, total_bytes: 80 * MB })).toBe("Downloading Editor: 5.0 MB of 80.0 MB");
    expect(say({ bytes: 5 * MB, total_bytes: null })).toBe("Downloading Editor: 5.0 MB so far");
  });

  it("breaks off at once, but lets an installer finish", () => {
    expect(say({ bytes: 5 * MB }, true)).toBe("Cancelling…");
    expect(say({ phase: "installing" }, true)).toBe("Finishing Editor, then stopping");
  });
});
