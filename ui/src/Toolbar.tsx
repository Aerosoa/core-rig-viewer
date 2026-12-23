import { useEffect, useRef, useState } from "react";
import { call } from "./bridge";
import { clock } from "./format";
import { Icon, type IconName } from "./icons";
import { copyRig, exportRig, plural, scan, setPanel, setShield, setTheme, SEVERITIES, store, useActive, useStore, walk } from "./store";
import type { Copied, Dock, Format, Theme } from "./types";
import { Button, COLOR, cx, Fold, IconButton, Segmented, SEVERITY, Switch } from "./ui";

const THEMES: { value: Theme; label: string; icon: IconName }[] = [
  { value: "light", label: "Light", icon: "sun" },
  { value: "dark", label: "Dark", icon: "moon" },
  { value: "auto", label: "Auto", icon: "auto" },
];

export function Toolbar({ dock }: { dock: Dock }) {
  const page = useStore((s) => s.page);
  const title = useStore((s) => s.info?.categories.find((c) => c.id === s.page)?.title) ?? "";
  const step = useStore((s) => s.step);
  const trail = useStore((s) => s.trail.length);
  const theme = useStore((s) => s.theme);
  const panel = useStore((s) => s.panel);
  const scanning = useStore((s) => s.scanning);
  const waiting = useStore((s) => s.waiting.length);
  const total = useStore((s) => s.info?.categories.length ?? 0);
  const finished = useStore((s) => s.finished);
  const found = useActive();
  const worst = SEVERITIES.find((x) => found.some((f) => f.severity === x));

  return (
    <header className="bar drag absolute inset-x-0 top-0 z-20 flex h-[52px] items-center gap-2 border-b border-hair pr-4 pl-3">
      <div className="no-drag in-bar hidden @2xl:flex">
        <IconButton icon="right" className="rotate-180" label="Back" disabled={step === 0} onClick={() => walk(-1)} />
        <IconButton icon="right" label="Forward" disabled={step >= trail - 1} onClick={() => walk(1)} />
      </div>
      <h1 key={page} className="a-fade min-w-0 flex-1 truncate pl-1 text-[15px] font-semibold">
        {title}
      </h1>

      <div className="no-drag in-bar flex shrink-0 gap-2">
        <button type="button" onClick={() => store.set({ palette: true })} aria-label="Search everything" title="Search everything (Ctrl+K)" className="flex h-7 items-center gap-1.5 rounded-[7px] bg-fill px-2 text-label2 transition-colors hover:bg-fill2 @4xl:w-44">
          <Icon name="search" size={15} />
          <span className="hidden flex-1 text-left text-sm @4xl:block">Search</span>
          <kbd className="hidden font-sans text-2xs @4xl:block">Ctrl K</kbd>
        </button>

        <Button onClick={scan} disabled={scanning} aria-label="Re-scan" title="Re-scan everything (F5)" className="disabled:opacity-100">
          <Icon name="refresh" size={15} className={cx("-ml-0.5", scanning && "a-turn")} />
          <span className="hidden @2xl:block">Re-scan</span>
        </Button>
        <span className="num hidden min-w-[88px] text-2xs leading-tight text-label2 @3xl:block" role="status">
          {scanning ? `Reading ${total - waiting} of ${total}` : finished ? <>Last scanned<br />{clock(finished)}</> : ""}
        </span>

        <div className="hidden @sm:flex">
          <Segmented label="Theme" iconOnly value={theme} options={THEMES} onChange={setTheme} />
        </div>

        <button
          type="button"
          aria-pressed={panel}
          aria-label={`Diagnostics panel, ${plural(found.length, "item")}`}
          title={panel ? "Hide diagnostics" : "Show diagnostics"}
          onClick={() => setPanel(!panel)}
          className={cx("flex h-7 shrink-0 items-center gap-1.5 rounded-[7px] px-2 text-label2 transition-colors hover:bg-fill2", panel ? "bg-fill text-label" : "")}
        >
          <Icon name={dock === "right" ? "panelRight" : "panelBottom"} size={17} />
          <span className="num flex h-[17px] min-w-[17px] items-center justify-center rounded-full px-1.5 text-2xs font-semibold text-white" style={{ background: worst ? `color-mix(in srgb, ${COLOR[SEVERITY[worst].tone]} 78%, black)` : "var(--green-ink)" }}>
            {found.length}
          </span>
        </button>
        <CopyMenu />
      </div>
    </header>
  );
}

const FORMATS: { id: Format; name: string; hint: string; icon: IconName }[] = [
  { id: "markdown", name: "Full Markdown", hint: "For Discord, Reddit, GitHub or AI chats", icon: "list" },
  { id: "compact", name: "Compact text", hint: "A short summary for a forum or chat", icon: "copy" },
  { id: "json", name: "Complete raw JSON", hint: "Every property that was found", icon: "braces" },
];

