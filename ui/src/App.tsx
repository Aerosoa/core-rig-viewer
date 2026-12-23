import { Component, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { send } from "./bridge";
import { pageText } from "./describe";
import { Details } from "./Details";
import { Icon, type IconName } from "./icons";
import { Overview } from "./Overview";
import { Palette } from "./Palette";
import { Panel } from "./Panel";
import { Raw } from "./Raw";
import { ConfirmOpen, Elevate, Guide } from "./Sheets";
import { Sidebar } from "./Sidebar";
import { scan, store, useActive, useStore, walk } from "./store";
import { Toolbar } from "./Toolbar";
import { Button, Card, cx, Segmented, SeverityIcon } from "./ui";
import { Visual } from "./visuals";

/** The panel needs room beside the page. Without it, it moves to the bottom. */
const WIDE = 1090;

function useWide() {
  const [wide, set] = useState(innerWidth >= WIDE);
  useEffect(() => {
    const f = () => set(innerWidth >= WIDE);
    addEventListener("resize", f);
    return () => removeEventListener("resize", f);
  }, []);
  return wide;
}

let zoom = 1;
function keys(e: KeyboardEvent) {
  const k = e.key.toLowerCase();
  const ctrl = e.ctrlKey || e.metaKey;
  const act = (f: () => void) => {
    e.preventDefault();
    f();
  };
  const scale = (z: number) => {
    zoom = Math.min(2, Math.max(0.7, z));
    send("zoom", { factor: zoom });
  };
  if (ctrl && (k === "k" || k === "f")) act(() => store.set({ palette: true, menu: false }));
  else if (k === "f5" || (ctrl && k === "r")) act(scan);
  else if (ctrl && (k === "=" || k === "+")) act(() => scale(zoom + 0.1));
  else if (ctrl && k === "-") act(() => scale(zoom - 0.1));
  else if (ctrl && k === "0") act(() => scale(1));
  else if (e.altKey && k === "arrowleft") act(() => walk(-1));
  else if (e.altKey && k === "arrowright") act(() => walk(1));
}
const mouse = (e: MouseEvent) => {
  if (e.button === 3 || e.button === 4) {
    e.preventDefault();
    walk(e.button === 3 ? -1 : 1);
  }
};

/** A fault in one part must not take the window down with it. */
class Safe extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };
  static getDerivedStateFromError = (error: Error) => ({ error });
  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div className="p-6">
        <Card className="p-4">
          <p className="font-semibold">CORE could not draw this part</p>
          <p className="text mt-1 mb-3 text-xs break-words text-label2">{error.message}</p>
          <Button onClick={() => this.setState({ error: null })}>Try again</Button>
        </Card>
      </div>
    );
  }
}

function Page() {
  const page = useStore((s) => s.page);
  const title = useStore((s) => s.info?.categories.find((c) => c.id === s.page)?.title);
  const report = useStore((s) => s.reports[s.page]);
  const facts = useStore((s) => s.facts);
  const raw = useStore((s) => s.raw);
  const found = useActive().filter((f) => f.category === page);
  return (
    <div key={page} className="a-page @container mx-auto w-full max-w-[980px] px-6 pt-5 pb-10">
      <div className="mb-5 flex flex-wrap items-center gap-x-3.5 gap-y-3">
        <span className="grid size-11 shrink-0 place-items-center rounded-[12px] bg-linear-to-b from-[#3d97ff] to-[#0c62cf] text-white shadow-control">
          <Icon name={page as IconName} size={25} />
        </span>
        <div className="min-w-0 flex-1 basis-40">
          <h2 className="text-[22px] leading-7 font-bold tracking-[-0.016em]">{title}</h2>
          <p className="num truncate text-label2" title={pageText(page, facts)}>{pageText(page, facts) || " "}</p>
        </div>
        <Segmented
          label="View"
          value={raw ? "raw" : "details"}
          onChange={(v) => store.set({ raw: v === "raw" })}
          options={[
            { value: "details", label: "Details", icon: "list" },
            { value: "raw", label: "Raw data", icon: "braces" },
          ]}
        />
      </div>
      {raw ? (
        <Raw cat={page} />
      ) : !report ? (
        <div className="space-y-3" aria-label="Reading">
          {[96, 220, 160].map((h) => (
            <div key={h} className="a-wait rounded-[12px] bg-card shadow-card" style={{ height: h }} />
          ))}
        </div>
      ) : (
        <>
          {found.length > 0 && page !== "overview" && (
            <Card className="mb-3 py-0.5">
              {found.map((f, i) => (
                <button key={f.id} type="button" onClick={() => store.set({ guide: f })} className={cx("mx-1.5 flex w-[calc(100%-12px)] items-center gap-3 rounded-[8px] px-2 py-2 text-left transition-colors hover:bg-fill", i > 0 && "mt-px")}>
                  <SeverityIcon severity={f.severity} size={26} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate font-medium">{f.title}</span>
                  </span>
                  <span className="shrink-0 text-xs font-medium text-accent-ink">How to Fix</span>
                  <Icon name="right" size={11} className="text-label3" />
                </button>
              ))}
            </Card>
          )}
          {page === "overview" ? <Overview /> : <Visual cat={page} />}
          <div className="mt-6">
            {report.error ? (
              <Card className="p-4">
                <p className="font-semibold">This part could not be read</p>
                <p className="text mt-1 text-xs text-label2">{report.error}</p>
              </Card>
            ) : (
              <Details report={report} />
            )}
          </div>
          <p className="num mt-6 text-center text-2xs text-label2">Read from this PC in {report.ms} ms. Click any value to copy it.</p>
        </>
      )}
    </div>
  );
}

