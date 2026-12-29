import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import * as api from "../api";
import { DuplicateFiles, LargeFiles } from "../components/FileFinds";
import { emitLocal } from "../events";
import type { DuplicateReport, MovedFileDto } from "../types";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const MB = 1024 * 1024;
const report = (copies: number[], more: Partial<DuplicateReport> = {}): DuplicateReport => {
  let id = 0;
  return {
    groups: copies.map((n, g) => ({
      bytes: 10 * MB,
      files: Array.from({ length: n }, () => ({ id: ++id, path: `C:\\g${g}\\f${id}.bin`, modified: null })),
    })),
    spare_bytes: 10 * MB * copies.reduce((sum, n) => sum + n - 1, 0),
    scanned: 9,
    truncated: false,
    can_trash: true,
    ...more,
  };
};
const boxes = () => screen.queryAllByRole<HTMLInputElement>("checkbox");
const button = (name: RegExp | string) => screen.getByRole<HTMLButtonElement>("button", { name });

async function found(r: DuplicateReport) {
  vi.spyOn(api, "duplicateFiles").mockResolvedValue(r);
  render(<DuplicateFiles />);
  fireEvent.click(button("Find duplicates"));
  await screen.findByRole("button", { name: "Search again" });
}

describe("duplicate files", () => {
  it("picks nothing by itself and never lets go of the last copy", async () => {
    await found(report([3]));
    expect(boxes().map((b) => b.checked)).toEqual([false, false, false]);
    expect(button("Nothing picked").disabled).toBe(true);
    fireEvent.click(boxes()[0]);
    fireEvent.click(boxes()[2]);
    expect(boxes().map((b) => b.disabled)).toEqual([false, true, false]);
    expect(screen.getByText("stays, as the last copy")).toBeTruthy();
    expect(button("Move to the Recycle Bin: 2 files, 20.0 MB").disabled).toBe(false);
    fireEvent.click(boxes()[0]);
    expect(boxes().some((b) => b.disabled)).toBe(false);
  });

  it("sends only what is picked, takes away what moved and says why the rest stays", async () => {
    await found(report([3, 2]));
    const trash = vi.spyOn(api, "trashFiles").mockResolvedValue([
      { id: 1, bytes: 10 * MB, stays: null },
      { id: 4, bytes: 10 * MB, stays: { id: "trash.refused.inUse", args: {}, en: "" } },
    ]);
    fireEvent.click(boxes()[0]);
    fireEvent.click(boxes()[3]);
    fireEvent.click(button(/^Move to the Recycle Bin/));
    expect(await screen.findByText(/In the Recycle Bin: 1 file, 10.0 MB\. Not moved: 1 file\./)).toBeTruthy();
    expect(trash).toHaveBeenCalledWith("duplicates", [1, 4]);
    expect(screen.queryByText("f1.bin")).toBeNull();
    const kept = screen.getByText("f4.bin").closest("li")!;
    expect(within(kept).getByText("A program is using the file, so it stays.")).toBeTruthy();
    expect(boxes().every((b) => !b.checked)).toBe(true);
  });

  it("shows how far the search is, stops it, and says that the list is not complete", async () => {
    let end!: (r: DuplicateReport) => void;
    vi.spyOn(api, "duplicateFiles").mockReturnValue(new Promise((r) => (end = r)));
    const stop = vi.spyOn(api, "stopFiles").mockResolvedValue();
    render(<DuplicateFiles />);
    fireEvent.click(button("Find duplicates"));
    expect(screen.getByText(/could be the same/)).toBeTruthy();
    act(() => emitLocal("duplicates-progress", { done: 5 * MB, total: 20 * MB }));
    expect(screen.getByText("5.0 MB of 20.0 MB compared")).toBeTruthy();
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("25");
    await act(async () => fireEvent.click(button("Cancel the search for duplicates")));
    expect(stop).toHaveBeenCalledWith("duplicates");
    await act(async () => end(report([2], { truncated: true })));
    expect(screen.getByText(/ended early or found more/)).toBeTruthy();
    expect(screen.queryByRole("progressbar")).toBeNull();
  });

  it("can stop a move", async () => {
    await found(report([2]));
    let end!: (m: MovedFileDto[]) => void;
    vi.spyOn(api, "trashFiles").mockReturnValue(new Promise((r) => (end = r)));
    const stop = vi.spyOn(api, "stopFiles").mockResolvedValue();
    fireEvent.click(boxes()[1]);
    fireEvent.click(button(/^Move to/));
    expect(boxes().every((b) => b.disabled)).toBe(true);
    expect(button("Search again").disabled).toBe(true);
    await act(async () => fireEvent.click(button("Stop moving")));
    expect(stop).toHaveBeenCalledWith("duplicates");
    await act(async () => end([{ id: 2, bytes: 0, stays: { id: "trash.stopped", args: {}, en: "" } }]));
    expect(screen.getByText("Stopped before this file was moved.")).toBeTruthy();
  });

  it("draws a long list bit by bit", async () => {
    await found(report(Array<number>(100).fill(2)));
    expect(boxes()).toHaveLength(40);
    fireEvent.click(button("Show more"));
    expect(boxes()).toHaveLength(80);
  });

  it("only lists where there is no Recycle Bin to use", async () => {
    await found(report([2], { can_trash: false }));
    expect(screen.getByText("f2.bin")).toBeTruthy();
    expect(boxes()).toHaveLength(0);
    expect(screen.queryByRole("button", { name: "Nothing picked" })).toBeNull();
  });
});

