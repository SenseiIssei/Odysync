import {
  Suspense,
  lazy,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ComponentType,
} from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  AlertTriangle,
  Minus,
  PanelLeftClose,
  PanelLeftOpen,
  ShieldCheck,
  Square,
  X,
} from "lucide-react";
import * as api from "./api";
import { StoreProvider } from "./store";
import { PageActiveContext, useStore } from "./store-context";
import { AREAS, PAGE_LABELS, TABS, WINDOWS_ONLY, areaOf, isTab, type Area, type Tab } from "./nav";
import { safeListen } from "./events";
import { inTauri } from "./bridge";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { Logo } from "./components/Logo";
import { ProgressAnnouncer } from "./components/Progress";
import { Button, ConfirmBar, ErrorBar } from "./components/ui";
import { errorText, isApplyRunning } from "./format";
import { t, tn, useLanguage } from "./i18n";

import Dashboard from "./pages/Dashboard";

/** Every page but Home is fetched when it is first opened. */
const PAGES: Record<Exclude<Tab, "dashboard">, ComponentType> = {
  updates: lazy(() => import("./pages/Updates")),
  drivers: lazy(() => import("./pages/Drivers")),
  maintenance: lazy(() => import("./pages/Maintenance")),
  folders: lazy(() => import("./pages/Folders")),
  blocked: lazy(() => import("./pages/Blocked")),
  startup: lazy(() => import("./pages/Startup")),
  security: lazy(() => import("./pages/Security")),
  privacy: lazy(() => import("./pages/Privacy")),
  backup: lazy(() => import("./pages/Backup")),
  hardware: lazy(() => import("./pages/Hardware")),
  devices: lazy(() => import("./pages/Devices")),
  packages: lazy(() => import("./pages/Packages")),
  history: lazy(() => import("./pages/History")),
  schedule: lazy(() => import("./pages/Schedule")),
  profiles: lazy(() => import("./pages/Profiles")),
  offline: lazy(() => import("./pages/Offline")),
  settings: lazy(() => import("./pages/Settings")),
  logs: lazy(() => import("./pages/Logs")),
  about: lazy(() => import("./pages/About")),
};

const TAB_STORAGE_KEY = "odysync.activeTab";
const SIDEBAR_KEY = "odysync.sidebar";

export default function App() {
  // Every text is read while rendering, so a new language is a new shell. The
  // data is kept: the store sits outside.
  const language = useLanguage();
  return (
    <ErrorBoundary label="Odysync">
      <StoreProvider>
        <Shell key={language} />
      </StoreProvider>
    </ErrorBoundary>
  );
}

