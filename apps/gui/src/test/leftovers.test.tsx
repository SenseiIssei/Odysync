import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import * as api from "../api";
import { Leftovers } from "../components/Leftovers";
import Startup from "../pages/Startup";
import { StoreProvider } from "../store";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const box = (name: string) => screen.getByRole<HTMLInputElement>("checkbox", { name: `Pick ${name}` });
const button = (name: RegExp | string) => screen.getByRole<HTMLButtonElement>("button", { name });
const DESKTOP = "C:\\Users\\demo\\Desktop\\Old Racer.lnk";
const FOR_ALL =
  "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Old Racer\\Uninstall Old Racer.lnk";

async function find(elevated = false) {
  const view = render(<StoreProvider><Leftovers elevated={elevated} /></StoreProvider>);
  fireEvent.click(button("Find leftovers"));
  await screen.findByText("Broken shortcuts");
  return view;
}

describe("leftovers of programs", () => {
  it("picks nothing by itself, and locks what needs administrator rights", async () => {
    await find();
    expect(screen.getAllByRole<HTMLInputElement>("checkbox").some((b) => b.checked)).toBe(false);
    expect(button("Nothing picked").disabled).toBe(true);
    expect(box(FOR_ALL).disabled).toBe(true);
    expect(within(box(FOR_ALL).closest("li")!).getByText(/needs administrator rights/)).toBeTruthy();
    expect(screen.getByText(/does not make the PC faster/)).toBeTruthy();
  });

  it("lets an administrator pick everything", async () => {
    await find(true);
    expect(box(FOR_ALL).disabled).toBe(false);
    expect(screen.queryByText(/needs administrator rights/)).toBeNull();
  });

  it("says why something stays", async () => {
    await find();
    const remove = vi.spyOn(api, "removeOrphans").mockResolvedValue([
      { id: 21, stays: { id: "orphan.stays", args: {}, en: "" } },
    ]);
    fireEvent.click(box(DESKTOP));
    fireEvent.click(button("Remove what is picked (1)"));
    expect(await screen.findByText(/^Not removed: 1\./)).toBeTruthy();
    expect(remove).toHaveBeenCalledWith([21]);
    expect(within(box(DESKTOP).closest("li")!).getByText(/no longer the way the search found it/)).toBeTruthy();
  });

  it("takes away what was removed, and offers the way back right there", async () => {
    const { unmount } = await find();
    fireEvent.click(box(DESKTOP));
    fireEvent.click(box("Old Racer"));
    fireEvent.click(button("Remove what is picked (2)"));
    expect(await screen.findByText("Removed: 2.")).toBeTruthy();
    expect(screen.queryByRole("checkbox", { name: `Pick ${DESKTOP}` })).toBeNull();
    // Only what was removed here, not what was switched on the startup page.
    expect(screen.queryByText(/no longer starts when you sign in/)).toBeNull();
    fireEvent.click(await screen.findByRole("button", { name: /Old Racer: broken shortcut removed/ }));
    expect(await screen.findByText("taken back")).toBeTruthy();
    unmount();
    render(<StoreProvider><Startup /></StoreProvider>);
    expect((await screen.findAllByText(/no longer starts when you sign in/)).length).toBeGreaterThan(0);
    expect(screen.queryByText(/broken shortcut removed/)).toBeNull();
  });
});
