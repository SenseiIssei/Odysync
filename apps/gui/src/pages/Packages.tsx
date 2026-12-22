import { useMemo, useState } from "react";
import { Layers, RefreshCw } from "lucide-react";
import { useOnDemand, useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  EmptyState,
  ErrorBar,
  PageHeader,
  SearchInput,
} from "../components/ui";
import { t } from "../i18n";

export default function Packages() {
  const { packages, backends } = useStore();
  useOnDemand(packages);
  const [search, setSearch] = useState("");
  const [source, setSource] = useState("");

  const all = packages.data;
  const sources = useMemo(() => [...new Set(all.map((p) => p.backend))].sort(), [all]);
  const nameOf = (kind: string) => backends.data.find((b) => b.kind === kind)?.name ?? kind;

  const filtered = useMemo(() => {
    const needle = search.trim().toLowerCase();
    return all.filter(
      (p) =>
        (needle === "" ||
          p.name.toLowerCase().includes(needle) ||
          p.id.toLowerCase().includes(needle)) &&
        (source === "" || p.backend === source),
    );
  }, [all, search, source]);

  return (
    <>
      <PageHeader
        title={t("nav.installed")}
        subtitle={t("packages.subtitle")}
        actions={
          <Button
            onClick={() => void packages.refresh()}
            busy={packages.loading}
            icon={<RefreshCw className="w-4 h-4" />}
          >
            {t("action.refresh")}
          </Button>
        }
      />

      {packages.error && <ErrorBar message={packages.error} />}

      <Card padded={false}>
        <div className="flex flex-wrap items-center gap-3 px-5 py-3 border-b border-line">
          <SearchInput value={search} onChange={setSearch} placeholder={t("packages.filter")} />
          <select
            value={source}
            onChange={(e) => setSource(e.target.value)}
            aria-label={t("col.source")}
            className="h-9 px-3 rounded-lg border border-control bg-canvas text-sm outline-none focus:border-accent"
          >
            <option value="">{t("packages.allSources")}</option>
            {sources.map((b) => (
              <option key={b} value={b}>
                {nameOf(b)}
              </option>
            ))}
          </select>
          <span className="text-sm text-faint tabular-nums">
            {t("progress.of", { n: filtered.length, total: all.length })}
          </span>
        </div>

        {filtered.length === 0 ? (
          <EmptyState
            icon={<Layers />}
            title={
              packages.loading && packages.loadedAt === null
                ? t("packages.loading")
                : all.length === 0
                  ? packages.error
                    ? t("packages.unreadable")
                    : t("packages.none")
                  : t("filter.none")
            }
          />
        ) : (
          <table className="w-full text-sm">
            <thead>
              <tr className="text-start text-xs text-faint">
                <th className="py-2.5 ps-5 font-medium">{t("col.name")}</th>
                <th className="py-2.5 font-medium">{t("col.source")}</th>
                <th className="py-2.5 pe-5 font-medium text-end">{t("col.version")}</th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((p, i) => (
                <tr key={`${p.backend}-${p.id}-${i}`} className="border-t border-line">
                  <td className="py-2.5 ps-5 pe-4">
                    <div className="font-medium text-fg"><bdi>{p.name}</bdi></div>
                    {p.id !== p.name && (
                      <div className="text-xs text-faint font-mono selectable">{p.id}</div>
                    )}
                  </td>
                  <td className="py-2.5 pe-4">
                    <Badge>{nameOf(p.backend)}</Badge>
                  </td>
                  <td className="py-2.5 pe-5 text-end">
                    <span className="font-mono text-[13px] text-muted selectable">{p.version}</span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>
    </>
  );
}