/** Read a tab from the URL hash, so the browser demo can deep-link a page. */
function tabFromHash(): Tab | null {
  const hash = typeof window !== "undefined" ? window.location.hash.replace(/^#\/?/, "") : "";
  return isTab(hash) ? hash : null;
}

function Shell() {
  const store = useStore();
  const [tab, setTab] = useState<Tab>(() => {
    const fromHash = tabFromHash();
    if (fromHash) return fromHash;
    const saved = localStorage.getItem(TAB_STORAGE_KEY);
    return isTab(saved) ? saved : "dashboard";
  });
  const [visited, setVisited] = useState<ReadonlySet<Tab>>(() => new Set([tab]));
  if (!visited.has(tab)) setVisited(new Set(visited).add(tab));
  const [sidebarOpen, setSidebarOpen] = useState(
    () => localStorage.getItem(SIDEBAR_KEY) !== "collapsed",
  );

  useEffect(() => {
    localStorage.setItem(TAB_STORAGE_KEY, tab);
    if (!inTauri) window.history.replaceState(null, "", `#${tab}`);
  }, [tab]);

  useEffect(() => {
    localStorage.setItem(SIDEBAR_KEY, sidebarOpen ? "open" : "collapsed");
  }, [sidebarOpen]);

  useEffect(() => {
    const onHash = () => {
      const next = tabFromHash();
      if (next) setTab(next);
    };
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  const navigate = useCallback((next: Tab) => {
    navigated = true;
    setTab(next);
  }, []);

  // While an update is being installed the page shows that instead; a fresh
  // scan follows on its own.
  const refreshScan = store.scan.refresh;
  const applying = store.apply.running;
  useEffect(
    () =>
      safeListen("tray-scan", () => {
        setTab("updates");
        if (!applying) void refreshScan();
      }),
    [refreshScan, applying],
  );

  // Quitting in the middle of an install can leave a program half installed,
  // so the command refuses and the user is asked, with staying as the default.
  const [askQuit, setAskQuit] = useState(false);
  const [windowError, setWindowError] = useState<string | null>(null);
  const quit = useCallback((force: boolean) => {
    setWindowError(null);
    setAskQuit(false);
    api.quitApp(force).catch((e: unknown) => {
      if (isApplyRunning(e) && !force) setAskQuit(true);
      else setWindowError(t("shell.quitFailed", { error: errorText(e) }));
    });
  }, []);
  useEffect(() => safeListen("tray-quit", () => setAskQuit(true)), []);
  const restartAsAdmin = useCallback(() => {
    setWindowError(null);
    api
      .restartAsAdmin()
      .catch((e: unknown) => setWindowError(t("shell.adminFailed", { error: errorText(e) })));
  }, []);

  // Ctrl+R refreshes the data rather than reloading the webview — a reload in a
  // Tauri window discards every page's state and re-runs the whole startup load.
  const refreshAll = store.refreshAll;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "r") {
        e.preventDefault();
        void refreshAll();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [refreshAll]);

  const info = store.sysInfo.data;
  const platform = info?.platform ?? (inTauri ? "windows" : "web");
  // Windows draws no frame (decorations are off), so the app draws its own
  // title bar and window buttons. macOS keeps its traffic lights over our
  // header; Linux keeps the window manager's frame.
  const frameless = inTauri && platform === "windows";
  const macOverlay = inTauri && platform === "macos";
  const elevated = info?.elevated ?? false;
  const updateCount = store.scan.data?.actionable.length ?? 0;

  const counts = useMemo<Partial<Record<Tab, number>>>(
    () => ({
      updates: updateCount,
      drivers: store.devices.data.length,
    }),
    [updateCount, store.devices.data.length],
  );

  return (
    <div
      className="app-window h-screen flex flex-col text-fg bg-canvas"
      data-frameless={frameless ? "true" : "false"}
    >
      <TitleBar
        frameless={frameless}
        macOverlay={macOverlay}
        elevated={elevated}
        platform={platform}
        sidebarOpen={sidebarOpen}
        onToggleSidebar={() => setSidebarOpen((v) => !v)}
        onQuit={() => quit(false)}
        onRestartAsAdmin={restartAsAdmin}
      />
      <ProgressAnnouncer />

      {askQuit && (
        <div className="mx-6 mt-4 flex-shrink-0">
          <ConfirmBar
            message={t("shell.quitAsk")}
            cancelLabel={t("shell.stay")}
            confirmLabel={t("shell.quitAnyway")}
            onCancel={() => setAskQuit(false)}
            onConfirm={() => quit(true)}
          />
        </div>
      )}
      {windowError && (
        <div className="mx-6 mt-4 flex-shrink-0">
          <ErrorBar
            message={windowError}
            action={
              <Button size="sm" variant="ghost" onClick={() => setWindowError(null)}>
                {t("shell.dismiss")}
              </Button>
            }
          />
        </div>
      )}

      {/* A config file we could not parse is worth interrupting for: the app is
          running on defaults, and the user's holds are in the .corrupt backup. */}
      {info?.config_error && (
        <div className="flex items-start gap-2 mx-6 mt-4 text-sm text-warning bg-warning/10 rounded-lg px-4 py-3 border border-warning/25 flex-shrink-0">
          <AlertTriangle className="w-4 h-4 flex-shrink-0 mt-0.5" />
          <span className="break-words">{info.config_error}</span>
        </div>
      )}

      <div className="flex flex-1 overflow-hidden">
        <Sidebar open={sidebarOpen} tab={tab} onNavigate={navigate} updates={updateCount} />

        <main className="flex-1 min-w-0 flex flex-col">
          <AreaPages
            tab={tab}
            onNavigate={navigate}
            counts={counts}
            windows={!["macos", "linux"].includes(platform)}
          />
          {/*
            A page is mounted when it is first opened and stays mounted, which
            keeps its scroll position, filters and in-flight work. Pages nobody
            opens cost nothing.
          */}
          <div className="flex-1 relative">
            {TABS.filter((id) => visited.has(id)).map((id) => {
              const View = id === "dashboard" ? null : PAGES[id];
              return (
                <Page key={id} active={tab === id}>
                  <ErrorBoundary label={t(PAGE_LABELS[id])}>
                    {View ? <View /> : <Dashboard onNavigate={navigate} />}
                  </ErrorBoundary>
                </Page>
              );
            })}
          </div>
        </main>
      </div>
    </div>
  );
}

function TitleBar({
  frameless,
  macOverlay,
  elevated,
  platform,
  sidebarOpen,
  onToggleSidebar,
  onQuit,
  onRestartAsAdmin,
}: {
  frameless: boolean;
  macOverlay: boolean;
  elevated: boolean;
  platform: string;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  onQuit: () => void;
  onRestartAsAdmin: () => void;
}) {
  // Resolved lazily and defensively: `getCurrentWindow` throws outside a Tauri
  // webview, and a throw here used to blank the entire window.
  const windowAction = (action: "minimize" | "toggleMaximize") => {
    const failed = (e: unknown) => console.error(`[odysync] ${action} failed:`, e);
    try {
      getCurrentWindow()[action]().catch(failed);
    } catch (e) {
      failed(e);
    }
  };

  return (
    <div
      data-tauri-drag-region={frameless || macOverlay ? true : undefined}
      className={`titlebar h-11 flex items-center justify-between gap-3 border-b border-line flex-shrink-0 ${
        // macOS keeps its three buttons on the left in every language.
        macOverlay ? "pl-[84px] pr-3" : "px-3"
      }`}
    >
      <div className="flex items-center gap-2 min-w-0" data-tauri-drag-region={frameless || macOverlay ? true : undefined}>
        <IconButton
          label={t(sidebarOpen ? "shell.collapse" : "shell.expand")}
          onClick={onToggleSidebar}
          expanded={sidebarOpen}
        >
          {sidebarOpen ? <PanelLeftClose className="w-4 h-4 rtl:-scale-x-100" /> : <PanelLeftOpen className="w-4 h-4 rtl:-scale-x-100" />}
        </IconButton>
        <Logo className="w-5 h-5 flex-shrink-0" />
        <span className="text-sm font-semibold">Odysync</span>
      </div>

      <div className="flex items-center gap-1">
        {!elevated && platform === "windows" && (
          <button
            type="button"
            onClick={onRestartAsAdmin}
            className="ms-1 inline-flex items-center gap-1.5 h-8 px-3 rounded-lg border border-line text-xs font-medium text-muted hover:text-fg hover:bg-raised transition-colors"
            title={t("shell.adminWhy")}
          >
            <ShieldCheck className="w-3.5 h-3.5" />
            {t("shell.runAsAdmin")}
          </button>
        )}
        {frameless && (
          <div className="flex items-center ms-2 ps-2 border-s border-line gap-0.5">
            <IconButton label={t("shell.minimize")} onClick={() => windowAction("minimize")}>
              <Minus className="w-4 h-4" />
            </IconButton>
            <IconButton label={t("shell.maximize")} onClick={() => windowAction("toggleMaximize")}>
              <Square className="w-3.5 h-3.5" />
            </IconButton>
            <IconButton label={t("shell.quit")} danger onClick={onQuit}>
              <X className="w-4 h-4" />
            </IconButton>
          </div>
        )}
      </div>
    </div>
  );
}

function IconButton({
  label,
  onClick,
  children,
  disabled,
  danger,
  expanded,
}: {
  label: string;
  onClick: () => void;
  children: React.ReactNode;
  disabled?: boolean;
  danger?: boolean;
  /** For a button that opens and closes something. */
  expanded?: boolean;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={label}
      aria-label={label}
      aria-expanded={expanded}
      className={`h-8 w-8 inline-flex items-center justify-center rounded-lg text-muted transition-colors disabled:opacity-50 ${
        danger ? "hover:bg-danger/12 hover:text-danger" : "hover:bg-raised hover:text-fg"
      }`}
    >
      {children}
    </button>
  );
}

function Sidebar({
  open,
  tab,
  onNavigate,
  updates,
}: {
  open: boolean;
  tab: Tab;
  onNavigate: (t: Tab) => void;
  updates: number;
}) {
  const current = areaOf(tab);
  const item = (area: Area) => (
    <AreaButton
      key={area.id}
      area={area}
      active={area === current}
      compact={!open}
      badge={area.id === "updates" ? updates : 0}
      onClick={() => onNavigate(area.pages[0])}
    />
  );
  return (
    <nav
      aria-label={t("shell.sections")}
      className={`flex flex-col justify-between border-e border-line flex-shrink-0 p-2.5 ${
        open ? "w-max min-w-[208px] max-w-[264px]" : "w-[62px]"
      }`}
    >
      <div className="space-y-0.5">{AREAS.slice(0, -1).map(item)}</div>
      {item(AREAS[AREAS.length - 1])}
    </nav>
  );
}

function AreaButton({
  area,
  active,
  compact,
  badge,
  onClick,
}: {
  area: Area;
  active: boolean;
  compact: boolean;
  badge: number;
  onClick: () => void;
}) {
  const label = t(area.label);
  const Icon = area.icon;
  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      title={compact ? label : undefined}
      // Collapsed, the button is only an icon; and a bare number beside the
      // label says nothing about what it counts.
      aria-label={badge > 0 ? tn("shell.areaCount", badge, { label }) : compact ? label : undefined}
      className={`relative w-full flex items-center gap-3 h-10 rounded-lg text-sm transition-colors ${
        compact ? "justify-center" : "px-3"
      } ${active ? "bg-raised text-fg font-medium" : "text-muted hover:text-fg hover:bg-raised/60"}`}
    >
      <Icon aria-hidden className={`w-[18px] h-[18px] ${active ? "text-accent" : ""}`} strokeWidth={1.75} />
      {!compact && <span className="truncate">{label}</span>}
      {badge > 0 && (
        <span
          aria-hidden
          className={`tabular-nums text-xs text-accent font-semibold ${
            compact ? "absolute top-1 end-1.5" : "ms-auto"
          }`}
        >
          {badge}
        </span>
      )}
    </button>
  );
}

/** The pages of the area one is in, when there is more than one. */
function AreaPages({
  tab,
  onNavigate,
  counts,
  windows,
}: {
  tab: Tab;
  onNavigate: (t: Tab) => void;
  counts: Partial<Record<Tab, number>>;
  windows: boolean;
}) {
  const area = areaOf(tab);
  if (area.pages.length === 1) return null;
  return (
    <nav
      aria-label={t(area.label)}
      className="flex-shrink-0 border-b border-line"
    >
      <div className="mx-auto max-w-[1040px] px-8 flex flex-wrap gap-x-6">
        {area.pages.filter((id) => windows || !WINDOWS_ONLY.includes(id)).map((id) => {
          const active = id === tab;
          const label = t(PAGE_LABELS[id]);
          const count = counts[id] ?? 0;
          return (
            <button
              key={id}
              type="button"
              onClick={() => onNavigate(id)}
              aria-current={active ? "page" : undefined}
              aria-label={count > 0 ? tn("shell.areaCount", count, { label }) : undefined}
              className={`h-11 -mb-px border-b-2 text-sm transition-colors ${
                active
                  ? "border-accent text-fg font-medium"
                  : "border-transparent text-muted hover:text-fg"
              }`}
            >
              {label}
              {count > 0 && (
                <span aria-hidden className="ms-1.5 text-xs text-accent font-semibold tabular-nums">
                  {count}
                </span>
              )}
            </button>
          );
        })}
      </div>
    </nav>
  );
}

/**
 * A page that stays mounted once it has been opened. When another one is
 * shown it is hidden, and made inert so its controls leave the tab order.
 */
function Page({ active, children }: { active: boolean; children: React.ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  return (
    <PageActiveContext value={active}>
      <div
        ref={ref}
        hidden={!active}
        className="absolute inset-0 overflow-y-auto"
        style={{ display: active ? "block" : "none" }}
      >
        <div className="mx-auto max-w-[1040px] px-8 py-7 space-y-5">
          <Suspense fallback={null}>
            {children}
            <FocusHeading page={ref} active={active} />
          </Suspense>
        </div>
      </div>
    </PageActiveContext>
  );
}

/** Set by the first navigation: until then the app was opened, not a page. */
let navigated = false;

/**
 * Opening a page moves the focus to its heading, so that a screen reader says
 * where one is and Tab continues in the page. It sits inside the suspense
 * boundary, so that it only runs once the page itself is there.
 */
function FocusHeading({
  page,
  active,
}: {
  page: React.RefObject<HTMLDivElement | null>;
  active: boolean;
}) {
  useEffect(() => {
    if (active && navigated) {
      page.current?.querySelector<HTMLElement>("h1")?.focus({ preventScroll: true });
    }
  }, [active, page]);
  return null;
}
