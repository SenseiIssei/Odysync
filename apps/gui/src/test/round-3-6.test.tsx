/** The pages of 3.6: what an uninstaller left behind, privacy, Windows apps, and files in use. */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";

vi.mock("../api", async (original) => {
  const real = await original<typeof import("../api")>();
  return {
    ...real,
    findLeftovers: vi.fn(real.findLeftovers),
    trashLeftovers: vi.fn(real.trashLeftovers),
    privacySwitches: vi.fn(real.privacySwitches),
    setPrivacySwitch: vi.fn(real.setPrivacySwitch),
    openPrivacySettings: vi.fn(real.openPrivacySettings),
    getSystemInfo: vi.fn(real.getSystemInfo),
    installablePrograms: vi.fn(real.installablePrograms),
    planInstalls: vi.fn(real.planInstalls),
    openProgramPage: vi.fn(async () => undefined),
    installPrograms: vi.fn(real.installPrograms),
    readProgramList: vi.fn(real.readProgramList),
    blockingFind: vi.fn(real.blockingFind),
    blockingClose: vi.fn(real.blockingClose),
    blockingCancel: vi.fn(real.blockingCancel),
    windowsApps: vi.fn(real.windowsApps),
    removeWindowsApp: vi.fn(real.removeWindowsApp),
  };
});

import * as api from "../api";
import App from "../App";
import Blocked from "../pages/Blocked";
import Packages from "../pages/Packages";
import Privacy from "../pages/Privacy";
import { StoreProvider } from "../store";
import type { Blocker, BlockingFound, PrivacySwitch } from "../types";

const slow = { timeout: 8000 };
const withStore = (node: React.ReactNode) => render(<StoreProvider>{node}</StoreProvider>);

beforeEach(() => vi.clearAllMocks());

describe("what a program left behind", () => {
  const uninstall = async (name: string) => {
    withStore(<Packages />);
    fireEvent.click(await screen.findByRole("button", { name: `Uninstall: ${name}` }, slow));
    fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Uninstall" }));
  };

  it("is looked for once it is gone, with nothing picked, and goes to the Recycle Bin", async () => {
    await uninstall("Notepad++");
    const boxes = (await screen.findAllByRole("checkbox", {}, slow)) as HTMLInputElement[];
    // The third folder needs an administrator and has no box.
    expect(boxes.map((b) => b.checked)).toEqual([false, false]);
    expect(screen.getByText(/Only administrators can remove this folder/)).toBeTruthy();
    expect(screen.getByText(/May contain your own files/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /select all|^all/i })).toBeNull();
    expect((screen.getByRole("button", { name: "Nothing picked" }) as HTMLButtonElement).disabled).toBe(true);
    expect(api.trashLeftovers).not.toHaveBeenCalled();

    fireEvent.click(boxes[1]);
    fireEvent.click(screen.getByRole("button", { name: /^Move to the Recycle Bin/ }));
    await screen.findByText(/^Moved to the Recycle Bin/, {}, slow);
    expect(api.trashLeftovers).toHaveBeenCalledWith([3]);
    expect(api.findLeftovers).toHaveBeenCalledTimes(1);
    expect(screen.getAllByRole("checkbox")).toHaveLength(1);
  }, 20_000);

  it("asks again before a folder goes that may hold a wallet", async () => {
    const one = (id: number, cautions: string[]) => ({
      id, path: `C:/${id}`, kind: "data" as const, bytes: 1, files: 1, changed: null, stays: null,
      cautions: cautions.map((c) => ({ id: `leftover.caution.${c}`, args: {}, en: "" })),
    });
    vi.mocked(api.findLeftovers).mockResolvedValueOnce({ name: "x", problem: null, folders: [one(1, ["wallet", "recent"]), one(2, ["own"])] });
    await uninstall("Git for Windows");
    const boxes = await screen.findAllByRole("checkbox", {}, slow);
    const move = () => fireEvent.click(screen.getByRole("button", { name: /^Move to the Recycle Bin/ }));
    fireEvent.click(boxes[0]);
    move();
    expect(screen.getByRole("alertdialog").textContent).toContain("money or access can be lost for good");
    expect(api.trashLeftovers).not.toHaveBeenCalled();
    // Another choice, another question.
    fireEvent.click(boxes[1]);
    expect(screen.queryByRole("alertdialog")).toBeNull();
    move();
    fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Move anyway" }));
    await waitFor(() => expect(api.trashLeftovers).toHaveBeenCalledWith([1, 2]));
  }, 20_000);

  it("is not looked for while the program is there, but on a click later", async () => {
    await uninstall("Adobe Photoshop 2026");
    const look = await screen.findByRole("button", { name: /Look for leftovers/ }, slow);
    expect(api.findLeftovers).not.toHaveBeenCalled();
    fireEvent.click(look);
    await screen.findByText(/is still in the list of programs/, {}, slow);
    fireEvent.click(screen.getByRole("button", { name: "Search again" }));
    // Nothing found is the normal case, and no promise that all is clean.
    await screen.findByText("Nothing is left that clearly belongs to Adobe Photoshop 2026.", {}, slow);
    expect(screen.getByText("Adobe Photoshop 2026 is uninstalled.")).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole("button", { name: "Uninstall: Adobe Photoshop 2026" })).toBeNull());
    expect(api.findLeftovers).toHaveBeenCalledTimes(2);
  }, 20_000);
});

