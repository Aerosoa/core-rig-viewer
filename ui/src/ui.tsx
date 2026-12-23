// The small set of controls every screen is built from.
import { useEffect, useLayoutEffect, useRef, useState, type ButtonHTMLAttributes, type KeyboardEvent, type ReactNode } from "react";
import { Icon, type IconName } from "./icons";
import type { Severity } from "./types";

export const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");

export type Tone = "accent" | "green" | "orange" | "red" | "gray";
export const COLOR: Record<Tone, string> = { accent: "var(--accent)", green: "var(--green)", orange: "var(--orange)", red: "var(--red)", gray: "var(--label3)" };
export const INK: Record<Tone, string> = { accent: "text-accent-ink", green: "text-green-ink", orange: "text-orange-ink", red: "text-red-ink", gray: "text-label2" };
export const tint = (t: Tone, percent = 15) => `color-mix(in srgb, ${COLOR[t]} ${percent}%, transparent)`;

export const SEVERITY: Record<Severity, { icon: IconName; tone: Tone }> = {
  critical: { icon: "critical", tone: "red" },
  warning: { icon: "warning", tone: "orange" },
  optimization: { icon: "optimization", tone: "accent" },
  upgrade: { icon: "upgrade", tone: "green" },
};

/** Orange from `warn`, red from `bad`, otherwise the accent. */
export const toneFor = (v: number, warn: number, bad: number): Tone => (v >= bad ? "red" : v >= warn ? "orange" : "accent");

export function Button({
  kind = "plain",
  icon,
  small,
  className,
  children,
  ...rest
}: { kind?: "plain" | "accent" | "quiet"; icon?: IconName; small?: boolean } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      {...rest}
      className={cx(
        "inline-flex shrink-0 items-center justify-center gap-1.5 rounded-[7px] font-medium whitespace-nowrap transition-[background-color,filter,opacity] duration-150 disabled:pointer-events-none disabled:opacity-45",
        small ? "h-6 px-2.5 text-xs" : "h-7 px-3 text-sm",
        kind === "plain" && "bg-control shadow-control hover:bg-control-hover active:brightness-95",
        kind === "accent" && "bg-solid text-white hover:brightness-110 active:brightness-95",
        kind === "quiet" && "text-accent-ink hover:bg-fill active:bg-fill2",
        className,
      )}
    >
      {icon && <Icon name={icon} size={small ? 13 : 15} className="-ml-0.5" />}
      {children}
    </button>
  );
}

export function IconButton({ icon, label, size = 16, on, className, ...rest }: { icon: IconName; label: string; size?: number; on?: boolean } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      {...rest}
      className={cx("grid size-7 shrink-0 place-items-center rounded-[7px] text-label2 transition-colors duration-150 hover:bg-fill hover:text-label active:bg-fill2 disabled:pointer-events-none disabled:opacity-35", on && "bg-fill text-label", className)}
    >
      <Icon name={icon} size={size} />
    </button>
  );
}

export interface Option<T extends string> {
  value: T;
  label: string;
  icon?: IconName;
}
export function Segmented<T extends string>({ value, options, onChange, label, iconOnly }: { value: T; options: Option<T>[]; onChange(v: T): void; label: string; iconOnly?: boolean }) {
  const i = Math.max(0, options.findIndex((o) => o.value === value));
  const move = (e: KeyboardEvent<HTMLDivElement>) => {
    const d = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const n = (i + d + options.length) % options.length;
    onChange(options[n].value);
    e.currentTarget.querySelectorAll("button")[n].focus();
  };
  return (
    <div role="radiogroup" aria-label={label} onKeyDown={move} className="relative inline-grid h-7 shrink-0 auto-cols-fr grid-flow-col rounded-[8px] bg-fill p-[2px]">
      <span
        aria-hidden="true"
        className="absolute inset-y-[2px] left-[2px] rounded-[6px] bg-thumb shadow-thumb transition-transform duration-500 ease-spring"
        style={{ width: `calc((100% - 4px) / ${options.length})`, transform: `translateX(${i * 100}%)` }}
      />
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={o.value === value}
          aria-label={iconOnly ? o.label : undefined}
          title={iconOnly ? o.label : undefined}
          tabIndex={o.value === value ? 0 : -1}
          onClick={() => onChange(o.value)}
          className={cx("relative flex items-center justify-center gap-1.5 rounded-[6px] text-xs font-medium whitespace-nowrap transition-colors", iconOnly ? "w-7" : "px-3", o.value === value ? "text-label" : "text-label2 hover:text-label")}
        >
          {o.icon && <Icon name={o.icon} size={14} />}
          {!iconOnly && o.label}
        </button>
      ))}
    </div>
  );
}

