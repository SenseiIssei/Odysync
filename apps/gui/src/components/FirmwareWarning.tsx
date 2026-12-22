import { t } from "../i18n";

/** What to know before a run that includes firmware, wherever it is started. */
export function FirmwareWarning() {
  return <>{t("firmware.warning")}</>;
}
