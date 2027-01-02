import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

vi.mock("../api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../api")>();
  return {
    ...real,
    installedDetails: vi.fn(real.installedDetails),
    listInstalledPackages: vi.fn(real.listInstalledPackages),
    uninstallProgram: vi.fn(real.uninstallProgram),
    openProgram: vi.fn(real.openProgram),
    closeAndUpdate: vi.fn(real.closeAndUpdate),
    waitAndUpdate: vi.fn(real.waitAndUpdate),
    waitingUpdates: vi.fn(async () => []),
    stopWaiting: vi.fn(async () => []),
    cancelApply: vi.fn(async () => undefined),
  };
});

import * as api from "../api";
import { ApplyProgressView } from "../components/Progress";
import { OpenProgramActions, WaitedResults, WaitingUpdates } from "../components/OpenPrograms";
import { emitLocal } from "../events";
import Packages from "../pages/Packages";
import { programRows, sortRows } from "../programs";
import { StoreProvider } from "../store";
import type { InstalledProgramDto, OpenProgram, OpenProgramResult, UninstallResult } from "../types";

const slow = { timeout: 8000 };
const program = (name: string, more: Partial<InstalledProgramDto> = {}): InstalledProgramDto => ({
  key: `key-${name}`,
  name,
  version: "1.0",
  publisher: "Someone",
  size_bytes: 5 * 1024 * 1024,
  installed_on: "2026-03-29",
  can_uninstall: true,
  package: null,
  ...more,
});
const withStore = (node: React.ReactNode) => render(<StoreProvider>{node}</StoreProvider>);
const rowOf = (name: string) => within(screen.getByText(name).closest("tbody") as HTMLElement);
const names = () =>
  [...document.querySelectorAll("tbody td:first-child bdi.font-medium")].map((e) => e.textContent);

describe("the list of programs", () => {
  it("counts what Odysync updates only where it is told which program is which", () => {
    const git = { backend: "direct", id: "machine:git", name: "Git for Windows", version: "2.56.0" };
    const requests = { backend: "pip", id: "requests", name: "requests", version: "2.32.3" };
    const { all, cared, total } = programRows(
      [program("Git", { package: "direct:machine:git" }), program("Photos")],
      [git, requests],
    );
    // The package list adds what is no program, and repeats nothing.
    expect(all.map((r) => [r.name, r.cared])).toEqual([["Git", true], ["Photos", false], ["requests", true]]);
    expect([cared, total]).toEqual([1, 2]);
    expect(programRows([program("Git", { package: undefined })], [git]).cared).toBeNull();
    // Ids that already carry their source are the same ones.
    expect(programRows([program("Git", { package: "direct:machine:git" })], [{ ...git, id: "direct:machine:git" }]).all).toHaveLength(1);
  });

  it("names who else updates a program only where Odysync does not", () => {
    const { all, cared } = programRows(
      [program("Git", { package: "direct:machine:git", updater: "itself" }), program("Game", { package: null, updater: "steam" })],
      [],
    );
    expect(all.map((r) => r.updater)).toEqual([null, "steam"]);
    // That is not the work of Odysync, so it is not counted as such.
    expect(cared).toBe(1);
  });

  it("puts what is unknown last, whichever way it is sorted", () => {
    const { all } = programRows(
      [program("None", { size_bytes: null }), program("Zero", { size_bytes: 0 }), program("Big", { size_bytes: 9e9 }), program("Small")],
      [],
    );
    expect(sortRows(all, "size", true).map((r) => r.name)).toEqual(["Big", "Small", "None", "Zero"]);
    expect(sortRows(all, "size", false).map((r) => r.name)).toEqual(["Small", "Big", "None", "Zero"]);
  });
});