export function Switch({ on, onChange, label }: { on: boolean; onChange(v: boolean): void; label: string }) {
  return (
    <button type="button" role="switch" aria-checked={on} aria-label={label} onClick={() => onChange(!on)} className={cx("relative h-[22px] w-[38px] shrink-0 rounded-full transition-colors duration-200", on ? "bg-solid" : "bg-fill2")}>
      <span className={cx("absolute top-[2px] left-[2px] size-[18px] rounded-full bg-white shadow-thumb transition-transform duration-500 ease-spring", on && "translate-x-4")} />
    </button>
  );
}

/** Opens and closes to the real height of what is inside. */
export const Fold = ({ open, children }: { open: boolean; children: ReactNode }) => (
  <div className="fold" data-open={open}>
    <div>{children}</div>
  </div>
);

export const Card = ({ className, children }: { className?: string; children: ReactNode }) => <div className={cx("rounded-[12px] bg-card shadow-card", className)}>{children}</div>;

export function Badge({ tone, icon, children }: { tone: Tone; icon?: IconName; children: ReactNode }) {
  return (
    <span className={cx("inline-flex h-5 shrink-0 items-center gap-1 rounded-full px-2 text-2xs font-medium whitespace-nowrap", INK[tone])} style={{ background: tint(tone) }}>
      {icon && <Icon name={icon} size={12} />}
      {children}
    </span>
  );
}

export function SeverityIcon({ severity, size = 28 }: { severity: Severity; size?: number }) {
  const { icon, tone } = SEVERITY[severity];
  return (
    <span className={cx("grid shrink-0 place-items-center rounded-[8px]", INK[tone])} style={{ width: size, height: size, background: tint(tone) }}>
      <Icon name={icon} size={size * 0.62} />
    </span>
  );
}

/** A share of a whole. The empty part is a lighter tint of the same color. */
export function Meter({ value, tone = "accent", label, thick = 6 }: { value: number; tone?: Tone; label: string; thick?: number }) {
  const v = Math.min(100, Math.max(0, value));
  return (
    <div role="meter" aria-label={label} aria-valuenow={Math.round(v)} aria-valuemin={0} aria-valuemax={100} className="meter w-full overflow-hidden rounded-full" style={{ height: thick, background: tint(tone, 18) }}>
      <div className="h-full rounded-full transition-[width,background-color] duration-700 ease-out" style={{ width: `${v}%`, background: COLOR[tone] }} />
    </div>
  );
}

/** A ring that fills clockwise. The empty part is a lighter tint of the same color. */
export function Ring({ value, size, stroke, tone, label, children }: { value: number; size: number; stroke: number; tone: Tone; label: string; children: ReactNode }) {
  const r = (size - stroke) / 2;
  const c = 2 * Math.PI * r;
  const v = Math.min(100, Math.max(0, value));
  const line = { cx: size / 2, cy: size / 2, r, fill: "none", strokeWidth: stroke, stroke: COLOR[tone] };
  return (
    <div role="meter" aria-label={label} aria-valuenow={Math.round(v)} aria-valuemin={0} aria-valuemax={100} className="relative grid shrink-0 place-items-center" style={{ width: size, height: size }}>
      <svg width={size} height={size} className="absolute inset-0 -rotate-90" aria-hidden="true">
        <circle {...line} strokeOpacity={0.17} />
        <circle {...line} strokeLinecap="round" strokeDasharray={c} strokeOpacity={v > 0 ? 1 : 0} strokeDashoffset={c * (1 - v / 100)} className="transition-[stroke-dashoffset,stroke] duration-1000 ease-out" />
      </svg>
      <div className="relative text-center">{children}</div>
    </div>
  );
}

const still = matchMedia("(prefers-reduced-motion: reduce)");

/** Counts to a new number instead of jumping to it. */
export function useCount(to: number, ms = 900): number {
  const [v, set] = useState(to);
  const from = useRef(to);
  useEffect(() => {
    const a = from.current;
    if (a === to || still.matches) {
      from.current = to;
      set(to);
      return;
    }
    const t0 = performance.now();
    let id = 0;
    const step = (t: number) => {
      const p = Math.min(1, (t - t0) / ms);
      from.current = a + (to - a) * (1 - (1 - p) ** 3);
      set(from.current);
      if (p < 1) id = requestAnimationFrame(step);
    };
    id = requestAnimationFrame(step);
    return () => cancelAnimationFrame(id);
  }, [to, ms]);
  return Math.round(v);
}