function ToastView() {
  const t = useStore((s) => s.toast);
  const ref = useRef<HTMLDivElement>(null);
  // Shown again for every message, so it sits above an open sheet
  useLayoutEffect(() => {
    ref.current?.hidePopover();
    if (t) ref.current?.showPopover();
  }, [t]);
  return (
    <div ref={ref} popover="manual" role="status" className="inset-auto bottom-6 left-1/2 -translate-x-1/2 overflow-visible bg-transparent text-label">
      {t && (
        <div key={t.id} className="a-rise pop flex max-w-[460px] items-center gap-3 rounded-[14px] py-2.5 pr-5 pl-3.5">
          <Icon name={t.bad ? "warning" : "okay"} size={22} color={t.bad ? "var(--orange)" : "var(--green)"} />
          <div className="min-w-0">
            <p className="num font-semibold">{t.text}</p>
            {t.detail && <p className="num text-xs text-label2">{t.detail}</p>}
          </div>
        </div>
      )}
    </div>
  );
}

export function App() {
  const ready = useStore((s) => s.info !== null);
  const wide = useWide();
  const dock = useStore((s) => s.dock);
  const panel = useStore((s) => s.panel);
  const page = useStore((s) => s.page);
  const main = useRef<HTMLElement>(null);
  const at = wide ? dock : "bottom";
  const side = at === "right";

  useEffect(() => {
    addEventListener("keydown", keys);
    addEventListener("mouseup", mouse);
    return () => {
      removeEventListener("keydown", keys);
      removeEventListener("mouseup", mouse);
    };
  }, []);
  // Braces matter: scrollTo returns a promise in newer engines, which React would take for a cleanup
  useLayoutEffect(() => {
    if (main.current) main.current.scrollTop = 0;
  }, [page]);
  // The window stays hidden until there is something to see
  useEffect(() => {
    if (!ready) return;
    let sent = false;
    const show = () => {
      if (!sent) send("shown");
      sent = true;
    };
    requestAnimationFrame(() => requestAnimationFrame(show));
    setTimeout(show, 150); // a hidden window may get no frames
  }, [ready]);

  return (
    <div className="relative flex h-full">
      <Sidebar />
      <div className="@container relative flex min-w-0 flex-1 flex-col bg-bg">
        <Toolbar dock={at} />
        <div className="flex min-h-0 flex-1">
          <main ref={main} className="under-bar min-w-0 flex-1 overflow-y-auto pt-[52px] outline-none" tabIndex={-1}>
            {ready && <Safe key={page}><Page /></Safe>}
          </main>
          {side && (
            <div className={cx("shrink-0 overflow-hidden transition-[width] duration-450 ease-out", panel ? "w-[348px] border-l border-hair" : "invisible w-0")} style={{ transitionProperty: "width, visibility" }}>
              <Safe><Panel dock={at} forced={!wide} /></Safe>
            </div>
          )}
        </div>
        {!side && (
          <div className="fold shrink-0 border-t border-hair" data-open={panel}>
            <div>
              <Safe><Panel dock={at} forced={!wide} /></Safe>
            </div>
          </div>
        )}
      </div>
      <Guide />
      <ConfirmOpen />
      <Elevate />
      <Palette />
      <ToastView />
    </div>
  );
}
