import { Coffee } from "lucide-react";
import * as api from "../api";
import { useStore } from "../store-context";
import { Button, Card, Facts } from "../components/ui";
import { t } from "../i18n";
import { Logo } from "../components/Logo";

/** What the app does, without naming a version: that would be wrong by the next one. */
const FEATURES = [
  "about.does.publishers",
  "about.does.signature",
  "about.does.drivers",
  "about.does.mac",
  "about.does.honest",
  "about.does.cleanup",
  "about.does.runtimes",
  "about.does.automatic",
] as const;

const PRINCIPLES = [
  ["about.rule.downgrade", "about.rule.downgradeText"],
  ["about.rule.guess", "about.rule.guessText"],
  ["about.rule.reinstall", "about.rule.reinstallText"],
  ["about.rule.name", "about.rule.nameText"],
] as const;

export default function About() {
  const { sysInfo } = useStore();
  const info = sysInfo.data;

  return (
    <>
      <section className="rounded-xl border border-line bg-surface p-8 flex flex-col items-center text-center">
        <Logo className="w-16 h-16" />
        <h1 tabIndex={-1} className="text-2xl font-semibold tracking-tight mt-4">Odysync</h1>
        <p className="text-muted mt-1">{t("about.tagline")}</p>
        <p className="text-sm text-faint mt-1">{t("about.version", { version: info?.version ?? "…" })}</p>
      </section>

      <div className="grid gap-4 md:grid-cols-2">
        <Card title={t("about.does")}>
          <ul className="space-y-2 text-sm text-muted">
            {FEATURES.map((line) => (
              <li key={line} className="flex gap-2.5">
                <span aria-hidden className="mt-2 w-1.5 h-1.5 rounded-full bg-accent flex-shrink-0" />
                {t(line)}
              </li>
            ))}
          </ul>
        </Card>
        <Card title={t("about.rules")}>
          <ul className="space-y-3">
            {PRINCIPLES.map(([title, text]) => (
              <li key={title}>
                <div className="text-sm font-medium">{t(title)}</div>
                <div className="text-sm text-muted">{t(text)}</div>
              </li>
            ))}
          </ul>
        </Card>
      </div>

      <Card title={t("about.free")}>
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <p className="text-sm text-muted">
            {t("about.freeText")}
          </p>
          <div className="flex flex-wrap gap-2">
            <Button icon={<Coffee aria-hidden className="w-4 h-4" />} onClick={() => void api.openPaypal()}>
              {t("about.paypal")}
            </Button>
            <Button onClick={() => void api.openKofi()}>
              {t("about.kofi")}
            </Button>
          </div>
        </div>
      </Card>

      {info && (
        <Card title={t("about.this")}>
          <Facts
            items={[
              [t("nav.system"), info.os],
              ["Odysync", info.version],
              [t("about.runningAs"), t(info.elevated ? "about.admin" : "about.user")],
              [t("about.source"), "github.com/SenseiIssei/Odysync"],
            ]}
          />
        </Card>
      )}
    </>
  );
}
