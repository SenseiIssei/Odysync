import type { ReactNode } from "react";

export type MarkTone = "success" | "accent" | "warning" | "danger" | "neutral";

const COLOUR: Record<MarkTone, string> = {
  success: "var(--success)",
  accent: "var(--accent)",
  warning: "var(--warning)",
  danger: "var(--danger)",
  neutral: "var(--faint)",
};

const R = 42;
const C = 2 * Math.PI * R;
/** Where the satellite rests, in degrees from three o'clock, as in the logo. */
const REST = -30;
/** The gap in the orbit around the resting satellite. */
const GAP = 44;

/**
 * The orbit from the logo, saying how the machine is doing. At rest it is a
 * still picture; while something runs the satellite travels as far as the work
 * has got, so there is no movement that does not mean something.
 */
export function StateMark({
  tone,
  progress,
  children,
}: {
  tone: MarkTone;
  /** 0 to 1 while something is running, else null. */
  progress: number | null;
  /** An icon or a number for the middle. */
  children: ReactNode;
}) {
  const busy = progress !== null;
  const part = Math.max(0, Math.min(1, progress ?? 0));
  const colour = COLOUR[tone];
  const length = busy ? part * C : C * (1 - GAP / 360);
  const move = "0.6s cubic-bezier(0.2, 0.7, 0.2, 1)";
  return (
    <div aria-hidden className="relative w-[104px] h-[104px] flex-shrink-0" style={{ color: colour }}>
      <svg viewBox="0 0 104 104" className="absolute inset-0">
        {busy && <circle cx={52} cy={52} r={R} fill="none" stroke="var(--line)" strokeWidth={5} />}
        <circle
          cx={52}
          cy={52}
          r={R}
          fill="none"
          stroke="currentColor"
          strokeWidth={5}
          strokeLinecap={length > 0 ? "round" : "butt"}
          strokeDasharray={`${length} ${C}`}
          transform={`rotate(${busy ? REST : REST + GAP / 2} 52 52)`}
          style={busy ? { transition: `stroke-dasharray ${move}` } : undefined}
        />
        <g
          style={{
            transform: `rotate(${REST + (busy ? part * 360 : 0)}deg)`,
            transformOrigin: "52px 52px",
            transition: busy ? `transform ${move}` : undefined,
          }}
        >
          <circle cx={52 + R} cy={52} r={6.5} fill="currentColor" stroke="var(--canvas)" strokeWidth={3} />
        </g>
      </svg>
      <div className="absolute inset-0 flex items-center justify-center text-[30px] font-semibold tabular-nums [&>svg]:w-9 [&>svg]:h-9">
        {children}
      </div>
    </div>
  );
}
