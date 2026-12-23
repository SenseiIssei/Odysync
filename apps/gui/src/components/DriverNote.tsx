import { formatList } from "../format";
import { hardwareGroupOf } from "../hardware-backends";
import { t } from "../i18n";
import type { UpdateDto } from "../types";

/** The sources that save the current driver first and install nothing without that. */
const SAVES_FIRST = new Set(["windows-drivers", "nvidia-gpu"]);

/** What can be taken back of the chosen updates, said before they are started. */
export function DriverNote({ selected, className = "" }: { selected: UpdateDto[]; className?: string }) {
  const hardware = selected.filter((u) => hardwareGroupOf(u.backend) !== null);
  if (hardware.length === 0) return null;
  // Firmware has a sentence of its own.
  const others = hardware.filter(
    (u) => !SAVES_FIRST.has(u.backend) && hardwareGroupOf(u.backend) !== "firmware",
  );
  return (
    <div className={`text-sm text-muted space-y-1 ${className}`}>
      {hardware.some((u) => SAVES_FIRST.has(u.backend)) && <p>{t("driverBackup.first")}</p>}
      {others.length > 0 && (
        <p>{t("driverBackup.notCovered", { names: formatList(others.map((u) => u.name)) })}</p>
      )}
      <p>{t("firmware.noWayBack")}</p>
    </div>
  );
}
