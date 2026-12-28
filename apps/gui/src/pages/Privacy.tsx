import { useEffect, useState } from "react";
import { ExternalLink } from "lucide-react";
import * as api from "../api";
import { Changes } from "../components/Changes";
import { Button, Card, ErrorBar, PageHeader, Switch } from "../components/ui";
import { errorText } from "../format";
import { t, type Key } from "../i18n";
import { said } from "../i18n/backend";
import { isPrivacy } from "../removals";
import { useStore } from "../store-context";
import type { PrivacyReport, PrivacySwitch } from "../types";

const TEXTS: Record<PrivacySwitch["id"], { name: Key; hint: Key; who: Key }> = {
  advertising_id: { name: "privacy.advertising", hint: "privacy.advertisingHint", who: "privacy.everyone" },
  tailored_experiences: { name: "privacy.tailored", hint: "privacy.tailoredHint", who: "privacy.onlyYou" },
  diagnostic_data: { name: "privacy.diagnostic", hint: "privacy.diagnosticHint", who: "privacy.everyone" },
};

/** Three settings of Windows, each as it is now and with its way back. */
export default function Privacy() {
  const { changes } = useStore();
  const [report, setReport] = useState<PrivacyReport | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = () => api.privacySwitches().then(setReport, (e: unknown) => setError(errorText(e)));
  useEffect(() => void load(), []);

  const set = async (id: PrivacySwitch["id"], on: boolean) => {
    setBusy(id);
    setError(null);
    try {
      setReport(await api.setPrivacySwitch(id, on));
    } catch (e) {
      setError(errorText(e));
      // What is shown has to be what Windows has, also after a failure.
      await api.privacySwitches().then(setReport, () => undefined);
    }
    await Promise.allSettled([changes.reload()]);
    setBusy(null);
  };

  const open = (id: PrivacySwitch["id"]) => {
    setError(null);
    api.openPrivacySettings(id).catch((e: unknown) => setError(errorText(e)));
  };

  return (
    <>
      <PageHeader title={t("nav.privacy")} subtitle={t("privacy.subtitle")} />
      {error && <ErrorBar message={error} />}
      {report?.supported && (
        <Card padded={false}>
          <ul className="divide-y divide-line">
            {report.switches.map((s) => {
              const text = TEXTS[s.id];
              const name = t(text.name);
              return (
                <li key={s.id} className="flex items-start gap-6 px-5 py-4 text-sm">
                  <div className="flex-1 min-w-0">
                    <h2 className="font-medium text-fg">{name}</h2>
                    <p className="text-muted mt-0.5">{t(text.hint)}</p>
                    <p className="text-xs text-faint mt-0.5">{t(text.who)}</p>
                    {s.why && <p className="text-fg mt-1.5">{said(s.why)}</p>}
                    <Button
                      size="sm"
                      variant="ghost"
                      className="mt-1.5 -ms-3"
                      icon={<ExternalLink className="w-3.5 h-3.5" />}
                      aria-label={t("privacy.openName", { name })}
                      onClick={() => open(s.id)}
                    >
                      {t("privacy.open")}
                    </Button>
                  </div>
                  <span className="flex items-center gap-2.5">
                    <span className="text-muted">{t(s.on ? "privacy.on" : "privacy.off")}</span>
                    <Switch
                      label={name}
                      checked={s.on}
                      disabled={!s.can_switch || busy !== null}
                      onChange={(on) => void set(s.id, on)}
                    />
                  </span>
                </li>
              );
            })}
          </ul>
          <p className="px-5 py-3 border-t border-line text-sm text-muted">{t("privacy.note")}</p>
        </Card>
      )}
      <Changes only={isPrivacy} onUndone={load} />
    </>
  );
}
