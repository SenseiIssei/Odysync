/** The pages of 3.6: what an uninstaller left behind, privacy, Windows apps, and files in use. */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";

vi.mock("../api", async (original) => {
  const real = await original<typeof import("../api")>();
  return {
    ...real,
    findLeftovers: vi.fn(real.findLeftovers),
    trashLeftovers: vi.fn(real.trashLeftovers),
  };
});

import * as api from "../api";
import Packages from "../pages/Packages";
import { StoreProvider } from "../store";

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
