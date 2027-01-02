/** The pages of 3.5: folders, devices, what starts along, and the receipts. */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

vi.mock("../api", async (original) => {
  const real = await original<typeof import("../api")>();
  return {
    ...real,
    folderSizes: vi.fn(real.folderSizes),
    stopFolderSizes: vi.fn(real.stopFolderSizes),
    openHardwarePage: vi.fn(async () => undefined),
    installMakerProgram: vi.fn(async () => "done" as const),
    undoUpdate: vi.fn(real.undoUpdate),
    undoOutlook: vi.fn(real.undoOutlook),
    getSystemInfo: vi.fn(real.getSystemInfo),
    optionalDrivers: vi.fn(real.optionalDrivers),
    installOptionalDriver: vi.fn(real.installOptionalDriver),
  };
});

import * as api from "../api";
import { emitLocal } from "../events";
import { smallerBytes } from "../folder-steps";
import { setLanguage } from "../i18n";
import Devices from "../pages/Devices";
import Drivers from "../pages/Drivers";
import Folders from "../pages/Folders";
import History from "../pages/History";
import Startup from "../pages/Startup";
import Updates from "../pages/Updates";
import { StoreProvider } from "../store";
import type { Folder, FolderReport } from "../types";

const slow = { timeout: 8000 };
const withStore = (node: React.ReactNode) => render(<StoreProvider>{node}</StoreProvider>);

const folder = (path: string, bytes: number, own: number, folders: Folder[] = []): Folder => ({
  path, name: path.split("/").at(-1) ?? path, bytes, files: 3, own_bytes: own, folders,
});
const report = (root: Folder | null, over: Partial<FolderReport> = {}): FolderReport => ({
  root, used_bytes: null, unreadable: 0, truncated: false, problem: null, ...over,
});
const GB = 1024 ** 3;

beforeEach(() => vi.clearAllMocks());

describe("disk space", () => {
  const start = async () => fireEvent.click(await screen.findByRole("button", { name: /in C:\\$/ }, slow));

  it("adds up what is too small to be listed", () => {
    expect(smallerBytes(folder("a", 10, 2, [folder("a/b", 5, 5)]))).toBe(3);
    expect(smallerBytes(folder("a", 5, 5))).toBe(0);
  });

  it("goes down without counting again, and counts only where the list ends", async () => {
    const deep = folder("C:/Users/demo", 6 * GB, GB);
    const root = folder("C:", 10 * GB, GB, [folder("C:/Users", 8 * GB, 0, [deep])]);
    vi.mocked(api.folderSizes).mockResolvedValueOnce(report(root, { used_bytes: 12 * GB, unreadable: 2 }));
    render(<Folders />);
    await start();
    fireEvent.click(await screen.findByRole("button", { name: /^Users/ }));
    expect(screen.queryByText("Not visible to Odysync")).toBeNull();
    expect(api.folderSizes).toHaveBeenCalledTimes(1);

    vi.mocked(api.folderSizes).mockResolvedValueOnce(
      report(folder("C:/Users/demo", 6 * GB, GB, [folder("C:/Users/demo/Videos", 5 * GB, 5 * GB)])),
    );
    fireEvent.click(screen.getByRole("button", { name: /^demo/ }));
    // Nothing below it, so there is nothing to open.
    await screen.findByText("Videos");
    expect(screen.queryByRole("button", { name: /^Videos/ })).toBeNull();
    expect(api.folderSizes).toHaveBeenLastCalledWith("C:/Users/demo");

    fireEvent.click(within(screen.getByRole("navigation")).getByRole("button", { name: "C:" }));
    expect(screen.getByText("Not visible to Odysync")).toBeTruthy();
    expect(screen.getByText(/may not look into 2 folders/)).toBeTruthy();
    expect(api.folderSizes).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("button", { name: /delete|remove|bin/i })).toBeNull();
  });

  it("shows how far it is, and that stopped numbers are too low", async () => {
    let finish: (r: FolderReport) => void = () => {};
    vi.mocked(api.folderSizes).mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    render(<Folders />);
    await start();
    act(() => emitLocal("folders-progress", { files: 1200, bytes: 3 * GB }));
    expect(screen.getByText("So far 1,200 files, 3.0 GB")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(api.stopFolderSizes).toHaveBeenCalledTimes(1);
    await act(async () => finish(report(folder("C:", GB, GB), { used_bytes: 9 * GB, truncated: true })));
    expect(screen.getByText(/the real numbers are higher/)).toBeTruthy();
    // What was not reached is not "not visible".
    expect(screen.queryByText("Not visible to Odysync")).toBeNull();
  });
});

