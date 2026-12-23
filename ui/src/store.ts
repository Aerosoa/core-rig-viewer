import { useMemo, useSyncExternalStore } from "react";
import { call, listen, send } from "./bridge";
import type { Action, Analysis, Cat, Copied, Dock, Facts, Finding, Format, Init, Live, Prefs, Report, Severity, Theme } from "./types";

export interface Toast {
  id: number;
  text: string;
  detail?: string;
  bad?: boolean;
}
export interface Confirm {
  action: Action;
  finding?: Finding;
}
export interface State {
  info: Init | null;
  reports: Partial<Record<Cat, Report>>;
  facts: Partial<Facts>;
  analysis: Analysis;
  scanning: boolean;
  waiting: Cat[];
  finished: number | null;
  scanMs: number;
  page: Cat;
  /** Pages visited, for Back and Forward. */
  trail: Cat[];
  step: number;
  raw: boolean;
  theme: Theme;
  dark: boolean;
  dock: Dock;
  panel: boolean;
  shield: boolean;
  dismissed: string[];
  guide: Finding | null;
  confirm: Confirm | null;
  elevate: boolean;
  palette: boolean;
  menu: boolean;
  toast: Toast | null;
  maximized: boolean;
  focused: boolean;
  /** A row or finding to bring into view. */
  spot: { cat?: Cat; row?: string; finding?: string; at: number } | null;
}

export interface History {
  cpu: number[];
  gpu: number[];
  mem: number[];
  rx: number[];
  tx: number[];
}

function make<T extends object>(first: T) {
  let state = first;
  const subs = new Set<() => void>();
  return {
    get: () => state,
    set(p: Partial<T> | ((s: T) => Partial<T>)) {
      state = { ...state, ...(typeof p === "function" ? p(state) : p) };
      subs.forEach((f) => f());
    },
    subscribe(f: () => void) {
      subs.add(f);
      return () => void subs.delete(f);
    },
  };
}

const system = matchMedia("(prefers-color-scheme: dark)");
const firstTheme = window.__first?.theme ?? "auto";
const isDark = (t: Theme) => (t === "auto" ? system.matches : t === "dark");

export const store = make<State>({
  info: null,
  reports: {},
  facts: {},
  analysis: { findings: [], passed: [], unknown: [] },
  scanning: false,
  waiting: [],
  finished: null,
  scanMs: 0,
  page: "overview",
  trail: ["overview"],
  step: 0,
  raw: false,
  theme: firstTheme,
  dark: isDark(firstTheme),
  dock: "right",
  panel: true,
  shield: true,
  dismissed: [],
  guide: null,
  confirm: null,
  elevate: false,
  palette: false,
  menu: false,
  toast: null,
  maximized: false,
  focused: true,
  spot: null,
});

/** Live readings change every second, so they are kept apart from everything else. */
export const live = make<{ now: Live | null; history: History; processes: Live["processes"] }>({
  now: null,
  history: { cpu: [], gpu: [], mem: [], rx: [], tx: [] },
  processes: undefined,
});

export const useStore = <T>(pick: (s: State) => T): T => useSyncExternalStore(store.subscribe, () => pick(store.get()));
export const useLive = <T>(pick: (s: ReturnType<typeof live.get>) => T): T => useSyncExternalStore(live.subscribe, () => pick(live.get()));

// ---- what the Rust side reports ----

const KEEP = 60;
const push = (a: number[], v: number) => [...a.slice(1 - KEEP), v];

listen((e) => {
  switch (e.type) {
    case "part":
      store.set((s) => ({
        reports: { ...s.reports, [e.report.id]: e.report },
        facts: { ...s.facts, [e.report.id]: e.facts },
        waiting: s.waiting.filter((c) => c !== e.report.id),
      }));
      break;
    case "findings":
      store.set({ analysis: e.analysis });
      break;
    case "done": {
      // The scan was already running when this page opened, so parts of it never arrived here
      if (store.get().waiting.length) {
        store.set({ scanning: false });
        return scan();
      }
      const again = store.get().finished !== null;
      const before = activeBefore;
      store.set({ scanning: false, waiting: [], finished: e.finished, scanMs: e.ms });
      if (again) {
        const now = active();
        const fixed = before.filter((id) => !now.some((f) => f.id === id)).length;
        toast(fixed ? `${fixed} ${fixed === 1 ? "issue" : "issues"} fixed` : "Everything is up to date", `Scanned in ${(e.ms / 1000).toFixed(1)} s`);
      }
      break;
    }
    case "live": {
      const { history: h } = live.get();
      const n = e.live;
      const sum = (k: "rx_bps" | "tx_bps") => n.nets.reduce((a, x) => a + x[k], 0);
      live.set((s) => ({
        now: n,
        processes: n.processes ?? s.processes,
        history: {
          cpu: push(h.cpu, n.cpu),
          gpu: push(h.gpu, Math.max(0, ...n.gpus.map((g) => g.util ?? 0))),
          mem: push(h.mem, n.mem_percent),
          rx: push(h.rx, sum("rx_bps")),
          tx: push(h.tx, sum("tx_bps")),
        },
      }));
      break;
    }
    case "window":
      if (store.get().maximized !== e.maximized) store.set({ maximized: e.maximized });
  }
});

// ---- things the person can do ----

let activeBefore: string[] = [];

export function scan() {
  if (store.get().scanning) return;
  activeBefore = active().map((f) => f.id);
  store.set((s) => ({ scanning: true, waiting: s.info?.categories.map((c) => c.id) ?? [] }));
  void call<boolean>("scan");
}

const savePrefs = (set: Partial<Prefs>) => send("prefs", { set });

