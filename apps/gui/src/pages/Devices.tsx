import { useState } from "react";
import { Download, ExternalLink, MonitorCog, RefreshCw } from "lucide-react";
import * as api from "../api";
import { Button, Card, EmptyState, ErrorBar, InfoBar, PageHeader, ResourceView, SuccessBar } from "../components/ui";
import { errorText, formatDay } from "../format";
import { t, tn, type Key } from "../i18n";
import { said } from "../i18n/backend";
import { useOnDemand, useStore } from "../store-context";
import type { HardwareItem, HardwareKind, MakerProgram, MakerSetup } from "../types";

/** In the order they are shown. */
const KINDS: [HardwareKind, Key][] = [
  ["firmware", "parts.firmware"],
  ["mainboard", "parts.mainboard"],
  ["graphics", "hardware.graphics"],
  ["chipset", "parts.chipset"],
  ["network", "parts.network"],
  ["sound", "parts.sound"],
  ["drive", "parts.drive"],
  ["printer", "parts.printer"],
  ["usb", "parts.usb"],
];

/**
 * What is built in and plugged in, with its version and the official way to a
 * newer one. An inventory: whether there is a newer one, it does not say.
 */
export default function Devices() {
  const { parts } = useStore();
  useOnDemand(parts);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<MakerProgram | null>(null);
  const [setup, setSetup] = useState<{ name: string; end: MakerSetup } | null>(null);
  const report = parts.data;

  const install = async (program: MakerProgram) => {
    setError(null);
    setSetup(null);
    setBusy(program);
    try {
      setSetup({ name: program.name, end: await api.installMakerProgram(program.package) });
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  };

  const openPage = async (item: HardwareItem) => {
    setError(null);
    try {
      await api.openHardwarePage(item.id);
    } catch (e) {
      setError(errorText(e));
    }
  };

  return (
    <>
      <PageHeader
        title={t("nav.devices")}
        subtitle={t("parts.subtitle")}
        actions={
          <Button
            onClick={() => void parts.refresh()}
            busy={parts.loading}
            icon={<RefreshCw className="w-4 h-4" />}
          >
            {t("action.refresh")}
          </Button>
        }
      />
      {error && <ErrorBar message={error} />}
      {busy && <InfoBar message={t("parts.setupOpen", { name: busy.name })} />}
      {setup?.end === "cancelled" && <InfoBar message={t("outcome.failed", { name: setup.name })} />}
      {setup && setup.end !== "cancelled" && (
        <SuccessBar message={t("parts.setupDone", { name: setup.name })} />
      )}

      <ResourceView resource={parts} loadingLabel={t("parts.loading")}>
        {report?.notes.map((n) => <InfoBar key={n.en} message={said(n)} />)}
        {report?.items.length === 0 && (
          <Card>
            <EmptyState icon={<MonitorCog />} title={t("parts.none")} />
          </Card>
        )}
        {KINDS.map(([kind, label]) => {
          const items = report?.items.filter((i) => i.kind === kind) ?? [];
          return (
            items.length > 0 && (
              <Kind
                key={kind}
                label={t(label)}
                items={items}
                busy={busy}
                onPage={(i) => void openPage(i)}
                onInstall={(p) => void install(p)}
              />
            )
          );
        })}
      </ResourceView>
    </>
  );
}

interface Actions {
  /** The program whose setup is open. */
  busy: MakerProgram | null;
  onPage: (item: HardwareItem) => void;
  onInstall: (program: MakerProgram) => void;
}

function Kind({ label, items, ...actions }: { label: string; items: HardwareItem[] } & Actions) {
  // Nothing to do or decide there, and often the longest part of the list.
  const isSystem = (i: HardwareItem) => i.update.way === "system" && i.update.programs.length === 0;
  const system = items.filter(isSystem);
  const own = items.filter((i) => !isSystem(i));
  return (
    <Card title={label} padded={false}>
      {own.length > 0 && <Items items={own} {...actions} />}
      {system.length > 0 && (
        <details className="border-t border-line">
          <summary className="cursor-pointer px-5 py-3 text-sm text-muted">
            {tn("parts.system", system.length)}
          </summary>
          <Items items={system} {...actions} />
        </details>
      )}
    </Card>
  );
}

function Items({ items, busy, onPage, onInstall }: { items: HardwareItem[] } & Actions) {
  return (
    <ul className="divide-y divide-line border-t border-line">
      {items.map((i) => (
        <li key={i.id} className="flex flex-wrap items-center gap-x-4 gap-y-2 px-5 py-3">
          <div className="flex-1 min-w-52 text-sm">
            <div className="flex flex-wrap items-baseline gap-x-2">
              <bdi className="font-medium text-fg selectable">{i.name}</bdi>
              {i.count > 1 && <span className="text-muted">{t("parts.count", { n: i.count })}</span>}
              {i.manufacturer && <bdi className="text-faint">{i.manufacturer}</bdi>}
            </div>
            {/* With a time, as a bare day is midnight in London: the day before in America. */}
            {i.version_of !== null && <p className="text-fg tabular-nums selectable"><bdi>{versionLine(i)}</bdi>{i.date && <> · <bdi>{formatDay(`${i.date}T00:00`)}</bdi></>}</p>}
            <p className="text-muted">{said(i.update.said)}</p>
          </div>
          <div className="flex flex-col items-end gap-1">
            {i.update.programs.map((p) => (
              <Button
                key={p.package}
                size="sm"
                variant="ghost"
                icon={<Download className="w-3.5 h-3.5" />}
                busy={busy?.package === p.package}
                disabled={busy !== null}
                onClick={() => onInstall(p)}
              >
                {t("parts.getProgram", { name: p.name })}
              </Button>
            ))}
            {i.update.url !== null && (
              <Button
                size="sm"
                variant="ghost"
                icon={<ExternalLink className="w-3.5 h-3.5" />}
                title={i.update.url}
                aria-label={t("parts.pageName", { name: i.name })}
                onClick={() => onPage(i)}
              >
                {t("parts.page")}
              </Button>
            )}
          </div>
        </li>
      ))}
    </ul>
  );
}

function versionLine({ version, version_of, driver_by }: HardwareItem): string {
  if (version === null) return t(version_of === "firmware" ? "parts.firmwareUnknown" : "parts.driverUnknown");
  if (version_of === "firmware") return t("parts.firmwareVersion", { version });
  return driver_by !== null
    ? t("parts.driverBy", { version, name: driver_by })
    : t("hardware.driver", { version });
}
