import { useMemo, useState } from "react";
import { Power, RefreshCw } from "lucide-react";
import * as api from "../api";
import { useOnDemand, useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  EmptyState,
  ErrorBar,
  PageHeader,
  SearchInput,
  Switch,
} from "../components/ui";
import { errorText } from "../format";
import { t, tn } from "../i18n";

export default function Startup() {
  const { startup, sysInfo } = useStore();
  useOnDemand(startup);
  const [toggling, setToggling] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [error, setError] = useState<string | null>(null);

  const programs = startup.data;
  const elevated = sysInfo.data?.elevated ?? false;
  const platform = sysInfo.data?.platform ?? "windows";

  const filtered = useMemo(() => {
    const needle = search.trim().toLowerCase();
    if (!needle) return programs;
    return programs.filter(
      (p) =>
        (p.label ?? p.name).toLowerCase().includes(needle) ||
        p.command.toLowerCase().includes(needle),
    );
  }, [programs, search]);

  const enabledCount = programs.filter((p) => p.enabled).length;
  const rowKey = (name: string, location: string) => `${location}\u0000${name}`;

  const toggle = async (name: string, location: string, enable: boolean) => {
    const k = rowKey(name, location);
    setToggling(k);
    setError(null);
    try {
      await api.toggleStartupProgram(name, location, enable);
      await startup.reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setToggling(null);
    }
  };

  return (
    <>
      <PageHeader
        title={t("nav.startup")}
        subtitle={
          programs.length > 0
            ? tn("startup.counts", programs.length, { on: enabledCount })
            : t("startup.subtitle")
        }
        actions={
          <Button
            onClick={() => void startup.refresh()}
            busy={startup.loading}
            icon={<RefreshCw className="w-4 h-4" />}
          >
            {t("action.refresh")}
          </Button>
        }
      />

      {error && <ErrorBar message={error} />}
      {startup.error && <ErrorBar message={startup.error} />}

      <Card padded={false}>
        {programs.length > 0 && (
          <div className="px-5 py-3 border-b border-line">
            <SearchInput
              value={search}
              onChange={setSearch}
              placeholder={t("startup.filter")}
            />
          </div>
        )}

        {filtered.length === 0 ? (
          <EmptyState
            icon={<Power />}
            title={
              startup.loading && startup.loadedAt === null
                ? t("startup.loading")
                : programs.length === 0
                  ? startup.error
                    ? t("startup.unreadable")
                    : t("startup.none")
                  : t("filter.none")
            }
          />
        ) : (
          <ul className="divide-y divide-line">
            {filtered.map((p) => {
              const k = rowKey(p.name, p.location);
              const machineWide = p.location.toUpperCase().startsWith("HKLM");
              const blocked = platform === "windows" && machineWide && !elevated;
              return (
                <li key={k} className="flex items-center gap-4 px-5 py-3">
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className={`text-sm font-medium truncate ${p.enabled ? "text-fg" : "text-muted"}`}>
                        {p.label ?? p.name}
                      </span>
                      {machineWide && <Badge>{t("startup.allUsers")}</Badge>}
                    </div>
                    <div
                      className="text-xs text-faint mt-0.5 truncate font-mono selectable"
                      title={p.command}
                    >
                      {p.command}
                    </div>
                  </div>
                  <span
                    title={blocked ? t("startup.blocked") : undefined}
                  >
                    <Switch
                      label={t(p.enabled ? "startup.disable" : "startup.enable", {
                        name: p.label ?? p.name,
                      })}
                      checked={p.enabled}
                      disabled={toggling !== null || blocked}
                      onChange={(v) => void toggle(p.name, p.location, v)}
                    />
                  </span>
                </li>
              );
            })}
          </ul>
        )}
      </Card>
    </>
  );
}
