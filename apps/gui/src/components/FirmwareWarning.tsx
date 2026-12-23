import { joinSentences } from "../format";
import { t } from "../i18n";

/** What to know before a run that includes firmware, wherever it is started. */
export function FirmwareWarning() {
  return <>{joinSentences([t("firmware.warning"), t("firmware.noWayBack")])}</>;
}