export function setTheme(theme: Theme) {
  store.set({ theme });
  applyTheme();
  savePrefs({ theme });
}
function applyTheme() {
  const dark = isDark(store.get().theme);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  if (store.get().dark !== dark) store.set({ dark });
  send("dark", { on: dark });
}
system.addEventListener("change", applyTheme);

export function setPanel(panel: boolean) {
  store.set({ panel });
  savePrefs({ panel_open: panel });
}
export function setDock(dock: Dock) {
  store.set({ dock });
  savePrefs({ dock });
}
export function setShield(shield: boolean) {
  store.set({ shield });
  savePrefs({ shield });
}
export function dismiss(f: Finding) {
  const dismissed = [...store.get().dismissed, f.id];
  store.set({ dismissed });
  savePrefs({ dismissed });
}
export function restore(id?: string) {
  const dismissed = id ? store.get().dismissed.filter((d) => d !== id) : [];
  store.set({ dismissed });
  savePrefs({ dismissed });
}

/** Shows a page, and a row on it when one is named. */
export function go(page: Cat, row?: string) {
  store.set((s) => ({
    page,
    raw: s.page === page && !row ? s.raw : false,
    spot: row ? { cat: page, row, at: Date.now() } : null,
    ...(s.page === page ? {} : { trail: [...s.trail.slice(0, s.step + 1), page], step: s.step + 1 }),
  }));
}
export function walk(by: -1 | 1) {
  store.set((s) => {
    const page = s.trail[s.step + by];
    return page ? { page, step: s.step + by, raw: false, spot: null } : {};
  });
}
export function showFinding(id: string) {
  if (!store.get().panel) setPanel(true);
  store.set({ spot: { finding: id, at: Date.now() } });
}

let toastId = 0;
export function toast(text: string, detail?: string, bad?: boolean) {
  const id = ++toastId;
  store.set({ toast: { id, text, detail, bad } });
  setTimeout(() => {
    if (store.get().toast?.id === id) store.set({ toast: null });
  }, bad ? 7000 : 4500);
}
const failed = (e: unknown) => toast(e instanceof Error ? e.message : String(e), undefined, true);

export const plural = (n: number, one: string, many = one + "s") => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;
const hiddenText = (c: Copied) => {
  const n = c.hidden?.reduce((a, h) => a + h.count, 0) ?? 0;
  return n ? `${plural(n, "private value")} hidden by Privacy Shield` : undefined;
};
const NAMES: Record<Format, string> = { markdown: "Markdown", compact: "plain text", json: "JSON", raw: "raw data" };

export async function copyRig(format: Format, category = "") {
  store.set({ menu: false });
  try {
    const { shield } = store.get();
    const c = await call<Copied>("copy", { format, category, shield });
    toast(`Copied ${plural(c.fields, format === "compact" ? "line" : "field")} as ${NAMES[format]}`, hiddenText(c) ?? (shield ? undefined : "Privacy Shield is off. Private values are included."));
  } catch (e) {
    failed(e);
  }
}
export async function exportRig(format: "markdown" | "json") {
  store.set({ menu: false });
  try {
    const c = await call<Copied | null>("save", { format, shield: store.get().shield });
    if (c) toast(`Saved ${c.name}`, [plural(c.fields, "field"), hiddenText(c)].filter(Boolean).join(", "));
  } catch (e) {
    failed(e);
  }
}
export async function copyText(text: string, what: string) {
  try {
    await call("text", { text });
    toast(`Copied ${what}`);
  } catch (e) {
    failed(e);
  }
}

export function askOpen(id: string, finding?: Finding) {
  const action = store.get().info?.actions.find((a) => a.id === id);
  if (action) store.set({ confirm: { action, finding } });
}
export async function openNow(a: Action) {
  store.set({ confirm: null });
  try {
    await call("open", { action: a.id });
    toast(`Opening ${a.opens.split(" > ").pop()?.split(".")[0]}`, "Come back and press Re-scan when you are done.");
  } catch (e) {
    failed(e);
  }
}
export async function elevate() {
  store.set({ elevate: false });
  try {
    if (!(await call<boolean>("elevate"))) toast("CORE stays as it is", "Windows permission was not given.");
  } catch (e) {
    failed(e);
  }
}

// ---- values computed from the state ----

export const active = (s: State = store.get()) => s.analysis.findings.filter((f) => !s.dismissed.includes(f.id));
export function useActive(): Finding[] {
  const analysis = useStore((s) => s.analysis);
  const dismissed = useStore((s) => s.dismissed);
  return useMemo(() => analysis.findings.filter((f) => !dismissed.includes(f.id)), [analysis, dismissed]);
}
/** The same sum as `Analysis::score` in src/rules/mod.rs. */
export const score = (f: Finding[]) => Math.max(0, 100 - f.reduce((a, x) => a + x.points, 0));
export const grade = (n: number) => (n >= 90 ? "Excellent" : n >= 75 ? "Good" : n >= 55 ? "Fair" : "Needs attention");
export const SEVERITIES: Severity[] = ["critical", "warning", "optimization", "upgrade"];
export const SEVERITY_NAME: Record<Severity, string> = { critical: "Critical", warning: "Warning", optimization: "Optimization", upgrade: "Upgrade" };

export async function start() {
  applyTheme();
  const info = await call<Init>("init");
  const p = info.prefs;
  store.set({ info, theme: p.theme, dock: p.dock, panel: p.panel_open, shield: p.shield, dismissed: p.dismissed });
  applyTheme();
  document.documentElement.dataset.frosted = String(info.frosted);
  send("watch", { on: !document.hidden });
  document.addEventListener("visibilitychange", () => send("watch", { on: !document.hidden }));
  addEventListener("focus", () => store.set({ focused: true }));
  addEventListener("blur", () => store.set({ focused: false }));
  scan();
}
