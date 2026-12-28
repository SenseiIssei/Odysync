import { afterEach, describe, expect, it, vi } from "vitest";
import { act, render, screen, waitFor } from "@testing-library/react";
import * as api from "../api";
import { StoreProvider } from "../store";
import Updates from "../pages/Updates";

const remembered = (version: number, at = Date.now() - 60_000) =>
  JSON.stringify({
    v: version,
    at,
    data: {
      actionable: [
        {
          backend: "direct",
          id: "user:remembered-app",
          name: "Remembered App",
          installed: "1.0.0",
          available: "1.1.0",
          size_bytes: null,
        },
      ],
      skipped: [],
      total: 1,
      failed_backends: [],
    },
  });

afterEach(() => localStorage.clear());

vi.mock("../api", async (importOriginal) => ({ ...(await importOriginal<typeof import("../api")>()) }));

describe("remembered results", () => {
  it("shows the last scan at once and replaces it with the fresh one", async () => {
    localStorage.setItem("odysync.cache.scan", remembered(1));
    render(
      <StoreProvider>
        <Updates />
      </StoreProvider>,
    );
    // Before any command has answered.
    expect(screen.getByText("Remembered App")).toBeTruthy();

    // The demo scan arrives and takes its place.
    expect(await screen.findByText("Visual Studio Code", {}, { timeout: 6000 })).toBeTruthy();
    await waitFor(() => expect(screen.queryByText("Remembered App")).toBeNull());
    // …and is remembered for next time, once every source has answered.
    await waitFor(
      () => expect(localStorage.getItem("odysync.cache.scan")).toContain("Visual Studio Code"),
      { timeout: 6000 },
    );
  }, 15000);

  it("does not repeat a check that is only minutes old because the window opened", async () => {
    const devices = (at: number) => JSON.stringify({ v: 1, at, data: [] });
    const asked = vi.spyOn(api, "deviceProblems");
    localStorage.setItem("odysync.cache.devices", devices(Date.now() - 60_000));
    const first = render(<StoreProvider>{null}</StoreProvider>);
    await act(() => new Promise((resolve) => setTimeout(resolve, 500)));
    expect(asked).not.toHaveBeenCalled();
    first.unmount();

    localStorage.setItem("odysync.cache.devices", devices(Date.now() - 60 * 60_000));
    render(<StoreProvider>{null}</StoreProvider>);
    await waitFor(() => expect(asked).toHaveBeenCalledTimes(1), { timeout: 6000 });
  }, 15000);

  it("ignores a result written by another cache version or too long ago", () => {
    localStorage.setItem("odysync.cache.scan", remembered(0));
    const { unmount } = render(
      <StoreProvider>
        <Updates />
      </StoreProvider>,
    );
    expect(screen.queryByText("Remembered App")).toBeNull();
    unmount();

    localStorage.setItem("odysync.cache.scan", remembered(1, Date.now() - 30 * 24 * 3600 * 1000));
    render(
      <StoreProvider>
        <Updates />
      </StoreProvider>,
    );
    expect(screen.queryByText("Remembered App")).toBeNull();
  });
});
