import {
  Brush,
  History,
  House,
  MonitorCog,
  Package,
  Settings,
  ShieldCheck,
  type LucideIcon,
} from "lucide-react";
import type { Key } from "./i18n";

/**
 * Tab ids are persisted in localStorage, so they stay stable even when a page
 * is renamed or moves: `maintenance` is the page now called "Clean up".
 */
export const TABS = [
  "dashboard",
  "updates",
  "drivers",
  "maintenance",
  "folders",
  "blocked",
  "startup",
  "security",
  "privacy",
  "backup",
  "hardware",
  "devices",
  "packages",
  "history",
  "schedule",
  "profiles",
  "offline",
  "settings",
  "logs",
  "about",
] as const;

export type Tab = (typeof TABS)[number];

export function isTab(value: unknown): value is Tab {
  return typeof value === "string" && (TABS as readonly string[]).includes(value);
}

/** What a page is called, in the row of an area and in messages about it. */
export const PAGE_LABELS: Record<Tab, Key> = {
  dashboard: "nav.home",
  updates: "nav.programs",
  drivers: "nav.drivers",
  maintenance: "nav.cleanup",
  folders: "nav.folders",
  blocked: "nav.blocked",
  startup: "nav.startup",
  security: "nav.security",
  privacy: "nav.privacy",
  backup: "nav.restorePoints",
  hardware: "nav.health",
  devices: "nav.devices",
  packages: "nav.installed",
  history: "nav.history",
  schedule: "nav.automatic",
  profiles: "nav.profiles",
  offline: "nav.offline",
  settings: "nav.general",
  logs: "nav.logs",
  about: "nav.about",
};

/** What only Windows has. Elsewhere these pages are not offered at all. */
export const WINDOWS_ONLY: readonly Tab[] = ["privacy", "blocked"];

export interface Area {
  id: string;
  label: Key;
  icon: LucideIcon;
  /**
   * The pages of the area, the everyday one first: that is what the sidebar
   * opens. The others are one click further, in the row above the page.
   */
  pages: readonly [Tab, ...Tab[]];
}

/** A new page needs an id in `TABS`, a label, and its place here. */
export const AREAS: Area[] = [
  { id: "home", label: "nav.home", icon: House, pages: ["dashboard"] },
  {
    id: "updates",
    label: "nav.updates",
    icon: Package,
    pages: ["updates", "drivers", "packages", "profiles", "offline"],
  },
  { id: "cleanup", label: "nav.cleanup", icon: Brush, pages: ["maintenance", "folders", "blocked"] },
  { id: "protection", label: "nav.protection", icon: ShieldCheck, pages: ["security", "privacy", "backup"] },
  { id: "system", label: "nav.system", icon: MonitorCog, pages: ["hardware", "devices", "startup"] },
  { id: "history", label: "nav.history", icon: History, pages: ["history", "logs"] },
  {
    id: "settings",
    label: "nav.settings",
    icon: Settings,
    pages: ["settings", "schedule", "about"],
  },
];

export function areaOf(tab: Tab): Area {
  return AREAS.find((a) => a.pages.includes(tab)) ?? AREAS[0];
}
