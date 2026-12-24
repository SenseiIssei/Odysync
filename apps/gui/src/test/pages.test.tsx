import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";

// The pages talk to the backend only through `api`; spying on the two calls
// that change things lets the tests assert what would have been sent.
vi.mock("../api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../api")>();
  return {
    ...real,
    scan: vi.fn(real.scan),
    apply: vi.fn(real.apply),
    cleanupRun: vi.fn(async () => []),
    securityScan: vi.fn(real.securityScan),
    getUpdateHistory: vi.fn(real.getUpdateHistory),
    saveConfig: vi.fn(async () => undefined),
    undoChange: vi.fn(real.undoChange),
    automationSet: vi.fn(real.automationSet),
    automationPause: vi.fn(real.automationPause),
  };
});

import * as api from "../api";
import { StoreProvider } from "../store";
import Dashboard from "../pages/Dashboard";
import Maintenance from "../pages/Maintenance";
import Schedule from "../pages/Schedule";
import Settings from "../pages/Settings";
import Startup from "../pages/Startup";
import Updates from "../pages/Updates";

function withStore(node: React.ReactNode) {
  return render(<StoreProvider>{node}</StoreProvider>);
}

describe("Updates", () => {
  it("lists the updates the demo scan returns, with their version jump", async () => {
    withStore(<Updates />);
    const row = (await screen.findByText("Visual Studio Code", {}, { timeout: 4000 })).closest("tr");
    expect(row).not.toBeNull();
    expect(within(row as HTMLElement).getByText("1.140.0")).toBeTruthy();
    expect(within(row as HTMLElement).getByText("1.142.0")).toBeTruthy();
    // Held-back updates say why.
    expect(screen.getAllByText("Needs administrator rights.").length).toBeGreaterThan(0);
  });
});