describe("installing new programs", () => {
  const open = async () => {
    vi.mocked(api.getSystemInfo).mockResolvedValue({ os: "", platform: "windows", elevated: false, version: "0", config_error: null });
    const { container } = withStore(<Packages />);
    const choose = await screen.findByRole("radio", { name: "Install new" }, slow);
    expect(api.installablePrograms).not.toHaveBeenCalled();
    fireEvent.click(choose);
    await screen.findByText("Example Mail", {}, slow);
    return container;
  };
  const listFile = (container: HTMLElement, content: string) =>
    fireEvent.change(container.querySelector('input[type="file"]') as HTMLInputElement, {
      target: { files: [new File([content], "odysync-programs.json")] },
    });

  it("takes a list, shows what would happen, and installs exactly that", async () => {
    const container = await open();
    // Nothing picked beforehand, and no box for what is there or not possible.
    const boxes = screen.getAllByRole("checkbox") as HTMLInputElement[];
    expect(boxes).toHaveLength(4);
    expect(boxes.some((b) => b.checked)).toBe(false);
    expect(screen.getByText(/Nobody has checked yet how Example Vault/)).toBeTruthy();

    listFile(container, JSON.stringify({ odysync_programs: 1, programs: ["example-mail", "example-paint", "example-editor", "secret-tool"] }));
    await screen.findByText(/2 programs from the list are picked\. 1 is installed already .* does not know 1 entry\./, {}, slow);
    expect(screen.queryByText(/secret-tool/)).toBeNull();
    expect(api.planInstalls).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Look at 2 programs" }));
    await screen.findByText("This would be installed", {}, slow);
    expect(screen.getByText(/offers no installer for this computer/)).toBeTruthy();
    // By id, not by address.
    fireEvent.click(screen.getByRole("button", { name: /publisher of Example Mail, https:\/\/example-mail\.example/ }));
    expect(api.openProgramPage).toHaveBeenCalledWith("example-mail");
    expect(screen.getByText(/by installing you accept it/)).toBeTruthy();
    expect(api.installPrograms).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Install 1" }));
    await screen.findByText("Result", {}, slow);
    expect(vi.mocked(api.installPrograms).mock.calls[0][0]).toEqual([{ id: "example-mail", version: "3.2.1" }]);
    await screen.findByText("3.2.1 installed", {}, slow);
  }, 20_000);

  it("refuses a file that is too large before it is read", async () => {
    const container = await open();
    listFile(container, "x".repeat(64 * 1024 + 1));
    await screen.findByText("This file is too large for a list of programs.");
    expect(api.readProgramList).not.toHaveBeenCalled();
    listFile(container, "no list");
    await screen.findByText("This file is not a list of programs from Odysync.", {}, slow);
  });
});