export const SPAN = 60;

/** The next round number that leaves a little room above the data. */
export function ceiling(v: number): number {
  const p = 10 ** Math.floor(Math.log10(Math.max(v, 1)));
  return [1, 2, 5, 10].map((m) => m * p).find((x) => x >= v * 1.05) ?? 10 * p;
}

/** The last minute of one or two readings, newest on the right. Hover reads any moment. */
export function Spark({ series, max, height, format, label }: { series: { data: number[]; color: string; name: string }[]; max: number; height: number; format(v: number): string; label: string }) {
  const [back, setBack] = useState<number | null>(null);
  const x = (i: number, n: number) => 100 - ((n - 1 - i) * 100) / (SPAN - 1);
  const y = (v: number) => 98 - (Math.min(v, max) / max) * 94;
  const n = series[0]?.data.length ?? 0;
  const at = back === null || back > n - 1 ? null : back;
  return (
    <div
      role="img"
      aria-label={label}
      className="relative w-full"
      style={{ height }}
      onPointerMove={(e) => {
        const b = e.currentTarget.getBoundingClientRect();
        setBack(Math.round((1 - (e.clientX - b.left) / b.width) * (SPAN - 1)));
      }}
      onPointerLeave={() => setBack(null)}
    >
      <svg viewBox="0 0 100 100" preserveAspectRatio="none" className="absolute inset-0 size-full overflow-visible" aria-hidden="true">
        {n > 1 &&
          series.map((s) => {
            const line = s.data.map((v, i) => `${i ? "L" : "M"}${x(i, n).toFixed(2)} ${y(v).toFixed(2)}`).join("");
            return (
              <g key={s.name}>
                <path d={`${line}L100 100L${x(0, n).toFixed(2)} 100Z`} fill={s.color} fillOpacity={0.1} />
                <path d={line} fill="none" stroke={s.color} strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" vectorEffect="non-scaling-stroke" />
              </g>
            );
          })}
      </svg>
      {at !== null && (
        <>
          <span className="absolute inset-y-0 w-px bg-label3/50" style={{ left: `${x(n - 1 - at, n)}%` }} />
          {series.map((s) => (
            <span key={s.name} className="absolute size-2 -translate-1/2 rounded-full ring-2 ring-card" style={{ left: `${x(n - 1 - at, n)}%`, top: `${y(s.data[n - 1 - at])}%`, background: s.color }} />
          ))}
          <div className="pop pointer-events-none absolute bottom-full z-10 mb-1.5 rounded-[8px] px-2.5 py-1.5 text-xs whitespace-nowrap" style={{ left: `${Math.min(82, Math.max(18, x(n - 1 - at, n)))}%`, transform: "translateX(-50%)" }}>
            {series.map((s) => (
              <div key={s.name} className="flex items-center gap-1.5">
                {series.length > 1 && <span className="h-[2px] w-2.5 rounded-full" style={{ background: s.color }} />}
                <b className="num font-semibold">{format(s.data[n - 1 - at])}</b>
                {series.length > 1 && <span className="text-label2">{s.name}</span>}
              </div>
            ))}
            <div className="num text-label2">{at === 0 ? "Now" : `${at} s ago`}</div>
          </div>
        </>
      )}
    </div>
  );
}

/** A native dialog: it keeps the focus inside, closes with Esc and blocks what is behind it. */
export function Modal({ kind, label, onClose, children }: { kind: "sheet" | "side" | "palette"; label: string; onClose(): void; children: (close: (then?: () => void) => void) => ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  const closing = useRef(false);
  useLayoutEffect(() => {
    ref.current?.showModal();
    ref.current?.querySelector<HTMLElement>("[data-focus]")?.focus();
  }, []);
  const close = (then?: () => void) => {
    if (closing.current) return;
    closing.current = true;
    ref.current?.close();
    then?.();
    setTimeout(onClose, 300); // after the closing motion
  };
  return (
    <dialog
      ref={ref}
      data-kind={kind}
      aria-label={label}
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <div className="drag" />
      <div className="no-drag h-full">{children(close)}</div>
    </dialog>
  );
}
