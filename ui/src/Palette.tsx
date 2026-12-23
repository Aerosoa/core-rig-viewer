import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { match } from "./format";
import { Icon, type IconName } from "./icons";
import { askOpen, copyRig, exportRig, go, live, plural, scan, setDock, setPanel, setShield, setTheme, showFinding, SEVERITY_NAME, store, useStore, type State } from "./store";
import type { Theme } from "./types";
import { COLOR, cx, Modal, SEVERITY, type Tone } from "./ui";

interface Item {
  id: string;
  group: string;
  icon: IconName;
  tone?: Tone;
  title: string;
  sub?: string;
  value?: string;
  /** Extra words that should find it. */
  words?: string;
  run(): void;
}

function index(s: State): Item[] {
  const items: Item[] = [];
  const title = (id: string) => s.info?.categories.find((c) => c.id === id)?.title ?? "";
  for (const c of s.info?.categories ?? []) items.push({ id: `page:${c.id}`, group: "Pages", icon: c.id, title: c.title, run: () => go(c.id) });
  for (const f of s.analysis.findings) {
    const { icon, tone } = SEVERITY[f.severity];
    const gone = s.dismissed.includes(f.id);
    items.push({ id: `find:${f.id}`, group: "Warnings and improvements", icon, tone: gone ? "gray" : tone, title: f.title, sub: gone ? "Dismissed" : `${SEVERITY_NAME[f.severity]}: ${f.detected}`, words: `${f.target} ${title(f.category)} warning issue problem`, run: () => (gone ? store.set({ guide: f }) : showFinding(f.id)) });
  }
  const now = live.get().now?.rows ?? {};
  for (const r of Object.values(s.reports))
    r.sections.forEach((sec, i) => {
      if (sec.rows.length > 1) items.push({ id: `sec:${r.id}:${i}`, group: "Hardware and settings", icon: r.id, title: sec.title, sub: sec.sub ? `${title(r.id)}, ${sec.sub}` : title(r.id), run: () => go(r.id, `${i}/`) });
      for (const x of sec.rows) {
        const v = (x.live && now[x.live]) || x.v;
        items.push({ id: `row:${r.id}:${i}:${x.k}`, group: "Hardware and settings", icon: r.id, title: x.k, sub: `${title(r.id)}, ${sec.title}`, value: v ?? (x.status === "admin" ? "Admin needed" : "Not exposed"), words: sec.sub, run: () => go(r.id, `${i}/${x.k}`) });
      }
    });
  const core = (id: string, icon: IconName, t: string, run: () => void, words = "") => items.push({ id: `core:${id}`, group: "CORE", icon, title: t, words, run });
  core("scan", "refresh", "Re-scan everything", scan, "refresh reload update");
  core("md", "copy", "Copy Rig as full Markdown", () => void copyRig("markdown"), "discord reddit github clipboard");
  core("txt", "copy", "Copy Rig as compact text", () => void copyRig("compact"), "forum chat clipboard summary");
  core("json", "copy", "Copy Rig as complete raw JSON", () => void copyRig("json"), "clipboard");
  core("save-md", "save", "Export as .md file", () => void exportRig("markdown"), "save markdown");
  core("save-json", "save", "Export as .json file", () => void exportRig("json"), "save");
  core("shield", "shield", `Turn Privacy Shield ${s.shield ? "off" : "on"}`, () => setShield(!s.shield), "redact hide serial");
  core("panel", "panelRight", `${s.panel ? "Hide" : "Show"} diagnostics`, () => setPanel(!s.panel), "warnings panel");
  core("dock", "panelBottom", `Dock diagnostics ${s.dock === "right" ? "along the bottom" : "on the right"}`, () => setDock(s.dock === "right" ? "bottom" : "right"), "panel position");
  for (const [t, icon] of [["light", "sun"], ["dark", "moon"], ["auto", "auto"]] as [Theme, IconName][]) if (t !== s.theme) core(t, icon, `Use the ${t} theme`, () => setTheme(t), "appearance mode color");
  if (s.info?.admin === false) core("admin", "lock", "Restart as administrator", () => store.set({ elevate: true }), "elevate unlock");
  for (const a of s.info?.actions ?? []) items.push({ id: `open:${a.id}`, group: "Open in Windows", icon: "external", title: a.label, sub: a.opens.split(". ")[0], words: a.target, run: () => askOpen(a.id) });
  return items;
}

