import type { ReactNode } from "react";
import { Icon, type IconName } from "./icons";
import { NowAndGoal, LEVEL } from "./Panel";
import { askOpen, copyText, elevate, openNow, scan, store, useActive, useStore } from "./store";
import { Badge, Button, cx, IconButton, Modal, SEVERITY, SeverityIcon } from "./ui";

/** Step-by-step help for one finding, written for the hardware that was found. */
export function Guide() {
  const f = useStore((s) => s.guide);
  const actions = useStore((s) => s.info?.actions);
  const scanning = useStore((s) => s.scanning);
  const fixed = !useActive().some((x) => x.id === f?.id);
  if (!f) return null;
  return (
    <Modal key={f.id} kind="side" label={`How to fix: ${f.title}`} onClose={() => store.set({ guide: null })}>
      {(close) => (
        <div className="flex h-full w-[456px] flex-col bg-bg shadow-pop">
          <header className="flex shrink-0 items-start gap-3 border-b border-hair px-5 py-4">
            <SeverityIcon severity={f.severity} size={34} />
            <div className="min-w-0 flex-1">
              <h2 className="text-[16px] leading-snug font-semibold">{f.title}</h2>
              <p className="mt-0.5 text-xs text-label2">{f.guide.time}</p>
            </div>
            <IconButton icon="x" label="Close" onClick={() => close()} data-focus />
          </header>
          <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
            {fixed && !scanning && (
              <p className="flex items-center gap-2 rounded-[10px] px-3 py-2.5 text-sm font-medium text-green-ink" style={{ background: "color-mix(in srgb, var(--green) 15%, transparent)" }}>
                <Icon name="okay" /> This is fixed now.
              </p>
            )}
            <NowAndGoal f={f} className="bg-card shadow-card" />
            <p className="text leading-relaxed">{f.guide.intro}</p>
            <ol>
              {f.guide.steps.map((s, i) => {
                const a = actions?.find((x) => x.id === s.action);
                const last = i === f.guide.steps.length - 1;
                return (
                  <li key={s.title} className="relative flex gap-3.5 pb-5 last:pb-1">
                    {!last && <span className="absolute top-7 bottom-1 left-[11.5px] w-px bg-hair" />}
                    <span className="num grid size-6 shrink-0 place-items-center rounded-full bg-solid text-xs font-semibold text-white">{i + 1}</span>
                    <div className="min-w-0 flex-1 pt-0.5">
                      <h3 className="leading-snug font-semibold">{s.title}</h3>
                      <p className="text mt-1 leading-relaxed text-label2">{s.body}</p>
                      {a && (
                        <Button small icon="external" className="mt-2" onClick={() => askOpen(a.id, f)}>{a.label}</Button>
                      )}
                    </div>
                  </li>
                );
              })}
            </ol>
            {f.guide.caution && (
              <div className="flex gap-2.5 rounded-[10px] px-3 py-2.5 text-xs leading-relaxed" style={{ background: "color-mix(in srgb, var(--orange) 13%, transparent)" }}>
                <Icon name="warning" size={17} className="mt-px text-orange-ink" />
                <p className="text">{f.guide.caution}</p>
              </div>
            )}
            <div className="flex items-start gap-2 text-xs leading-relaxed">
              <Badge tone={SEVERITY[f.severity].tone}>{LEVEL[f.level]}</Badge>
              <p className="text pt-px text-label2">{f.impact}</p>
            </div>
            {f.command && (
              <div className="rounded-[12px] bg-card p-3 shadow-card">
                <div className="flex items-center gap-2">
                  <Icon name="terminal" className="text-label2" />
                  <span className="flex-1 text-xs font-medium">Check it yourself in PowerShell</span>
                  <Button small onClick={() => void copyText(f.command!, "a read-only PowerShell command")}>Copy Command</Button>
                </div>
                <pre className="text mt-2 rounded-[8px] bg-inset px-2.5 py-2 font-mono text-2xs leading-relaxed whitespace-pre-wrap">{f.command}</pre>
                <p className="mt-1.5 text-2xs text-label2">It only reads. CORE never runs it for you.</p>
              </div>
            )}
          </div>
          <footer className="flex shrink-0 items-center justify-end gap-2 border-t border-hair px-5 py-3">
            <Button onClick={scan} disabled={scanning}>
              <Icon name="refresh" size={15} className={cx("-ml-0.5", scanning && "a-turn")} />
              Re-scan
            </Button>
            <Button kind="accent" onClick={() => close()}>Done</Button>
          </footer>
        </div>
      )}
    </Modal>
  );
}