describe("Cleanup", () => {
  it("asks a second time before anything that cannot be undone is deleted", async () => {
    withStore(<Maintenance />);
    const recycle = await screen.findByLabelText("Clean Recycle Bin", {}, { timeout: 4000 });
    fireEvent.click(recycle);

    const clean = await screen.findByRole("button", { name: /Clean \d+ categor/ });
    fireEvent.click(clean);

    // The first click only arms the confirmation and names the consequence.
    expect(api.cleanupRun).not.toHaveBeenCalled();
    expect(await screen.findByText(/cannot be undone:/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Yes, delete permanently" }));
    await waitFor(() => expect(api.cleanupRun).toHaveBeenCalledTimes(1));
    const ids = vi.mocked(api.cleanupRun).mock.calls[0][0];
    expect(ids).toContain("recycle-bin");
    // Defaults ride along; opt-in categories that were not ticked do not.
    expect(ids).toContain("temp-files");
    expect(ids).not.toContain("shader-cache");
    expect(ids).not.toContain("previous-windows");
  });

  it("clears program caches one by one, and never one whose program runs", async () => {
    vi.mocked(api.cleanupRun).mockClear();
    withStore(<Maintenance />);
    const box = async (name: string) =>
      (await screen.findByLabelText(`Clean the cache of ${name}`, {}, { timeout: 4000 })) as HTMLInputElement;
    // What automatic care would take is ticked, the rest is a choice.
    expect((await box("Microsoft Edge")).checked).toBe(true);
    expect((await box("Discord")).checked).toBe(true);
    expect((await box("npm")).checked).toBe(false);
    expect((await box("Google Chrome")).disabled).toBe(true);
    // Shown only: nothing to tick at all.
    expect(screen.queryByLabelText("Clean the cache of NuGet packages")).toBeNull();
    expect(screen.queryByLabelText("Clean Browser caches")).toBeNull();

    fireEvent.click(await box("npm"));
    fireEvent.click(await box("Microsoft Edge"));
    fireEvent.click(screen.getByRole("button", { name: /Clean \d+ categor/ }));
    await waitFor(() => expect(api.cleanupRun).toHaveBeenCalledTimes(1));
    const [categories, parts] = vi.mocked(api.cleanupRun).mock.calls[0];
    expect(categories).toContain("app-caches");
    expect(categories).not.toContain("browser-cache");
    expect(parts?.toSorted()).toEqual(["discord", "npm"]);
  });
});

describe("Startup", () => {
  it("writes a switch down, takes it back, and asks when something else came since", async () => {
    withStore(<Startup />);
    const spotify = await screen.findByRole("switch", { name: "Stop Spotify from starting at sign-in" }, { timeout: 4000 });
    // For all users: only an administrator can switch it.
    expect(
      (screen.getByRole("switch", { name: "Stop Windows Security from starting at sign-in" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    fireEvent.click(spotify);
    fireEvent.click(
      await screen.findByRole("button", { name: "Take back: Spotify no longer starts when you sign in" }),
    );
    expect(await screen.findByRole("switch", { name: "Stop Spotify from starting at sign-in" })).toBeTruthy();
    expect(await screen.findByText("taken back")).toBeTruthy();
    expect(api.undoChange).toHaveBeenLastCalledWith(expect.any(String), false);

    // Something else has changed OneDrive since.
    const calls = vi.mocked(api.undoChange).mock.calls.length;
    const older = "Take back: OneDrive no longer starts when you sign in";
    await waitFor(() =>
      expect((screen.getByRole("button", { name: older }) as HTMLButtonElement).disabled).toBe(false),
    );
    fireEvent.click(screen.getByRole("button", { name: older }));
    expect(api.undoChange).toHaveBeenCalledTimes(calls);
    fireEvent.click(screen.getByRole("button", { name: "Take back anyway" }));
    await waitFor(() => expect(api.undoChange).toHaveBeenLastCalledWith("1", true));
  });
});

describe("Settings", () => {
  it("turns an optional source on through enabled_backends, not disabled_backends", async () => {
    withStore(<Settings />);
    const winget = await screen.findByRole("switch", { name: "Use winget" }, { timeout: 4000 });
    expect(winget.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(winget);
    expect(winget.getAttribute("aria-checked")).toBe("true");

    fireEvent.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(api.saveConfig).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(api.saveConfig).mock.calls[0][0];
    expect(saved.enabled_backends).toContain("winget");
    expect(saved.disabled_backends).not.toContain("winget");
  });
});

describe("Home", () => {
  it("fixes safe updates and junk files in one click, and leaves drivers alone", async () => {
    const real = await vi.importActual<typeof import("../api")>("../api");
    vi.mocked(api.scan).mockImplementation(async () => {
      const result = await real.scan();
      return {
        ...result,
        actionable: [
          ...result.actionable,
          {
            backend: "windows-drivers",
            id: "intel-wifi",
            name: "Intel Wi-Fi driver",
            installed: "23.1",
            available: "23.4",
            size_bytes: null,
          },
        ],
      };
    });

    // Not the demo's: its seconds of installing would count against the waits below.
    vi.mocked(api.apply).mockImplementationOnce(async ({ updates }) => ({
      updated: updates.length,
      failed: 0,
      skipped: 0,
      reboot_required: false,
      exit_code: 0,
      entries: [],
    }));

    withStore(<Dashboard onNavigate={() => {}} />);
    const fix = await screen.findByRole("button", { name: "Take care of it" }, { timeout: 8000 });
    fireEvent.click(fix);

    await waitFor(() => expect(api.apply).toHaveBeenCalledTimes(1), { timeout: 4000 });
    const sent = vi.mocked(api.apply).mock.calls[0][0].updates.map((u) => u.backend);
    expect(sent.length).toBeGreaterThan(0);
    expect(sent).not.toContain("windows-drivers");
    // Developer packages are the developer's call, not a background job.
    expect(sent).not.toContain("pip");
    expect(sent).not.toContain("npm");

    await waitFor(() => expect(api.cleanupRun).toHaveBeenCalled(), { timeout: 4000 });
    const ids = vi.mocked(api.cleanupRun).mock.calls.at(-1)![0];
    expect(ids).toContain("temp-files");
    expect(ids).not.toContain("recycle-bin");
    expect(ids).not.toContain("shader-cache");
    // The same caches automatic care would take, and no other.
    expect(vi.mocked(api.cleanupRun).mock.calls.at(-1)![1]).toEqual(["edge", "discord"]);

    // The driver is still there, for a person to start.
    expect(await screen.findByText(/driver or system update to review/, {}, { timeout: 4000 })).toBeTruthy();
  }, 20000);

  it("does not offer its button before the last check of the start has begun", async () => {
    const audit = vi.mocked(api.securityScan);
    audit.mockClear();
    // A remembered audit would not run again.
    localStorage.clear();
    // Every check has answered, and only the history is still being read.
    let release = () => {};
    vi.mocked(api.getUpdateHistory).mockImplementationOnce(
      () => new Promise((resolve) => (release = () => resolve([]))),
    );
    vi.mocked(api.scan).mockImplementationOnce(async () => {
      setTimeout(() => release(), 1500);
      return {
        actionable: [{ backend: "direct", id: "editor", name: "Editor", installed: "1", available: "2", size_bytes: null }],
        skipped: [],
        total: 1,
        failed_backends: [],
      };
    });
    const early: boolean[] = [];
    const watch = new MutationObserver(() => {
      // By its text: looking for a role at every change takes seconds.
      if (document.body.textContent.includes("Take care of it")) early.push(audit.mock.calls.length === 0);
    });
    watch.observe(document.body, { childList: true, subtree: true });
    withStore(<Dashboard onNavigate={() => {}} />);
    await screen.findByText("Take care of it", {}, { timeout: 8000 });
    watch.disconnect();
    expect(early[0]).toBe(false);
  }, 20000);

  it("switches automatic care and keeps when it runs", async () => {
    withStore(<Dashboard onNavigate={() => {}} />);
    const toggle = await screen.findByRole("switch", { name: "Automatic care" });
    await waitFor(() => expect((toggle as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(toggle);
    await waitFor(() => expect(api.automationSet).toHaveBeenLastCalledWith(false, "daily", "12:00"));
    await waitFor(() => expect((toggle as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(toggle);
    await waitFor(() => expect(api.automationSet).toHaveBeenLastCalledWith(true, "daily", "12:00"));
  });
});

describe("Automatic care", () => {
  it("takes a new time when the field is left, and a pause that ends again", async () => {
    withStore(<Schedule />);
    const time = await screen.findByLabelText("At", { selector: "#care-time" }, { timeout: 4000 });
    const calls = vi.mocked(api.automationSet).mock.calls.length;
    fireEvent.change(time, { target: { value: "18:30" } });
    expect(api.automationSet).toHaveBeenCalledTimes(calls);
    fireEvent.blur(time);
    await waitFor(() => expect(api.automationSet).toHaveBeenLastCalledWith(true, "daily", "18:30"));
    expect(await screen.findByDisplayValue("18:30")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "For one week" }));
    await screen.findByText(/^Paused until/);
    const until = new Date(vi.mocked(api.automationPause).mock.calls[0][0]!).getTime();
    expect(Math.round((until - Date.now()) / 86_400_000)).toBe(7);
    fireEvent.click(screen.getByRole("button", { name: "Go on now" }));
    await screen.findByText(/^Once a day/);
  });

  it("says what the last run did and why something waits", async () => {
    withStore(<Schedule />);
    expect(await screen.findByText("Telegram Desktop", {}, { timeout: 4000 })).toBeTruthy();
    expect(screen.getByText("Firefox is open. Close it, then the update works.")).toBeTruthy();
    expect(screen.getByText(/Stopped because you were using the PC/)).toBeTruthy();
  });
});