const ORDER = ["Pages", "Warnings and improvements", "Hardware and settings", "CORE", "Open in Windows"];

export function Palette() {
  const open = useStore((s) => s.palette);
  return open ? <Box /> : null;
}

function Box() {
  const items = useMemo(() => index(store.get()), []);
  const [q, setQ] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);

  const groups = useMemo(() => {
    const scored = q.trim()
      ? items.map((item) => ({ item, points: match(q, item.title, `${item.sub ?? ""} ${item.value ?? ""} ${item.words ?? ""}`) })).filter((x) => x.points > 0)
      : items.filter((i) => i.group !== "Hardware and settings" && i.group !== "Open in Windows").map((item) => ({ item, points: 1 }));
    const by = ORDER.map((name) => {
      const mine = scored.filter((x) => x.item.group === name).sort((a, b) => b.points - a.points);
      return { name, best: mine[0]?.points ?? 0, items: mine.slice(0, name === "Hardware and settings" ? 40 : 12).map((x) => x.item) };
    }).filter((g) => g.items.length);
    return q.trim() ? by.sort((a, b) => b.best - a.best) : by;
  }, [q, items]);
  const flat = groups.flatMap((g) => g.items);
  const chosen = flat[Math.min(at, flat.length - 1)];

  useEffect(() => {
    list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  }, [chosen]);

  return (
    <Modal kind="palette" label="Search everything" onClose={() => store.set({ palette: false })}>
      {(close) => {
        const keys = (e: KeyboardEvent) => {
          const d = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
          if (d && flat.length) {
            e.preventDefault();
            setAt((Math.min(at, flat.length - 1) + d + flat.length) % flat.length);
          } else if (e.key === "Enter" && chosen) {
            e.preventDefault();
            close(chosen.run);
          }
        };
        return (
          <div className="pop w-[600px] max-w-[92vw] overflow-hidden rounded-[16px]" onKeyDown={keys}>
            <div className="flex items-center gap-3 px-4">
              <Icon name="search" size={20} className="text-label2" />
              <input
                data-focus
                role="combobox"
                aria-expanded="true"
                aria-controls="results"
                aria-activedescendant={chosen && `i-${chosen.id}`}
                aria-label="Search everything"
                placeholder="Search any spec, driver, slot or warning"
                spellCheck={false}
                autoComplete="off"
                value={q}
                onChange={(e) => {
                  setQ(e.target.value);
                  setAt(0);
                }}
                className="h-[52px] min-w-0 flex-1 bg-transparent text-[17px] outline-none placeholder:text-label3"
              />
              {q && <span className="num text-xs text-label2">{plural(flat.length, "result")}</span>}
            </div>
            <div ref={list} id="results" role="listbox" aria-label="Results" className="max-h-[min(420px,56vh)] scroll-py-2 overflow-y-auto border-t border-hair p-2">
              {groups.map((g) => (
                <div key={g.name} role="group" aria-label={g.name}>
                  <div className="px-2.5 pt-2 pb-1 text-2xs font-semibold text-label2">{g.name}</div>
                  {g.items.map((i) => {
                    const on = i === chosen;
                    return (
                      <div key={i.id} id={`i-${i.id}`} role="option" aria-selected={on} onPointerMove={() => !on && setAt(flat.indexOf(i))} onClick={() => close(i.run)} className={cx("flex min-h-[38px] items-center gap-3 rounded-[8px] px-2.5 py-1", on && "bg-solid text-white")}>
                        <Icon name={i.icon} color={on ? undefined : i.tone ? COLOR[i.tone] : "var(--accent)"} />
                        <span className="min-w-0 flex-1">
                          <span className="block truncate">{i.title}</span>
                          {i.sub && <span className={cx("block truncate text-2xs", on ? "text-white/80" : "text-label2")}>{i.sub}</span>}
                        </span>
                        {i.value && <span className={cx("num max-w-[46%] truncate text-xs", on ? "text-white/90" : "text-label2")}>{i.value}</span>}
                      </div>
                    );
                  })}
                </div>
              ))}
              {!flat.length && <p className="py-9 text-center text-label2">Nothing matches “{q}”.</p>}
            </div>
            <div className="flex gap-4 border-t border-hair px-4 py-2 text-2xs text-label2">
              <span>↑ ↓ to move</span>
              <span>Enter to open</span>
              <span>Esc to close</span>
            </div>
          </div>
        );
      }}
    </Modal>
  );
}