const sheet = "pop w-[356px] rounded-[16px] px-5 pt-5 pb-4 text-center";

const Head = ({ icon, title, children }: { icon: IconName; title: string; children: ReactNode }) => (
  <>
    <span className="mx-auto grid size-12 place-items-center rounded-[13px] bg-linear-to-b from-[#3d97ff] to-[#0c62cf] text-white">
      <Icon name={icon} size={25} />
    </span>
    <h2 className="mt-3 text-[15px] font-semibold">{title}</h2>
    <p className="mt-1 text-xs leading-relaxed text-label2">{children}</p>
  </>
);

/** Nothing outside CORE opens without this. */
export function ConfirmOpen() {
  const c = useStore((s) => s.confirm);
  if (!c) return null;
  const [path, hint] = c.action.opens.split(". ");
  const steps = path.split(" > ");
  return (
    <Modal key={c.action.id} kind="sheet" label={`Open ${steps.at(-1)}?`} onClose={() => store.set((s) => (s.confirm === c ? { confirm: null } : {}))}>
      {(close) => (
        <div className={sheet}>
          <Head icon="external" title={`Open ${steps.at(-1)}?`}>It opens in its own window, outside CORE. CORE does not change anything there.</Head>
          <ol aria-label="Where it is in Windows" className="mt-3 flex flex-wrap items-center justify-center gap-1 rounded-[9px] bg-fill px-3 py-2 text-xs font-medium">
            {steps.map((s, i) => (
              <li key={s} className="flex items-center gap-1">
                {i > 0 && <Icon name="right" size={10} className="text-label3" />}
                {s}
              </li>
            ))}
          </ol>
          {hint && <p className="mt-2 text-xs text-label2">{hint}.</p>}
          {c.finding && (
            <p className="num mt-2.5 text-xs text-label2">
              Goal: <b className="font-semibold text-label">{c.finding.target}</b>
            </p>
          )}
          <p className="mt-2 font-mono text-2xs break-all text-label3">{c.action.target}</p>
          <div className="mt-4 grid grid-cols-2 gap-2">
            <Button className="h-8" onClick={() => close()}>Cancel</Button>
            <Button className="h-8" kind="accent" data-focus onClick={() => close(() => void openNow(c.action))}>Open</Button>
          </div>
        </div>
      )}
    </Modal>
  );
}

export function Elevate() {
  const open = useStore((s) => s.elevate);
  const reports = useStore((s) => s.reports);
  if (!open) return null;
  const locked = Object.values(reports).flatMap((r) => r.sections.flatMap((s) => s.rows.filter((x) => x.status === "admin").map((x) => `${x.k} (${s.title})`)));
  return (
    <Modal kind="sheet" label="Restart as administrator?" onClose={() => store.set({ elevate: false })}>
      {(close) => (
        <div className={sheet}>
          <Head icon="lock" title="Restart as administrator?">CORE closes and opens again. Windows asks for your permission first. CORE still only reads.</Head>
          {locked.length > 0 ? (
            <div className="mt-3 rounded-[9px] bg-fill px-3 py-2 text-left text-xs">
              <p className="font-medium">This unlocks</p>
              <ul className="mt-1 max-h-28 overflow-y-auto text-label2">
                {locked.map((l) => (
                  <li key={l}>{l}</li>
                ))}
              </ul>
            </div>
          ) : (
            <p className="mt-3 rounded-[9px] bg-fill px-3 py-2 text-left text-xs leading-relaxed">On this PC, CORE can already read everything it knows how to read. Restarting as administrator is not needed right now.</p>
          )}
          <div className="mt-4 grid grid-cols-2 gap-2">
            <Button className="h-8" onClick={() => close()} data-focus={locked.length ? undefined : true}>Cancel</Button>
            <Button className="h-8" kind="accent" onClick={() => close(() => void elevate())} data-focus={locked.length ? true : undefined}>Restart</Button>
          </div>
        </div>
      )}
    </Modal>
  );
}