describe("devices", () => {
  it("says where a newer version comes from, and never that one is up to date", async () => {
    const { container } = withStore(<Devices />);
    const name = await screen.findByText("NVIDIA Example Card", {}, slow);
    expect(name.closest("li")?.textContent).toContain("Odysync looks for newer versions itself.");
    expect(screen.getByText("Firmware version not known")).toBeTruthy();
    expect(screen.getByText("Odysync knows no official way to update this.")).toBeTruthy();
    expect(container.textContent).not.toMatch(/up to date|outdated|latest/i);
    expect(api.openHardwarePage).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /page for NVIDIA Example Card/ }));
    // The id, not an address.
    expect(api.openHardwarePage).toHaveBeenCalledWith("pci:10de:0001");
  });

  it("offers the maker's own program, and installs it only when asked", async () => {
    withStore(<Devices />);
    // A mouse with the driver of Windows still has firmware of its own.
    const button = await screen.findByRole("button", { name: "Install Logitech G HUB" }, slow);
    expect(api.installMakerProgram).not.toHaveBeenCalled();
    fireEvent.click(button);
    await screen.findByText(/Logitech G HUB is installed/);
    expect(api.installMakerProgram).toHaveBeenCalledWith("Logitech.GHUB");

    vi.mocked(api.installMakerProgram).mockResolvedValueOnce("cancelled");
    fireEvent.click(screen.getByRole("button", { name: "Install Armoury Crate" }));
    await screen.findByText("Armoury Crate was not installed.");
    expect(screen.queryByText(/is installed\./)).toBeNull();
  });
});

describe("optional drivers", () => {
  it("are looked for only when asked, and installed one at a time after a question", async () => {
    vi.mocked(api.getSystemInfo).mockResolvedValue({
      os: "Windows", platform: "windows", elevated: true, version: "0", config_error: null,
    });
    withStore(<Drivers />);
    const look = await screen.findByRole("button", { name: "Look for optional drivers" }, slow);
    expect(api.optionalDrivers).not.toHaveBeenCalled();
    fireEvent.click(look);
    const install = await screen.findByRole("button", { name: /^Install the optional driver/ }, slow);
    // Firmware, and what has no device here, is shown with the reason only.
    expect(screen.getByText(/This is firmware/)).toBeTruthy();
    expect(screen.getByText(/The device for this driver was not found/)).toBeTruthy();
    expect(screen.getByText(/Its date is before/)).toBeTruthy();

    await waitFor(() => expect((install as HTMLButtonElement).disabled).toBe(false), slow);
    fireEvent.click(install);
    expect(api.installOptionalDriver).not.toHaveBeenCalled();
    const ask = screen.getByRole("alertdialog");
    expect(ask.textContent).toContain("Its date is before");
    fireEvent.click(within(ask).getByRole("button", { name: "Install" }));
    await waitFor(() => expect(api.optionalDrivers).toHaveBeenCalledTimes(2), slow);
    expect(api.installOptionalDriver).toHaveBeenCalledWith("opt-1", true);
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Install the optional/ })).toBeNull(), slow);
  }, 20_000);
});