describe("Installed", () => {
  beforeEach(() => {
    vi.mocked(api.uninstallProgram).mockReset();
    vi.mocked(api.listInstalledPackages).mockResolvedValue([]);
  });

  it("says unknown instead of 0, sorts, searches and offers only what can be uninstalled", async () => {
    vi.mocked(api.installedDetails).mockResolvedValue([
      program("Git", { package: "direct:machine:git", size_bytes: 300 * 1024 * 1024 }),
      program("Album", { publisher: null, size_bytes: null, installed_on: null }),
      program("Edge", { can_uninstall: false, publisher: "Microsoft" }),
    ]);
    withStore(<Packages />);
    await screen.findByText("Album", {}, slow);
    expect(screen.getByText("Odysync takes care of 1 of 3 programs.")).toBeTruthy();
    expect(rowOf("Album").getAllByText("Unknown")).toHaveLength(2);
    expect(rowOf("Album").getByText("Publisher: Unknown")).toBeTruthy();
    expect(rowOf("Edge").queryByRole("button")).toBeNull();
    expect(names()).toEqual(["Album", "Edge", "Git"]);
    fireEvent.click(screen.getByRole("button", { name: "Size" }));
    expect(names()).toEqual(["Git", "Edge", "Album"]);
    fireEvent.change(screen.getByPlaceholderText("Filter by name or id"), { target: { value: "microsoft" } });
    await waitFor(() => expect(names()).toEqual(["Edge"]));
  });

  it("draws a long list in steps, and says so when there is none", async () => {
    vi.mocked(api.installedDetails).mockResolvedValue(
      Array.from({ length: 1000 }, (_, i) => program(`Program ${i}`)),
    );
    const { unmount } = withStore(<Packages />);
    await screen.findByText("Program 0", {}, slow);
    expect(names()).toHaveLength(60);
    fireEvent.click(screen.getByRole("button", { name: "Show more" }));
    expect(names()).toHaveLength(120);
    unmount();
    vi.mocked(api.installedDetails).mockResolvedValue([]);
    withStore(<Packages />);
    expect(await screen.findByText("Nothing found", {}, slow)).toBeTruthy();
  });

  it("asks by name before it uninstalls, and says how each of the four ends went", async () => {
    vi.mocked(api.installedDetails).mockResolvedValue([program("Album"), program("Git")]);
    withStore(<Packages />);
    await screen.findByText("Album", {}, slow);
    const start = () => fireEvent.click(screen.getByRole("button", { name: "Uninstall: Album" }));
    start();
    const ask = within(screen.getByRole("alertdialog"));
    expect(ask.getByText(/^Uninstall Album\?.*cannot bring the program back/)).toBeTruthy();
    fireEvent.click(ask.getByRole("button", { name: "Cancel" }));
    expect(api.uninstallProgram).not.toHaveBeenCalled();

    const ends: [UninstallResult, RegExp][] = [
      [{ outcome: "still_there", detail: null }, /Album is still installed/],
      [{ outcome: "cancelled", detail: null }, /Cancelled\. Album stays installed/],
      [{ outcome: "failed", detail: { id: "reason.admin", args: {}, en: "x" } }, /could not be uninstalled: Needs administrator rights/],
      [{ outcome: "gone", detail: null }, /Album is uninstalled/],
    ];
    for (const [answer, text] of ends) {
      vi.mocked(api.uninstallProgram).mockResolvedValueOnce(answer);
      start();
      fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Uninstall" }));
      expect(await screen.findByText(text)).toBeTruthy();
    }
    expect(api.uninstallProgram).toHaveBeenLastCalledWith("key-Album");
    expect(names()).toEqual(["Git"]);
  });
});