function CopyMenu() {
  const open = useStore((s) => s.menu);
  const shield = useStore((s) => s.shield);
  const finished = useStore((s) => s.finished);
  const labels = useStore((s) => s.info?.shield);
  const [counts, setCounts] = useState<Partial<Record<Format, Copied>>>({});
  const [list, setList] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const set = (menu: boolean) => store.set({ menu });

  // The real counts, asked for again when the shield or the scan changes
  useEffect(() => {
    if (!open || !finished) return;
    let stale = false;
    for (const f of FORMATS) void call<Copied>("preview", { format: f.id, category: "", shield }).then((c) => !stale && setCounts((o) => ({ ...o, [f.id]: c })), () => {});
    return () => void (stale = true);
  }, [open, shield, finished]);

  useEffect(() => {
    if (!open) return;
    box.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus({ preventScroll: true });
    const away = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !box.current?.contains(e.target as Node)) set(false);
    };
    addEventListener("pointerdown", away);
    addEventListener("keydown", away);
    return () => {
      removeEventListener("pointerdown", away);
      removeEventListener("keydown", away);
    };
  }, [open]);

  const hidden = counts.json?.hidden ?? [];
  const total = hidden.reduce((a, h) => a + h.count, 0);
  return (
    <div ref={box} className="relative">
      <Button kind="accent" aria-haspopup="menu" aria-expanded={open} disabled={!finished} onClick={() => set(!open)}>
        <Icon name="copy" size={15} className="-ml-0.5" />
        Copy Rig
        <Icon name="down" size={11} className={cx("-mr-0.5 opacity-80 transition-transform duration-300", open && "rotate-180")} />
      </Button>
      {open && (
        <div role="menu" aria-label="Copy your whole rig" className="a-pop pop absolute top-full right-0 z-30 mt-2 w-[348px] max-w-[94vw] origin-top-right rounded-[13px] p-1.5">
          {FORMATS.map((f) => (
            <button key={f.id} type="button" role="menuitem" onClick={() => void copyRig(f.id)} className="group flex w-full items-center gap-3 rounded-[8px] px-2.5 py-2 text-left hover:bg-solid hover:text-white focus-visible:bg-solid focus-visible:text-white focus-visible:outline-none">
              <Icon name={f.icon} className="text-accent group-hover:text-white group-focus-visible:text-white" />
              <span className="min-w-0 flex-1">
                <span className="block font-medium">{f.name}</span>
                <span className="block text-2xs text-label2 group-hover:text-white/85 group-focus-visible:text-white/85">{f.hint}</span>
              </span>
              <span className="num text-2xs text-label2 group-hover:text-white/85 group-focus-visible:text-white/85">{counts[f.id] && plural(counts[f.id]!.fields, f.id === "compact" ? "line" : "field")}</span>
            </button>
          ))}
          <div className="mx-2.5 my-1.5 border-t border-hair" />
          <div className="px-2.5 py-1.5">
            <div className="flex items-center gap-3">
              <Icon name="shield" className={shield ? "text-green" : "text-label3"} />
              <span className="min-w-0 flex-1">
                <span className="block font-medium">Privacy Shield</span>
                <button type="button" onClick={() => setList(!list)} aria-expanded={list} className="flex items-center gap-1 rounded text-2xs text-label2 hover:text-label">
                  {!shield ? "Off. Private values will be included" : counts.json ? `Hides ${plural(total, "private value")}` : "Hides private values"}
                  <Icon name="down" size={10} className={cx("transition-transform duration-300", list && "rotate-180")} />
                </button>
              </span>
              <Switch on={shield} onChange={setShield} label="Privacy Shield" />
            </div>
            <Fold open={list}>
              <ul className="mt-2 rounded-[8px] bg-fill px-2.5 py-1.5 text-xs">
                {shield && hidden.length > 0
                  ? hidden.map((h) => (
                      <li key={h.kind + h.label} className="flex justify-between gap-3 py-0.5">
                        <span>{h.label}</span>
                        <span className="num text-label2">{h.count} hidden</span>
                      </li>
                    ))
                  : labels?.map((l) => (
                      <li key={l} className="flex justify-between gap-3 py-0.5">
                        <span>{l}</span>
                        <span className="text-label2">{shield ? "hidden" : "included"}</span>
                      </li>
                    ))}
              </ul>
            </Fold>
          </div>
          <div className="mx-2.5 my-1.5 border-t border-hair" />
          <div className="flex items-center gap-2 px-2.5 pt-1 pb-1.5">
            <Icon name="save" className="text-label2" />
            <span className="flex-1 font-medium">Export File</span>
            <Button small onClick={() => void exportRig("markdown")} aria-label="Export as Markdown file">.md</Button>
            <Button small onClick={() => void exportRig("json")} aria-label="Export as JSON file">.json</Button>
          </div>
        </div>
      )}
    </div>
  );
}