describe("a search for optional drivers that takes too long", () => {
  it("can be left, says so, and its late answer changes nothing", async () => {
    let answer: (found: Awaited<ReturnType<typeof api.optionalDrivers>>) => void = () => {};
    vi.mocked(api.optionalDrivers).mockImplementationOnce(() => new Promise((done) => (answer = done)));
    withStore(<Drivers />);
    fireEvent.click(await screen.findByRole("button", { name: "Look for optional drivers" }, slow));
    const looking = await screen.findByText(/^Asking Windows Update/, {}, slow);
    fireEvent.click(within(looking.parentElement!).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByText(/^Asking Windows Update/)).toBeNull();
    expect(screen.getByText(/^Cancelled\. Windows may/)).toBeTruthy();
    await act(async () => answer({ items: [], notes: [] }));
    expect(screen.queryByText("Windows Update offers no optional drivers.")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Look for optional drivers" }));
    expect(await screen.findByText(/This is firmware/, {}, slow)).toBeTruthy();
    expect(screen.queryByText(/^Cancelled/)).toBeNull();
  }, 20_000);
});

describe("devices with a problem", () => {
  it("are explained in the language of the app", async () => {
    await setLanguage("de");
    withStore(<Drivers />);
    expect(await screen.findByText(/^Windows hat das Gerät angehalten/, {}, slow)).toBeTruthy();
    expect(screen.getByText(/^Bei USB-Geräten/)).toBeTruthy();
    await setLanguage("en");
  }, 20_000);
});

describe("how long Windows takes to start", () => {
  it("adds up only what one waits for, and keeps the two kinds apart", async () => {
    withStore(<Startup />);
    // 20.9 and 2.1 seconds, without the programs.
    expect(await screen.findByText("23 sec", {}, slow)).toBeTruthy();
    // No sum for a fast start, where the first part is not known.
    const fast = screen.getByText(/loads a saved part/).parentElement!;
    expect(fast.textContent).toContain("up to the desktop: 2 sec");
    expect(fast.textContent).not.toContain("Windows up to signing in");
    expect(screen.getByText("The last 3 starts")).toBeTruthy();
  });
});

describe("what starts along", () => {
  it("is listed without anything to switch", async () => {
    withStore(<Startup />);
    const row = (await screen.findByText("Docker Desktop Service", {}, slow)).closest("li");
    expect(row?.textContent).toContain("46.0 MB");
    expect(within(row!).queryByRole("switch")).toBeNull();
    expect(screen.getByText(/71 entries from Microsoft/)).toBeTruthy();
  });
});

describe("the history", () => {
  it("has a receipt, or says that there is none", async () => {
    withStore(<History />);
    expect(await screen.findAllByText("Node.js", {}, slow)).not.toHaveLength(0);
    expect(screen.getAllByText("SHA-256 checksum")).toHaveLength(2);
    expect(screen.getAllByText("There is no receipt for this update.").length).toBeGreaterThan(0);
    expect(screen.getByText("taken back")).toBeTruthy();
  });

  it("takes an update back only after saying what that means", async () => {
    withStore(<History />);
    fireEvent.click(await screen.findByRole("button", { name: /Visual Studio Code back to version/ }, slow));
    expect(api.undoUpdate).not.toHaveBeenCalled();
    const ask = screen.getByRole("alertdialog");
    expect(ask.textContent).toContain("not its data");
    expect(ask.textContent).toContain("Security holes");
    // Not offered where it cannot be done, but with the reason.
    expect(screen.queryByRole("button", { name: /LocalSend back to version/ })).toBeNull();
    expect(screen.getByText(/LocalSend has changed since/)).toBeTruthy();
    fireEvent.click(within(ask).getByRole("button", { name: "Take update back" }));
    expect(await screen.findByText(/is back at version 1.139.1/, {}, slow)).toBeTruthy();
    expect(api.undoUpdate).toHaveBeenCalledWith("direct:user:vscode");
  });
});

describe("before installing", () => {
  it("asks what can be taken back only when somebody wants to know", async () => {
    withStore(<Updates />);
    const summary = await screen.findByText("What can be taken back afterwards?", {}, slow);
    expect(api.undoOutlook).not.toHaveBeenCalled();
    const details = summary.closest("details")!;
    details.open = true;
    fireEvent(details, new Event("toggle"));
    await waitFor(() => expect(screen.getByText(/has not been tried/)).toBeTruthy(), slow);
    expect(vi.mocked(api.undoOutlook).mock.calls[0][0]).toContain("direct:user:vscode");
  });
});
