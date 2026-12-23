import { useEffect, useMemo, useState } from "react";
import { call } from "./bridge";
import { Icon } from "./icons";
import { copyRig, useStore } from "./store";
import type { Cat } from "./types";
import { Button, cx } from "./ui";

type Json = null | boolean | number | string | Json[] | { [k: string]: Json };
const isTree = (v: Json): v is Json[] | { [k: string]: Json } => typeof v === "object" && v !== null;

/** Keeps only the branches where a name or value contains the text. */
function prune(v: Json, q: string): Json | undefined {
  if (!isTree(v)) return String(v).toLowerCase().includes(q) ? v : undefined;
  const kept: [string, Json][] = [];
  for (const [k, x] of Object.entries(v)) {
    const y = k.toLowerCase().includes(q) ? x : prune(x, q);
    if (y !== undefined) kept.push([k, y]);
  }
  return kept.length ? Object.fromEntries(kept) : undefined;
}

function Value({ v }: { v: Json }) {
  if (v === null) return <span className="text-label3">null</span>;
  if (typeof v === "string") return <span className="text-green-ink">{v.includes('"') ? v : `"${v}"`}</span>;
  return <span className="text-accent-ink">{String(v)}</span>;
}

function Node({ name, v, depth, all }: { name: string; v: Json; depth: number; all: boolean }) {
  const [mine, setOpen] = useState<boolean | null>(null);
  const tree = isTree(v);
  const kids = tree ? Object.entries(v) : [];
  const open = mine ?? (all || depth === 0 || (depth === 1 && kids.length <= 40));
  const pad = { paddingLeft: depth * 16 + (tree ? 0 : 18) };
  if (!tree)
    return (
      <div className="text flex gap-2 rounded px-2 py-px hover:bg-fill" style={pad}>
        <span className="shrink-0 text-label2">{name}</span>
        <span className="min-w-0 break-all"><Value v={v} /></span>
      </div>
    );
  return (
    <div>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className={cx("flex w-full items-center gap-1.5 rounded px-2 py-px text-left hover:bg-fill", depth === 0 && "mt-2 py-1 font-semibold")} style={pad}>
        <Icon name="right" size={10} className={cx("text-label3 transition-transform duration-200", open && "rotate-90")} />
        <span className="min-w-0 break-all">{name}</span>
        <span className="num font-normal text-label3">{Array.isArray(v) ? `[${kids.length}]` : `{${kids.length}}`}</span>
      </button>
      {open && kids.map(([k, x]) => <Node key={k} name={k} v={x} depth={depth + 1} all={all} />)}
    </div>
  );
}

export function Raw({ cat }: { cat: Cat }) {
  const finished = useStore((s) => s.finished);
  const [data, setData] = useState<Json | undefined>();
  const [error, setError] = useState("");
  const [q, setQ] = useState("");
  useEffect(() => {
    let stale = false;
    setError("");
    call<Json>("raw", { category: cat }).then((d) => !stale && setData(d), (e: Error) => !stale && setError(e.message));
    return () => void (stale = true);
  }, [cat, finished]);
  const text = q.trim().toLowerCase();
  const shown = useMemo(() => (data === undefined ? undefined : text ? prune(data, text) : data), [data, text]);
  return (
    <div className="rounded-[12px] bg-card shadow-card">
      <div className="flex items-center gap-2 border-b border-hair p-2.5">
        <label className="flex h-7 flex-1 items-center gap-2 rounded-[7px] bg-fill px-2.5 text-label2">
          <Icon name="search" size={14} />
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Filter by name or value" aria-label="Filter raw data" spellCheck={false} className="min-w-0 flex-1 bg-transparent text-sm text-label outline-none placeholder:text-label3" />
        </label>
        <Button icon="copy" onClick={() => void copyRig("raw", cat)}>Copy raw data</Button>
      </div>
      <div className="px-2 pt-1 pb-3 font-mono text-xs leading-[1.65]">
        {error ? <p className="p-4 font-sans text-label2">{error}</p> : shown !== undefined && isTree(shown) ? Object.entries(shown).map(([k, v]) => <Node key={`${text}/${k}`} name={k} v={v} depth={0} all={!!text} />) : data === undefined ? <p className="a-wait p-4 font-sans text-label2">Reading</p> : <p className="p-4 font-sans text-label2">Nothing matches “{q}”.</p>}
      </div>
      <p className="border-t border-hair px-4 py-2.5 text-xs text-label2">Exactly what Windows, the firmware and the drivers returned. On screen nothing is hidden. Copies follow the Privacy Shield.</p>
    </div>
  );
}
