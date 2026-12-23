import { useEffect, useRef, useState } from "react";
import { Icon } from "./icons";
import { askOpen, copyText, dismiss, plural, restore, scan, setDock, setPanel, SEVERITIES, SEVERITY_NAME, store, useActive, useStore } from "./store";
import type { Check, Dock, Finding, Severity } from "./types";
import { Badge, Button, COLOR, cx, Fold, IconButton, Segmented, SEVERITY, SeverityIcon, tint } from "./ui";

export const LEVEL = { high: "High impact", medium: "Medium impact", low: "Low impact" } as const;

/** The first tool a finding leads to that exists on this PC. */
export function useActions(ids: string[]) {
  const all = useStore((s) => s.info?.actions);
  return ids.flatMap((id) => all?.find((a) => a.id === id) ?? []);
}

export function NowAndGoal({ f, className = "bg-inset" }: { f: Finding; className?: string }) {
  return (
    <dl className={cx("grid grid-cols-[1fr_auto_1fr] items-center gap-2.5 rounded-[9px] px-3 py-2.5 text-xs", className)}>
      <div className="min-w-0">
        <dt className="text-2xs text-label2">Now</dt>
        <dd className="num text font-semibold break-words">{f.detected}</dd>
      </div>
      <Icon name="arrow" size={14} className="text-label3" />
      <div className="min-w-0">
        <dt className="text-2xs text-label2">Recommended</dt>
        <dd className="num text font-semibold break-words">{f.target}</dd>
      </div>
    </dl>
  );
}

function FindingCard({ f, first }: { f: Finding; first: boolean }) {
  const [mine, setOpen] = useState<boolean | null>(null);
  const open = mine ?? first;
  const spot = useStore((s) => (s.spot?.finding === f.id ? s.spot.at : 0));
  const tools = useActions(f.actions);
  const ref = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!spot) return;
    setOpen(true);
    const t = setTimeout(() => ref.current?.scrollIntoView({ block: "nearest", behavior: "smooth" }), 380); // once it has its full height
    return () => clearTimeout(t);
  }, [spot]);
  return (
    <article ref={ref} className="scroll-my-3 rounded-[12px] bg-card shadow-card">
      <button type="button" key={spot} aria-expanded={open} onClick={() => setOpen(!open)} className={cx("flex w-full items-start gap-2.5 rounded-[12px] p-3 text-left", spot > 0 && "a-flash")}>
        <SeverityIcon severity={f.severity} />
        <span className="min-w-0 flex-1">
          <span className="sr-only">{SEVERITY_NAME[f.severity]}: </span>
          <span className="block leading-snug font-semibold">{f.title}</span>
          <span className={cx("num mt-0.5 line-clamp-2 text-xs text-label2", open && "hidden")}>
            {f.detected} <Icon name="arrow" size={10} className="mx-0.5 inline" /> {f.target}
          </span>
        </span>
        <Icon name="down" size={12} className={cx("mt-1 text-label3 transition-transform duration-300", open && "rotate-180")} />
      </button>
      <Fold open={open}>
        <div className="space-y-2.5 px-3 pb-3">
          <NowAndGoal f={f} />
          <p className="text text-xs leading-relaxed text-label2">{f.why}</p>
          <div className="text-xs leading-relaxed">
            <span className="mb-1 flex items-center gap-2">
              <Badge tone={SEVERITY[f.severity].tone}>{LEVEL[f.level]}</Badge>
              {f.points > 0 && <span className="num text-2xs text-label2">{plural(f.points, "point")} of Rig Health</span>}
            </span>
            <p className="text">{f.impact}</p>
          </div>
          <div className="flex flex-wrap gap-1.5 pt-0.5">
            <Button small kind="accent" icon="book" onClick={() => store.set({ guide: f })}>How to Fix</Button>
            {tools.map((a) => (
              <Button key={a.id} small icon="external" onClick={() => askOpen(a.id, f)}>{a.label}</Button>
            ))}
            {f.command && <Button small icon="terminal" onClick={() => void copyText(f.command!, "a read-only PowerShell command")}>Copy Command</Button>}
            <Button small kind="quiet" onClick={() => dismiss(f)}>Dismiss</Button>
          </div>
        </div>
      </Fold>
    </article>
  );
}

function CheckList({ title, icon, tone, items }: { title: string; icon: "okay" | "help"; tone: "green" | "gray"; items: Check[] }) {
  const [open, setOpen] = useState(false);
  if (!items.length) return null;
  return (
    <div className="rounded-[12px] bg-card shadow-card">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex w-full items-center gap-2.5 rounded-[12px] p-3 text-left">
        <Icon name={icon} color={COLOR[tone]} />
        <span className="flex-1 font-medium">{title}</span>
        <span className="num text-xs text-label2">{items.length}</span>
        <Icon name="down" size={12} className={cx("text-label3 transition-transform duration-300", open && "rotate-180")} />
      </button>
      <Fold open={open}>
        <ul className="px-3 pb-2">
          {items.map((c) => (
            <li key={c.id} className="border-t border-hair py-2">
              <span className="block text-xs font-medium">{c.title}</span>
              <span className="text block text-xs text-label2">{c.detail}</span>
            </li>
          ))}
        </ul>
      </Fold>
    </div>
  );
}

