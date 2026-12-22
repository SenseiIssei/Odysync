import { useState } from "react";
import { ListChecks, Plus, Trash2, X } from "lucide-react";
import * as api from "../api";
import { useOnDemand, useStore } from "../store-context";
import {
  Badge,
  Button,
  Card,
  ConfirmBar,
  EmptyState,
  ErrorBar,
  PageHeader,
} from "../components/ui";
import { errorText } from "../format";
import { t, tn } from "../i18n";

export default function Profiles() {
  const { profiles, config } = useStore();
  useOnDemand(profiles);
  const [showCreate, setShowCreate] = useState(false);
  const [newName, setNewName] = useState("");
  const [newPackages, setNewPackages] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);

  const list = profiles.data;

  const create = async () => {
    const name = newName.trim();
    if (!name) return;
    setBusy(true);
    setError(null);
    try {
      const packages = newPackages
        .split("\n")
        .map((s) => s.trim())
        .filter(Boolean);
      await api.createProfile(name, packages);
      setNewName("");
      setNewPackages("");
      setShowCreate(false);
      await Promise.allSettled([profiles.reload(), config.reload()]);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const remove = async (name: string) => {
    setConfirmDelete(null);
    setBusy(true);
    setError(null);
    try {
      await api.deleteProfile(name);
      await Promise.allSettled([profiles.reload(), config.reload()]);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <PageHeader
        title={t("nav.profiles")}
        subtitle={t("profiles.subtitle")}
        actions={
          <Button
            variant={showCreate ? "ghost" : "primary"}
            aria-expanded={showCreate}
            onClick={() => setShowCreate((v) => !v)}
            icon={showCreate ? <X className="w-4 h-4" /> : <Plus className="w-4 h-4" />}
          >
            {t(showCreate ? "action.cancel" : "profiles.new")}
          </Button>
        }
      />

      {error && <ErrorBar message={error} />}
      {profiles.error && <ErrorBar message={profiles.error} />}

      {showCreate && (
        <Card title={t("profiles.new")}>
          <div className="grid gap-4 sm:grid-cols-[260px_1fr]">
            <div>
              <label htmlFor="pname" className="block text-sm font-medium mb-1.5">
                {t("col.name")}
              </label>
              <input
                id="pname"
                type="text"
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                className="w-full h-9 px-3 rounded-lg border border-control bg-canvas text-sm placeholder:text-faint outline-none focus:border-accent"
                placeholder={t("profiles.example")}
              />
            </div>
            <div>
              <label htmlFor="ppkgs" className="block text-sm font-medium mb-1.5">
                {t("profiles.packages")}
              </label>
              <textarea
                id="ppkgs"
                value={newPackages}
                onChange={(e) => setNewPackages(e.target.value)}
                rows={4}
                dir="ltr" className="w-full px-3 py-2 rounded-lg border border-control bg-canvas text-sm font-mono placeholder:text-faint outline-none focus:border-accent selectable"
                placeholder={"vscode\ngit\nnodejs"}
              />
            </div>
          </div>
          <div className="mt-4">
            <Button variant="primary" onClick={() => void create()} busy={busy} disabled={!newName.trim()}>
              {t("profiles.create")}
            </Button>
          </div>
        </Card>
      )}

      {list.length === 0 && profiles.error !== null ? null : list.length === 0 && !showCreate ? (
        <Card>
          <EmptyState
            icon={<ListChecks />}
            title={
              profiles.loading && profiles.loadedAt === null ? t("profiles.loading") : t("profiles.none")
            }
            hint={t("profiles.noneHint")}
          />
        </Card>
      ) : (
        <div className="grid gap-4 md:grid-cols-2">
          {list.map((p) => (
            <Card
              key={p.name}
              title={p.name}
              description={tn("word.packages", p.packages.length)}
              actions={
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setConfirmDelete(p.name)}
                  disabled={busy || confirmDelete === p.name}
                  aria-label={t("profiles.deleteName", { name: p.name })}
                  icon={<Trash2 className="w-3.5 h-3.5" />}
                >
                  {t("profiles.delete")}
                </Button>
              }
            >
              {confirmDelete === p.name && (
                <ConfirmBar
                  className="mb-4"
                  message={t("profiles.deleteAsk", { name: p.name })}
                  confirmLabel={t("profiles.deleteConfirm")}
                  onConfirm={() => void remove(p.name)}
                  onCancel={() => setConfirmDelete(null)}
                />
              )}
              {p.packages.length === 0 ? (
                <p className="text-sm text-muted">{t("profiles.empty")}</p>
              ) : (
                <div className="flex flex-wrap gap-1.5">
                  {p.packages.map((pkg) => (
                    <Badge key={pkg}>
                      <span className="font-mono">{pkg}</span>
                    </Badge>
                  ))}
                </div>
              )}
            </Card>
          ))}
        </div>
      )}
    </>
  );
}
