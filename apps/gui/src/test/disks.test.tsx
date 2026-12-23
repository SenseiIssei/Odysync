import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import * as api from "../api";
import { DiskHistory } from "../components/DiskHistory";
import Hardware from "../pages/Hardware";
import Maintenance from "../pages/Maintenance";
import { StoreProvider } from "../store";
import type { DiskHealthDto, DiskReadingDto } from "../types";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const disk = (history: DiskReadingDto[]) => ({ name: "Disk", worse: null, history }) as unknown as DiskHealthDto;
const reading = (day: number, wear_percent: number | null, reported: DiskReadingDto["reported"] = "good") => ({
  at: `2026-11-${String(day).padStart(2, "0")}T12:00:00Z`,
  reported,
  wear_percent,
});

describe("what a disk said before", () => {
  it("shows a missing value as a gap and never as zero", () => {
    const { container } = render(
      <DiskHistory disk={disk([reading(1, 4), reading(8, 5), reading(15, null), reading(22, 6)])} />,
    );
    expect(container.querySelectorAll("circle")).toHaveLength(3);
    const line = container.querySelector("path[fill=none]")!.getAttribute("d")!;
    expect(line.replace(/[^ML]/g, "")).toBe("MLM");
    expect(screen.getByText(/could not be read without administrator rights/)).toBeTruthy();
    expect(within(screen.getByRole("list")).getByText("Nov 15, 2026: Healthy")).toBeTruthy();
  });

  it("draws no line when the wear is not known at all, and nothing for one reading", () => {
    const { container, rerender } = render(
      <DiskHistory disk={disk([reading(1, null), reading(8, null, "bad")])} />,
    );
    expect(container.querySelector("path[fill=none]")).toBeNull();
    expect(screen.queryByText(/The line shows/)).toBeNull();
    expect(screen.getAllByText("Nov 8, 2026: Failing").length).toBeGreaterThan(0);
    rerender(<DiskHistory disk={disk([reading(1, 4)])} />);
    expect(container.innerHTML).toBe("");
  });

  it("says since when a disk is worse, and opens only its history", async () => {
    render(<StoreProvider><Hardware /></StoreProvider>);
    expect(
      await screen.findByText(/problems it did not report before\. Since /, {}, { timeout: 4000 }),
    ).toBeTruthy();
    const open = screen.getAllByText("Earlier readings").map((s) => (s.parentElement as HTMLDetailsElement).open);
    expect(open).toEqual([false, false, true]);
  });
});

describe("optimising the drives", () => {
  it("says that Windows does it, when it last ran, and which drive is left alone", async () => {
    render(<StoreProvider><Maintenance /></StoreProvider>);
    expect(await screen.findByText(/Windows optimises the drives by itself/, {}, { timeout: 4000 })).toBeTruthy();
    expect(screen.getByText(/^Last time: /)).toBeTruthy();
    fireEvent.click(await screen.findByRole("button", { name: "Check drives" }));
    expect(await screen.findByText("left alone")).toBeTruthy();
    expect(screen.getByText(/whether E: is an SSD or a hard disk/)).toBeTruthy();
  });

  it("offers nothing to start when every drive is left alone", async () => {
    vi.spyOn(api, "diskOptimizationSchedule").mockRejectedValue("no");
    vi.spyOn(api, "getSystemInfo").mockImplementation(
      async () => ({ platform: "windows", elevated: true }) as Awaited<ReturnType<typeof api.getSystemInfo>>,
    );
    vi.spyOn(api, "diskOptimizationPlan").mockResolvedValue([
      { drive: "E:", media_type: "Unspecified", operation: "None", said: { id: "disk.unknownType", args: { drive: "E:" }, en: "" } },
    ]);
    render(<StoreProvider><Maintenance /></StoreProvider>);
    fireEvent.click(await screen.findByRole("button", { name: "Check drives" }, { timeout: 4000 }));
    const start = await screen.findByRole("button", { name: "Optimise" });
    expect((start as HTMLButtonElement).disabled).toBe(true);
    // Without an answer about the schedule the old hint stays.
    expect(screen.getByText(/Odysync picks the operation/)).toBeTruthy();
  });
});