describe("an uninstaller that takes its time", () => {
  it("is still known after another page was open", async () => {
    vi.mocked(api.installedDetails).mockResolvedValue([program("Album"), program("Git")]);
    let finish: (r: UninstallResult) => void = () => {};
    vi.mocked(api.uninstallProgram).mockImplementation(() => new Promise((resolve) => (finish = resolve)));
    const page = (shown: boolean) => <StoreProvider>{shown && <Packages />}</StoreProvider>;
    const { rerender } = render(page(true));
    await screen.findByText("Album", {}, slow);
    fireEvent.click(screen.getByRole("button", { name: "Uninstall: Album" }));
    fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Uninstall" }));
    rerender(page(false));
    rerender(page(true));
    expect(screen.getByText(/The uninstaller of Album is open/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Uninstall: Git" }) as HTMLButtonElement).disabled).toBe(true);
    await act(async () => finish({ outcome: "gone", detail: null }));
    expect(screen.getByText("Album is uninstalled.")).toBeTruthy();
    expect(names()).toEqual(["Git"]);
  });
});

describe("a program that is open", () => {
  const id = "direct:user:editor";
  const open: OpenProgram = {
    id, name: "Editor", running: true, can_close: true, can_wait: true, restarts: false, why: null,
  };
  const result = (outcome: OpenProgramResult["outcome"], more: Partial<OpenProgramResult> = {}): OpenProgramResult => ({
    id, name: "Editor", outcome, said: null, reboot_required: false, restarted: false, ...more,
  });
  const entry = {
    id, name: "Editor", status: "failed" as const, detail: "it is running",
    said: { id: "apply.running", args: { name: "Editor" }, en: "it is running" },
  };
  const show = () =>
    withStore(
      <>
        <ApplyProgressView />
        <WaitingUpdates />
        <WaitedResults shown={[entry]} />
        <OpenProgramActions entry={entry} restorePoint />
      </>,
    );
  beforeEach(() => {
    vi.mocked(api.openProgram).mockReset().mockResolvedValue(open);
    vi.mocked(api.closeAndUpdate).mockReset();
  });

  it("is closed only after a word about unsaved work, and can be stopped", async () => {
    let finish: (r: OpenProgramResult) => void = () => {};
    vi.mocked(api.closeAndUpdate).mockImplementation(() => new Promise((resolve) => (finish = resolve)));
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Close and update" }));
    expect(api.closeAndUpdate).not.toHaveBeenCalled();
    const ask = within(screen.getByRole("alertdialog"));
    expect(ask.getByText(/Save your work in Editor first.*open it again yourself/)).toBeTruthy();
    fireEvent.click(ask.getByRole("button", { name: "Close and update" }));
    expect(api.closeAndUpdate).toHaveBeenCalledWith(id, true);
    expect(await screen.findByText(/Waiting for Editor to close/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /cancel/i }));
    expect(api.cancelApply).toHaveBeenCalled();

    const said = { id: "openProgram.staysOpen", args: { name: "Editor" }, en: "x" };
    await act(async () => finish(result("stays_open", { said })));
    expect(await screen.findByText(/Editor stayed open, perhaps because of unsaved work/)).toBeTruthy();
    // It can be tried again.
    expect(await screen.findByRole("button", { name: "Close and update" })).toBeTruthy();
  });

  it("is updated when the user closes it, and the waiting can be ended", async () => {
    const waiting = { id, name: "Editor", from: "1", to: "2", since: "2026-12-24T10:00:00Z" };
    vi.mocked(api.waitAndUpdate).mockResolvedValue([waiting]);
    show();
    fireEvent.click(await screen.findByRole("button", { name: "When I close it" }));
    const stop = await screen.findByRole("button", { name: "Stop waiting: Editor" });
    expect(screen.queryByRole("button", { name: "Close and update" })).toBeNull();
    fireEvent.click(stop);
    await waitFor(() => expect(screen.queryByRole("button", { name: /Stop waiting/ })).toBeNull());
    fireEvent.click(await screen.findByRole("button", { name: "When I close it" }));
    await screen.findByRole("button", { name: "Stop waiting: Editor" });

    // Closed: it leaves the list and is installed, and nothing else is offered.
    act(() => emitLocal("waiting-updates", []));
    expect(await screen.findByText("Installing Editor")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Close and update" })).toBeNull();
    act(() => emitLocal("waiting-update-done", result("updated")));
    expect(await screen.findByText("Editor: Updated.")).toBeTruthy();
  });

  it("offers only what the command layer says is possible", async () => {
    vi.mocked(api.openProgram).mockResolvedValue({
      ...open, can_close: false, why: { id: "openProgram.noWindow", args: { name: "Editor" }, en: "x" },
    });
    const { unmount } = show();
    expect(await screen.findByText(/Editor has no window/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Close and update" })).toBeNull();
    expect(screen.getByRole("button", { name: "When I close it" })).toBeTruthy();
    unmount();
    vi.mocked(api.openProgram).mockResolvedValue({ ...open, running: false, can_close: false, can_wait: false });
    vi.mocked(api.closeAndUpdate).mockResolvedValue(result("updated"));
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Update now" }));
    expect(await screen.findByText("Editor: Updated.")).toBeTruthy();
  });
});
