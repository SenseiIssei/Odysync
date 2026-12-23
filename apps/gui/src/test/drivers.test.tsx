import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as api from "../api";
import { DriverNote } from "../components/DriverNote";
import Drivers from "../pages/Drivers";
import { StoreProvider } from "../store";
import type { DriverRestoreDto, UpdateDto } from "../types";

const slow = { timeout: 5000 };
const update = (backend: string, name: string): UpdateDto => ({
  backend, id: name, name, installed: "1", available: "2", size_bytes: null,
});
const report = (over: Partial<DriverRestoreDto>): DriverRestoreDto => ({
  restored: [], already_current: [], failed: [], kept: [], unused: [], after_restart: [], reboot_required: false, ...over,
});
const kept = (device: string, removable: string | null) => ({
  said: { id: "driverBackup.kept", args: { device, version: "2.0" }, en: "" },
  removable,
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("before a driver update", () => {
  it("promises a saved driver only where one is saved, and never for firmware", () => {
    const { container, rerender } = render(<DriverNote selected={[update("direct", "Editor")]} />);
    expect(container.innerHTML).toBe("");

    rerender(<DriverNote selected={[update("windows-drivers", "Audio"), update("msi-center", "MSI Center")]} />);
    expect(screen.getByText(/Odysync saves the driver the device uses now/)).toBeTruthy();
    expect(screen.getByText(/another tool installs it: .*MSI Center/)).toBeTruthy();
    expect(screen.getByText(/Firmware updates cannot be undone/)).toBeTruthy();

    rerender(<DriverNote selected={[update("dell-firmware", "BIOS")]} />);
    expect(screen.queryByText(/Odysync saves the driver/)).toBeNull();
    expect(screen.queryByText(/another tool/)).toBeNull();
    expect(screen.getByText(/Firmware updates cannot be undone/)).toBeTruthy();
  });
});

describe("restoring a driver", () => {
  beforeEach(() => {
    vi.spyOn(api, "getSystemInfo").mockResolvedValue(
      { platform: "windows", elevated: true } as Awaited<ReturnType<typeof api.getSystemInfo>>,
    );
  });

  const restore = async () => {
    render(<StoreProvider><Drivers /></StoreProvider>);
    fireEvent.click((await screen.findAllByRole("button", { name: /^Restore the backup of/ }, slow))[0]);
    fireEvent.click(await screen.findByRole("button", { name: "Restore these drivers" }));
  };

  it("names the driver that stays, and removes it only after a question", async () => {
    vi.spyOn(api, "driverBackupRestore").mockResolvedValue(
      report({ kept: [kept("Sound card", "oem60.inf"), kept("Microphone", "oem60.inf"), kept("Wi-Fi", null)] }),
    );
    const remove = vi.spyOn(api, "driverBackupRemoveNewer").mockResolvedValue(report({ restored: ["oem1.inf"] }));
    await restore();

    expect(await screen.findByText(/Sound card still uses the other driver \(version 2\.0\)/, {}, slow)).toBeTruthy();
    expect(screen.getByText("Odysync cannot remove the other driver.")).toBeTruthy();
    expect(screen.queryByText(/restored\.$/)).toBeNull();

    // One driver, however many devices it serves.
    const offer = screen.getByRole<HTMLButtonElement>("button", { name: "Remove the other driver (oem60.inf)" });
    await waitFor(() => expect(offer.disabled).toBe(false));
    fireEvent.click(offer);
    expect(remove).not.toHaveBeenCalled();
    const question = screen.getByRole("alertdialog");
    expect(within(question).getByText(/for every device that uses it/)).toBeTruthy();
    fireEvent.click(within(question).getByRole("button", { name: "Remove the other driver (oem60.inf)" }));
    await waitFor(() => expect(remove).toHaveBeenCalledWith(expect.any(String), "oem60.inf"));
    expect(await screen.findByText("1 driver restored.", {}, slow)).toBeTruthy();
    expect(screen.queryByText(/still uses the other driver/)).toBeNull();
  });

  it("does not call it done while only a restart can tell, and shows a refusal in words", async () => {
    const answer = vi.spyOn(api, "driverBackupRestore").mockResolvedValue(
      report({ after_restart: ["oem1.inf"], reboot_required: true }),
    );
    await restore();
    expect(await screen.findByText(/Only the restart decides .*: 1\./, {}, slow)).toBeTruthy();
    expect(screen.queryByText(/restored\./)).toBeNull();

    cleanup();
    answer.mockRejectedValue({ id: "driverBackup.needsAdmin", args: {}, en: "x" });
    await restore();
    expect(await screen.findByText("Changing the driver store needs administrator rights.", {}, slow)).toBeTruthy();
  });

  it("offers no way back from a backup other programs could change, and says where it is", async () => {
    vi.spyOn(api, "driverBackups").mockResolvedValue([{
      id: "2026-10-12T19-04-11Z", created_at: "2026-10-12T19:04:11Z", reason: "manual",
      package_count: 3, size_bytes: 1, complete: true,
      not_restorable: { id: "driverBackup.unprotected", args: { path: "C:\\old\\place" }, en: "" },
    }]);
    render(<StoreProvider><Drivers /></StoreProvider>);
    expect(await screen.findByText(/This backup is in C:\\old\\place/, {}, slow)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Restore the backup of/ })).toBeNull();
  });

  it("says without administrator rights that nothing can be saved or installed", async () => {
    vi.spyOn(api, "getSystemInfo").mockResolvedValue(
      { platform: "windows", elevated: false } as Awaited<ReturnType<typeof api.getSystemInfo>>,
    );
    render(<StoreProvider><Drivers /></StoreProvider>);
    expect(await screen.findByText(/can neither save nor restore a driver, so it installs no driver updates/, {}, slow)).toBeTruthy();
    const restores = await screen.findAllByRole<HTMLButtonElement>("button", { name: /^Restore the backup of/ }, slow);
    expect(restores.every((b) => b.disabled)).toBe(true);
  });
});
