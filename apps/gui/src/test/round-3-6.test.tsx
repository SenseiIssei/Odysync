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
    windowsApps: vi.fn(real.windowsApps),
    removeWindowsApp: vi.fn(real.removeWindowsApp),
  };
});

import * as api from "../api";
import App from "../App";
import Packages from "../pages/Packages";
import Privacy from "../pages/Privacy";
import { StoreProvider } from "../store";
import type { PrivacySwitch } from "../types";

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
    fireEvent.click(screen.getByRole("button", { name: /page for Only required/ }));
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