describe("large files", () => {
  it("cannot pick what belongs to a program, and says so", async () => {
    render(<LargeFiles />);
    fireEvent.click(button("Find large files"));
    await screen.findByText("docker_data.vhdx");
    expect(boxes()).toHaveLength(2);
    expect(boxes().some((b) => b.checked)).toBe(false);
    expect(screen.getAllByText(/belongs to a program/)).toHaveLength(2);
    fireEvent.click(boxes()[0]);
    fireEvent.click(button(/^Move to the Recycle Bin: 1 file/));
    await waitFor(() => expect(screen.queryByText("Recording 2026-09-30.mp4")).toBeNull());
    expect(screen.getByText(/^In the Recycle Bin: 1 file/)).toBeTruthy();
  });
});

describe("old installers", () => {
  const show = () => fireEvent.click(screen.getByRole("radio", { name: "Old installers" }));

  it("are looked for only when asked, keep the other list and pick nothing", async () => {
    const search = vi.spyOn(api, "oldInstallers");
    const trash = vi.spyOn(api, "trashFiles");
    render(<LargeFiles />);
    fireEvent.click(button("Find large files"));
    await screen.findByText("docker_data.vhdx");
    expect(search).not.toHaveBeenCalled();
    show();
    await screen.findByText("ExampleOffice-Setup.exe", undefined, { timeout: 3000 });
    expect(boxes().map((b) => b.checked)).toEqual([false, false, false]);
    expect(screen.queryByText("docker_data.vhdx")).toBeNull();
    fireEvent.click(boxes()[2]);
    fireEvent.click(button(/^Move to the Recycle Bin: 1 file/));
    await waitFor(() => expect(screen.queryByText("ExampleMailInstaller.exe")).toBeNull());
    expect(trash.mock.calls[0].slice(0, 2)).toEqual(["installers", [53]]);
    fireEvent.click(screen.getByRole("radio", { name: "Largest" }));
    expect(screen.getByText("docker_data.vhdx")).toBeTruthy();
    show();
    expect(search).toHaveBeenCalledTimes(1);
  });

  it("does not call an empty list clean, and says when the folder is missing", async () => {
    const none = { folder: "C:\\Dl", older_than_days: 30, files: [], total_bytes: 0, truncated: true, can_trash: true };
    const search = vi.spyOn(api, "oldInstallers").mockResolvedValue(none);
    render(<LargeFiles />);
    show();
    await screen.findByText("No old installers in C:\\Dl.");
    expect(screen.getByText(/Not everything was looked at/)).toBeTruthy();
    search.mockResolvedValue({ ...none, folder: null });
    fireEvent.click(button("Search again"));
    await screen.findByText("Your downloads folder was not found.");
  });
});
