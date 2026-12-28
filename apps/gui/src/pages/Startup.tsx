import { useMemo, useState } from "react";
import { Power, RefreshCw } from "lucide-react";
import * as api from "../api";
import { BootTimes } from "../components/BootTimes";
import { Background } from "../components/Background";
import { Changes } from "../components/Changes";
import { isPrivacy, isRemoval } from "../removals";
import { useOnDemand, useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  EmptyState,
  ErrorBar,
  PageHeader,
  SearchInput,
  Segmented,
  Switch,
} from "../components/ui";
import { errorText, formatSeconds, formatSize } from "../format";
import { t, tn } from "../i18n";
import { said } from "../i18n/backend";
import type { StartupProgramDto } from "../types";

const memoryOf = (p: StartupProgramDto) => p.measured?.private_bytes ?? -1;

export default function Startup() {
  const { startup, changes, sysInfo } = useStore();
  useOnDemand(startup);
  const [toggling, setToggling] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<"name" | "memory">("name");
  const [error, setError] = useState<string | null>(null);

  const programs = startup.data;
  const elevated = sysInfo.data?.elevated ?? false;
  const platform = sysInfo.data?.platform ?? "windows";

  const filtered = useMemo(() => {
    const needle = search.trim().toLowerCase();
    const found = programs.filter((p) =>
      [p.label ?? p.name, p.publisher ?? "", p.command].some((x) => x.toLowerCase().includes(needle)),
    );
    // By name is how they arrive.
    return sort === "name" ? found : found.sort((a, b) => memoryOf(b) - memoryOf(a));
  }, [programs, search, sort]);
  const measured = programs.some((p) => p.measured);

  const enabledCount = programs.filter((p) => p.enabled).length;
  const rowKey = (name: string, location: string) => `${location}\u0000${name}`;

  const toggle = async (name: string, location: string, enable: boolean) => {
    const k = rowKey(name, location);
    setToggling(k);
    setError(null);
    try {
      await api.toggleStartupProgram(name, location, enable);
    } catch (e) {
      setError(errorText(e));
    }
    // Also after an error: the entry may be gone.
    await Promise.allSettled([startup.reload(), changes.reload()]);
    setToggling(null);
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
            <div className="flex flex-wrap items-center gap-3">
              <div className="flex-1 min-w-[200px]">
                <SearchInput
                  value={search}
                  onChange={setSearch}
                  placeholder={t("startup.filter")}
                />
              </div>
              {measured && (
                <Segmented
                  label={t("startup.sort")}
                  value={sort}
                  onChange={setSort}
                  options={[
                    { value: "name", label: t("startup.byName") },
                    { value: "memory", label: t("startup.byMemory") },
                  ]}
                />
              )}
            </div>
            {/* Only Windows says what a program took. */}
            {platform === "windows" && (
              <p className="text-sm text-faint mt-2">
                {t(measured ? "startup.costHint" : "startup.costLater")}
              </p>
            )}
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
              const blocked = p.needs_admin && !elevated;
              return (
                <li key={k} className="flex items-center gap-4 px-5 py-3">
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className={`text-sm font-medium truncate ${p.enabled ? "text-fg" : "text-muted"}`}>
                        <bdi>{p.label ?? p.name}</bdi>
                      </span>
                      {p.publisher && (
                        <span className="text-sm text-faint truncate"><bdi>{p.publisher}</bdi></span>
                      )}
                      {p.needs_admin && <Badge>{t("startup.allUsers")}</Badge>}
                    </div>
                    {p.measured && (
                      <div className="text-sm text-muted mt-0.5 tabular-nums">
                        {t("startup.cost", {
                          memory: formatSize(p.measured.private_bytes),
                          read: formatSize(p.measured.read_bytes),
                          cpu: formatSeconds(p.measured.cpu_ms),
                        })}
                      </div>
                    )}
                    {p.caution && <p className="text-sm text-muted mt-0.5">{said(p.caution)}</p>}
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

      <BootTimes />

      <Background />

      <Changes only={(c) => !isRemoval(c) && !isPrivacy(c)} onUndone={startup.reload} />
    </>
  );
}
