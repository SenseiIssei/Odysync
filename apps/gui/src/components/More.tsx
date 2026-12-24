import { useEffect, useRef } from "react";
import { t } from "../i18n";
import { Button } from "./ui";

/** Draws more once it comes into view; a button where that cannot be seen. */
export function More({ onMore }: { onMore: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!ref.current || typeof IntersectionObserver === "undefined") return;
    const seen = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) onMore();
    });
    seen.observe(ref.current);
    return () => seen.disconnect();
  }, [onMore]);
  return (
    <div ref={ref} className="px-5 py-3 border-t border-line">
      <Button size="sm" variant="ghost" onClick={onMore}>
        {t("files.more")}
      </Button>
    </div>
  );
}