export function Panel({ dock, forced }: { dock: Dock; forced: boolean }) {
  const found = useActive();
  const all = useStore((s) => s.analysis);
  const dismissed = useStore((s) => s.dismissed);
  const done = useStore((s) => s.finished !== null);
  const [only, setOnly] = useState<Severity | null>(null);
  const away = all.findings.filter((f) => dismissed.includes(f.id));
  const shown = only ? found.filter((f) => f.severity === only) : found;
  const side = dock === "right";

  return (
    <aside aria-label="Diagnostics and improvements" className={cx("@container flex min-h-0 flex-col", side ? "h-full w-[348px] pt-[52px]" : "h-[312px] max-h-[46vh]")}>
      <div className={cx("shrink-0 px-4 pt-3.5 pb-3", !side && "relative flex flex-wrap items-center gap-x-5 gap-y-2 pb-2.5 @xl:flex-nowrap")}>
        <div className="flex items-center gap-1.5">
          <div className="min-w-0 flex-1">
            <h2 className="text-[15px] leading-tight font-semibold">Diagnostics</h2>
            <p className="num text-xs text-label2">{done ? `${plural(found.length, "improvement")}, ${all.passed.length} checks passed` : "Checking your PC"}</p>
          </div>
          {side && <Controls dock={dock} forced={forced} />}
        </div>
        <div role="group" aria-label="Show only one kind" className={cx("grid grid-cols-4 gap-1.5", side ? "mt-3" : "order-last w-full @xl:order-none @xl:w-auto @xl:max-w-[430px] @xl:flex-1")}>
          {SEVERITIES.map((s) => {
            const n = found.filter((f) => f.severity === s).length;
            const { icon, tone } = SEVERITY[s];
            const on = only === s;
            return (
              <button key={s} type="button" aria-pressed={on} disabled={!n && !on} onClick={() => setOnly(on ? null : s)} className={cx("rounded-[9px] bg-card py-1.5 text-center shadow-card transition-colors", !n && "opacity-55")} style={on ? { background: tint(tone, 20) } : undefined}>
                <span className="flex items-center justify-center gap-1">
                  <Icon name={icon} size={14} color={n ? COLOR[tone] : "var(--label3)"} />
                  <span className="num text-[15px] leading-5 font-semibold">{n}</span>
                </span>
                <span className="block text-2xs text-label2">{SEVERITY_NAME[s]}</span>
              </button>
            );
          })}
        </div>
        {!side && (
          <div className="ml-auto flex">
            <Controls dock={dock} forced={forced} />
          </div>
        )}
      </div>
      <div className={cx("min-h-0 flex-1 overflow-y-auto px-4 pb-4", side ? "space-y-2.5" : "grid grid-cols-[repeat(auto-fill,minmax(min(310px,100%),1fr))] content-start items-start gap-2.5")}>
        {done && !found.length && (
          <div className="rounded-[12px] bg-card px-4 py-7 text-center shadow-card">
            <Icon name="okay" size={34} color="var(--green)" className="mx-auto" />
            <p className="mt-2 font-semibold">Nothing to fix</p>
            <p className="text-xs text-label2">Every check that could run came back clean.</p>
          </div>
        )}
        {shown.map((f, i) => (
          <FindingCard key={f.id} f={f} first={i === 0 && !only && side && done} />
        ))}
        {done && <CheckList title="Passed checks" icon="okay" tone="green" items={all.passed} />}
        {done && <CheckList title="Could not be checked" icon="help" tone="gray" items={all.unknown} />}
        {away.length > 0 && (
          <div className="rounded-[12px] bg-card p-3 shadow-card">
            <div className="flex items-center gap-2.5">
              <Icon name="hidden" className="text-label2" />
              <span className="flex-1 font-medium">Dismissed</span>
              <Button small kind="quiet" onClick={() => restore()}>Restore all</Button>
            </div>
            <ul className="mt-2">
              {away.map((f) => (
                <li key={f.id} className="flex items-center gap-2 border-t border-hair py-1.5 text-xs">
                  <span className="min-w-0 flex-1 text-label2">{f.title}</span>
                  <IconButton icon="undo" size={14} label={`Restore: ${f.title}`} onClick={() => restore(f.id)} />
                </li>
              ))}
            </ul>
          </div>
        )}
        {done && <p className={cx("px-1 pt-1 text-2xs text-label2", !side && "col-span-full")}>Fixed something? <button type="button" className="font-medium text-accent-ink" onClick={scan}>Re-scan</button> and it disappears from this list.</p>}
      </div>
    </aside>
  );
}

function Controls({ dock, forced }: { dock: Dock; forced: boolean }) {
  return (
    <>
      {!forced && (
        <Segmented
          label="Panel position"
          iconOnly
          value={dock}
          onChange={setDock}
          options={[
            { value: "right", label: "Dock on the right", icon: "panelRight" },
            { value: "bottom", label: "Dock along the bottom", icon: "panelBottom" },
          ]}
        />
      )}
      <IconButton icon="x" label="Hide diagnostics" onClick={() => setPanel(false)} />
    </>
  );
}
