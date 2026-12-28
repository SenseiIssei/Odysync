import { useState } from "react";
import { ExternalLink, MonitorCog, RefreshCw } from "lucide-react";
import * as api from "../api";
import { Button, Card, EmptyState, ErrorBar, InfoBar, PageHeader, ResourceView } from "../components/ui";
import { errorText, formatDay } from "../format";
import { t, tn, type Key } from "../i18n";
import { said } from "../i18n/backend";
import { useOnDemand, useStore } from "../store-context";
import type { HardwareItem, HardwareKind } from "../types";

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
  const report = parts.data;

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
              <Kind key={kind} label={t(label)} items={items} onPage={(i) => void openPage(i)} />
            )
          );
        })}
      </ResourceView>
    </>
  );
}

type OnPage = (item: HardwareItem) => void;

function Kind({ label, items, onPage }: { label: string; items: HardwareItem[]; onPage: OnPage }) {
  // Nothing to do or decide there, and often the longest part of the list.
  const system = items.filter((i) => i.update.way === "system");
  const own = items.filter((i) => i.update.way !== "system");
  return (
    <Card title={label} padded={false}>
      {own.length > 0 && <Items items={own} onPage={onPage} />}
      {system.length > 0 && (
        <details className="border-t border-line">
          <summary className="cursor-pointer px-5 py-3 text-sm text-muted">
            {tn("parts.system", system.length)}
          </summary>
          <Items items={system} onPage={onPage} />
        </details>
      )}
    </Card>
  );
}

function Items({ items, onPage }: { items: HardwareItem[]; onPage: OnPage }) {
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
