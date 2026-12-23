import { BatteryMedium, Cpu, HardDrive, HeartPulse, MemoryStick, Monitor, RefreshCw } from "lucide-react";
import type { ReactNode } from "react";
import { useOnDemand, useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  EmptyState,
  Meter,
  PageHeader,
  ResourceView,
} from "../components/ui";
import { DiskHistory } from "../components/DiskHistory";
import { formatCelsius, formatDay, formatPercent, formatSize, joinSentences } from "../format";
import { t, tn, type Key } from "../i18n";
import { said, saidOr } from "../i18n/backend";
import type { HealthReportDto, HealthState } from "../types";

const STATE_LABEL: Record<HealthState, { text: Key; tone: "success" | "warning" | "danger" | "neutral" }> = {
  good: { text: "health.good", tone: "success" },
  warning: { text: "health.warning", tone: "warning" },
  bad: { text: "health.bad", tone: "danger" },
  unknown: { text: "health.unknown", tone: "neutral" },
};

export default function Hardware() {
  const { hardware, health } = useStore();
  useOnDemand(hardware);
  const info = hardware.data;

  return (
    <>
      <PageHeader
        title={t("nav.health")}
        subtitle={t("health.subtitle")}
        actions={
          <Button
            onClick={() => {
              void hardware.refresh();
              void health.refresh();
            }}
            busy={hardware.loading || health.loading}
            icon={<RefreshCw className="w-4 h-4" />}
          >
            {t("action.checkAgain")}
          </Button>
        }
      />

      <ResourceView resource={health} loadingLabel={t("health.loading")}>
        {health.data && <HealthCard report={health.data} />}
      </ResourceView>

      <ResourceView resource={hardware} loadingLabel={t("hardware.loading")}>
        {info ? (
          <>
            <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
              <Fact icon={<Monitor />} label={t("nav.system")} value={info.os} hint={info.machine ?? undefined} />
              <Fact icon={<Cpu />} label={t("hardware.cpu")} value={info.cpu} hint={tn("hardware.threads", info.cpu_threads)} />
              <Fact
                icon={<MemoryStick />}
                label={t("hardware.memory")}
                value={info.memory_bytes > 0 ? formatSize(info.memory_bytes) : t("word.unknown")}
              />
            </div>

            {info.gpus.length > 0 && (
              <Card title={t("hardware.graphics")} padded={false}>
                <ul className="divide-y divide-line border-t border-line">
                  {info.gpus.map((g, i) => (
                    <li key={`${g.name}-${i}`} className="flex items-center gap-4 px-5 py-3">
                      <div className="flex-1 min-w-0">
                        <div className="text-sm font-medium text-fg truncate">{g.name}</div>
                        <div className="text-sm text-muted truncate">{g.vendor}</div>
                      </div>
                      {g.driver_version && (
                        <span className="text-sm text-muted font-mono selectable">
                          {t("hardware.driver", { version: g.driver_version })}
                        </span>
                      )}
                    </li>
                  ))}
                </ul>
              </Card>
            )}

            {info.disks.length > 0 && (
              <Card title={t("hardware.storage")} padded={false}>
                <ul className="divide-y divide-line border-t border-line">
                  {info.disks.map((d) => {
                    const used = d.size_bytes > 0 ? 1 - d.free_bytes / d.size_bytes : 0;
                    return (
                      <li key={d.mount} className="px-5 py-3.5">
                        <div className="flex items-center gap-3 mb-2">
                          <HardDrive className="w-4 h-4 text-faint" />
                          <span className="text-sm font-medium">
                            {d.mount}
                            {d.label && <span className="text-muted font-normal"> · {d.label}</span>}
                          </span>
                          <span className="text-xs text-faint">{d.filesystem}</span>
                          <span className="ms-auto text-sm text-muted tabular-nums">
                            {t("hardware.free", {
                              free: formatSize(d.free_bytes),
                              size: formatSize(d.size_bytes),
                            })}
                          </span>
                        </div>
                        <Meter label={t("hardware.used", { disk: d.mount })} value={used} tone={used > 0.9 ? "danger" : used > 0.8 ? "warning" : "accent"} />
                      </li>
                    );
                  })}
                </ul>
              </Card>
            )}
          </>
        ) : (
          <Card>
            <EmptyState icon={<Cpu />} title={t("hardware.none")} />
          </Card>
        )}
      </ResourceView>
    </>
  );
}