describe("files in use", () => {
  const holder = (number: number, name: string, over: Partial<Blocker> = {}): Blocker => ({
    number, name, exe: null, kind: "program", processes: 1, files: [], file_count: 1, can_close: true, why: null, ...over,
  });
  const found = (programs: Blocker[], over: Partial<BlockingFound> = {}): BlockingFound => ({
    path: "C:/x", folder: true, checked: 5, unchecked: 0, complete: true, programs, ...over,
  });
  const pick = async () => fireEvent.click(await screen.findByRole("button", { name: "Choose a folder" }));

  it("asks before it closes the whole program, and goes on with the new numbers", async () => {
    vi.mocked(api.blockingFind).mockResolvedValueOnce(
      found([
        holder(1, "Writer"),
        holder(2, "Player"),
        holder(3, "Sync", { can_close: false, why: { id: "blocked.service", args: { name: "Sync" }, en: "" } }),
      ]),
    );
    vi.mocked(api.blockingClose).mockResolvedValueOnce({
      results: [{ number: 1, name: "Writer", closed: true, why: null }],
      now: found([holder(11, "Player")]),
    });
    render(<Blocked />);
    await pick();
    fireEvent.click(await screen.findByRole("button", { name: "Close Writer" }, slow));
    expect(screen.getByText(/Sync is a service/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Close Sync" })).toBeNull();
    const ask = screen.getByRole("alertdialog");
    expect(ask.textContent).toContain("The whole program closes, not only this file.");
    expect(api.blockingClose).not.toHaveBeenCalled();
    fireEvent.click(within(ask).getByRole("button", { name: "Close it" }));
    await screen.findByText("Writer has closed.", {}, slow);
    expect(api.blockingClose).toHaveBeenLastCalledWith([1]);

    vi.mocked(api.blockingClose).mockResolvedValueOnce({
      results: [{ number: 11, name: "Player", closed: false, why: { id: "blocked.staysOpen", args: { name: "Player" }, en: "" } }],
      now: null,
    });
    fireEvent.click(screen.getByRole("button", { name: "Close Player" }));
    fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Close it" }));
    await screen.findByText(/Player stayed open, perhaps/, {}, slow);
    expect(api.blockingClose).toHaveBeenLastCalledWith([11]);
    // No answer is not "nobody".
    expect(screen.getByText("It is not known who uses it now.")).toBeTruthy();
  });

  it.each([
    [{}, "No program is using it right now."],
    [{ complete: false }, "No program was found, but not everything could be checked."],
    [{ unchecked: 2 }, "No program was found, but not everything could be checked."],
  ])("says that nobody uses it only when all was checked: %o", async (over, text) => {
    vi.mocked(api.blockingFind).mockResolvedValueOnce(found([], over));
    render(<Blocked />);
    await pick();
    expect(await screen.findByText(text, {}, slow)).toBeTruthy();
  });

  it("can be stopped", async () => {
    let finish: (f: BlockingFound) => void = () => {};
    vi.mocked(api.blockingFind).mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    render(<Blocked />);
    await pick();
    fireEvent.click(await screen.findByRole("button", { name: "Cancel" }, slow));
    expect(api.blockingCancel).toHaveBeenCalledTimes(1);
    finish(found([], { complete: false }));
    await screen.findByText(/Not everything in it was checked/);
  });
});

describe("Windows apps", () => {
  it("are only read when chosen, and removed only after a question", async () => {
    vi.mocked(api.getSystemInfo).mockResolvedValue({ os: "", platform: "windows", elevated: false, version: "0", config_error: null });
    withStore(<Packages />);
    const choose = await screen.findByRole("radio", { name: "Windows apps" }, slow);
    expect(api.windowsApps).not.toHaveBeenCalled();
    fireEvent.click(choose);

    fireEvent.click(await screen.findByRole("button", { name: "Uninstall: Weather" }, slow));
    expect(screen.getByRole("alertdialog").textContent).toMatch(/what the app has saved is deleted.*again from the Store/);
    expect(api.removeWindowsApp).not.toHaveBeenCalled();
    fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Uninstall" }));
    await screen.findByText("Weather is uninstalled.", {}, slow);
    expect(screen.queryByRole("button", { name: "Uninstall: Weather" })).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Uninstall: Example Chess" }));
    fireEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Uninstall" }));
    await screen.findByText("Windows did not remove the app: 0x80073CFA", {}, slow);
    expect(screen.getByRole("button", { name: "Uninstall: Example Chess" })).toBeTruthy();
  }, 20_000);
});

describe("privacy", () => {
  const one = (id: PrivacySwitch["id"], over: Partial<PrivacySwitch> = {}): PrivacySwitch => ({
    id, on: false, can_switch: true, needs_admin: false, why: null, ...over,
  });
  const report = (...switches: PrivacySwitch[]) => ({ supported: true, switches });

  it("shows how it is now, why it cannot be switched, and the way to Windows", async () => {
    vi.mocked(api.privacySwitches).mockResolvedValue(
      report(
        one("advertising_id"),
        one("diagnostic_data", {
          on: true, can_switch: false,
          why: { id: "privacy.home", args: {}, en: "" },
        }),
      ),
    );
    withStore(<Privacy />);
    const ads = await screen.findByRole("switch", { name: "Advertising ID off" }, slow);
    const data = screen.getByRole("switch", { name: "Only required diagnostic data" }) as HTMLButtonElement;
    expect([ads, data].map((s) => s.getAttribute("aria-checked"))).toEqual(["false", "true"]);
    expect(data.disabled).toBe(true);
    expect(screen.getByText(/does not list this for Windows Home/)).toBeTruthy();
    // Said before anything is switched.
    expect(screen.getByText(/your organization manages the setting/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /page for “Only required/ }));
    expect(api.openPrivacySettings).toHaveBeenCalledWith("diagnostic_data");
    expect(api.setPrivacySwitch).not.toHaveBeenCalled();
  });

  it("shows what Windows has after a switch, and after one that failed", async () => {
    vi.mocked(api.privacySwitches).mockResolvedValue(report(one("advertising_id")));
    vi.mocked(api.setPrivacySwitch).mockResolvedValueOnce(report(one("advertising_id", { on: true })));
    withStore(<Privacy />);
    const ads = await screen.findByRole("switch", {}, slow);
    fireEvent.click(ads);
    expect(api.setPrivacySwitch).toHaveBeenCalledWith("advertising_id", true);
    await waitFor(() => expect(ads.getAttribute("aria-checked")).toBe("true"));
    await waitFor(() => expect((ads as HTMLButtonElement).disabled).toBe(false));

    vi.mocked(api.setPrivacySwitch).mockRejectedValueOnce({ id: "privacy.unreadable", args: {}, en: "" });
    fireEvent.click(ads);
    await screen.findByText(/something unexpected here/);
    await waitFor(() => expect(ads.getAttribute("aria-checked")).toBe("false"));
  });

  it.each([["windows", true], ["linux", false]])("is offered on %s: %s", async (platform, offered) => {
    vi.mocked(api.getSystemInfo).mockResolvedValue({ os: "", platform, elevated: false, version: "0", config_error: null });
    localStorage.setItem("odysync.activeTab", "security");
    render(<App />);
    await screen.findByRole("heading", { name: "Security" }, slow);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Privacy" }) !== null).toBe(offered), slow);
    localStorage.clear();
  });
});