function Fact({
  icon,
  label,
  value,
  hint,
}: {
  icon: ReactNode;
  label: string;
  value: string;
  hint?: string;
}) {
  return (
    <div className="rounded-xl border border-line bg-surface p-5">
      <div className="flex items-center gap-2 text-sm text-muted [&>svg]:w-4 [&>svg]:h-4">
        {icon}
        {label}
      </div>
      <div className="mt-2 text-[15px] font-semibold text-fg leading-snug selectable">{value}</div>
      {hint && <div className="text-sm text-muted mt-0.5 selectable">{hint}</div>}
    </div>
  );
}

function HealthCard({ report }: { report: HealthReportDto }) {
  return (
    <Card
      title={
        <span className="flex items-center gap-2">
          <HeartPulse className="w-4 h-4 text-muted" /> {t("health.title")}
        </span>
      }
      description={t("health.hint")}
      padded={false}
    >
      <ul className="divide-y divide-line border-t border-line">
        {report.disks.map((d, i) => {
          const state = STATE_LABEL[d.state];
          const facts = [
            d.kind,
            d.size_bytes > 0 ? formatSize(d.size_bytes) : null,
            d.temperature_c !== null ? formatCelsius(d.temperature_c) : null,
            d.power_on_hours !== null ? tn("health.hours", d.power_on_hours) : null,
          ].filter(Boolean);
          return (
            <li key={`${d.name}-${i}`} className="px-5 py-3.5">
              <div className="flex items-center gap-3">
                <HardDrive className="w-4 h-4 text-faint flex-shrink-0" />
                <div className="min-w-0 flex-1">
                  <div className="text-sm font-medium text-fg truncate"><bdi>{d.name}</bdi></div>
                  <div className="text-sm text-muted truncate">{facts.join(" · ")}</div>
                </div>
                <Badge tone={state.tone}>{t(state.text)}</Badge>
              </div>
              {d.wear_percent !== null && (
                <div className="mt-2.5 ps-7">
                  <div className="flex justify-between text-xs text-muted mb-1">
                    <span>{t("health.wear")}</span>
                    <span className="tabular-nums">{formatPercent(d.wear_percent / 100)}</span>
                  </div>
                  <Meter
                    label={`${t("health.wear")}, ${d.name}`}
                    value={d.wear_percent / 100}
                    tone={d.wear_percent >= 80 ? "danger" : d.wear_percent >= 50 ? "warning" : "success"}
                  />
                </div>
              )}
              {d.state !== "good" && <p className="text-sm text-muted mt-1.5 ps-7"><bdi>{saidOr(d.said, d.summary)}</bdi></p>}
              {d.worse && (
                <p className="text-sm text-warning mt-1 ps-7">
                  {joinSentences([said(d.worse.said), t("health.since", { date: formatDay(d.worse.since) })])}
                </p>
              )}
              <DiskHistory disk={d} />
            </li>
          );
        })}
        {report.battery && (
          <li className="px-5 py-3.5">
            <div className="flex items-center gap-3">
              <BatteryMedium className="w-4 h-4 text-faint flex-shrink-0" />
              <div className="min-w-0 flex-1">
                <div className="text-sm font-medium text-fg">{t("health.battery")}</div>
                <div className="text-sm text-muted">
                  {saidOr(report.battery.said, report.battery.summary)}
                  {report.battery.cycle_count !== null && ` · ${tn("health.cycles", report.battery.cycle_count)}`}
                </div>
              </div>
              <Badge tone={STATE_LABEL[report.battery.state].tone}>
                {t(STATE_LABEL[report.battery.state].text)}
              </Badge>
            </div>
            {report.battery.capacity_percent !== null && (
              <div className="mt-2.5 ps-7">
                <Meter
                  label={t("health.capacity")}
                  value={report.battery.capacity_percent / 100}
                  tone={
                    report.battery.capacity_percent >= 80
                      ? "success"
                      : report.battery.capacity_percent >= 60
                        ? "warning"
                        : "danger"
                  }
                />
              </div>
            )}
          </li>
        )}
        {report.disks.length === 0 && !report.battery && (
          <li className="px-5 py-4 text-sm text-muted">{t("health.none")}</li>
        )}
      </ul>
      {report.notes.length > 0 && (
        <div className="px-5 py-3 border-t border-line text-sm text-muted space-y-1">
          {(report.notes_said?.map(said) ?? report.notes).map((n) => (
            <p key={n}>{n}</p>
          ))}
        </div>
      )}
    </Card>
  );
}
