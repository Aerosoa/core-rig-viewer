import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Icon } from "./icons";
import { copyText, useLive, useStore } from "./store";
import type { Cat, Report, Row, Section, Status } from "./types";
import { Badge, COLOR, cx, Fold, type Tone } from "./ui";

/** Rows whose value would come from a sensor. */
const SENSOR = /temperature|\bfans?\b|\bpower (draw|limit|on)|power-on|life/i;
const DOT: Partial<Record<Status, Tone>> = { ok: "green", warn: "orange", bad: "red", off: "gray" };

/** Scrolls to a row the palette asked for, and lights it up for a moment. */
function useSpot(cat: Cat, id: string) {
  const at = useStore((s) => (s.spot?.cat === cat && s.spot.row === id ? s.spot.at : 0));
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!at) return;
    const t = setTimeout(() => ref.current?.scrollIntoView({ block: "center", behavior: "smooth" }), 80);
    return () => clearTimeout(t);
  }, [at]);
  return { ref, at };
}

function RowView({ row, id, cat, first, sensor }: { row: Row; id: string; cat: Cat; first: boolean; sensor: boolean }) {
  const now = useLive((s) => (row.live ? s.now?.rows[row.live] : undefined));
  const sampled = useLive((s) => s.now !== null);
  const shield = useStore((s) => s.shield);
  const [open, setOpen] = useState(false);
  const { ref, at } = useSpot(cat, id);
  const v = now ?? row.v;
  const measuring = v === null && !!row.live && !sampled;
  const dot = v !== null && row.status && DOT[row.status];
  const why = `why-${cat}-${id}`;

  return (
    <div ref={ref} className={cx("mx-3.5 border-t", first ? "border-transparent" : "border-hair")}>
      <div key={at} className={cx("-mx-2 flex min-h-[36px] items-center gap-4 rounded-[7px] px-2 py-1.5", at > 0 && "a-flash")}>
        <span className="max-w-[46%] shrink-0 break-words">{row.k}</span>
        <span className="flex min-w-0 flex-1 items-center justify-end gap-1.5">
          {row.sens && shield && v !== null && (
            <span title="Privacy Shield leaves this out when you copy or export your rig" className="text-label3">
              <Icon name="hidden" size={14} />
              <span className="sr-only">Private.</span>
            </span>
          )}
          {dot && <span className="size-[7px] shrink-0 rounded-full" style={{ background: COLOR[dot] }} />}
          {v !== null ? (
            <button
              type="button"
              data-value
              tabIndex={first ? 0 : -1}
              title="Click to copy"
              onClick={() => void copyText(v, row.k)}
              className={cx("num -mr-1.5 min-w-0 rounded-[6px] px-1.5 py-0.5 text-right break-words text-label2 transition-colors hover:bg-fill hover:text-label", row.mono && "font-mono text-xs")}
            >
              {v}
            </button>
          ) : measuring ? (
            <span className="a-wait text-label3">Measuring</span>
          ) : (
            <button type="button" aria-expanded={open} aria-controls={why} onClick={() => setOpen(!open)} title="Why?" className="rounded-full">
              {row.status === "admin" ? <Badge tone="orange" icon="lock">Admin needed</Badge> : <Badge tone="gray" icon="hidden">{sensor || row.live || SENSOR.test(row.k) ? "Not exposed by sensor" : "Not exposed"}</Badge>}
            </button>
          )}
          {row.note && !measuring && (
            <button type="button" aria-expanded={open} aria-controls={why} aria-label={`About ${row.k}`} onClick={() => setOpen(!open)} className={cx("-mr-1 rounded-full p-0.5 transition-colors hover:text-accent-ink", open ? "text-accent-ink" : "text-label3")}>
              <Icon name="info" size={15} />
            </button>
          )}
        </span>
      </div>
      {row.note && (
        <Fold open={open}>
          <p id={why} className="text max-w-[62ch] pb-2.5 text-xs leading-relaxed text-label2">{row.note}</p>
        </Fold>
      )}
    </div>
  );
}

function Group({ s, at, cat }: { s: Section; at: number; cat: Cat }) {
  const spot = useStore((x) => (x.spot?.cat === cat && x.spot.row?.startsWith(`${at}/`) ? x.spot.at : 0));
  const [open, setOpen] = useState(!s.folded);
  const { ref } = useSpot(cat, `${at}/`);
  useEffect(() => {
    if (spot) setOpen(true);
  }, [spot]);
  const rows = (
    <div className="rounded-[12px] bg-card py-0.5 shadow-card">
      {s.rows.map((r, i) => (
        <RowView key={r.k + i} row={r} id={`${at}/${r.k}`} cat={cat} first={i === 0} sensor={SENSOR.test(s.title)} />
      ))}
      {!s.rows.length && <p className="px-3.5 py-2.5 text-label2">Nothing here on this PC.</p>}
    </div>
  );
  const head = (
    <>
      <h3 className="text-sm font-semibold">{s.title}</h3>
      {s.sub && <span className="num min-w-0 truncate text-xs text-label2">{s.sub}</span>}
    </>
  );
  return (
    <section ref={ref} className="scroll-mt-16">
      {s.folded ? (
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="mb-1.5 flex w-full items-baseline gap-2 rounded px-1 text-left">
          {head}
          <Icon name="down" size={11} className={cx("ml-auto self-center text-label3 transition-transform duration-300", open && "rotate-180")} />
        </button>
      ) : (
        <div className="mb-1.5 flex items-baseline gap-2 px-1">{head}</div>
      )}
      {s.folded ? <Fold open={open}><div className="p-px pb-1">{rows}</div></Fold> : rows}
      {s.note && (open || !s.folded) && <p className="text mt-1.5 px-1 text-xs leading-relaxed text-label2">{s.note}</p>}
    </section>
  );
}

/** Arrow keys walk through the values, Enter copies one. */
function walkValues(e: KeyboardEvent<HTMLDivElement>) {
  const d = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
  const el = e.target as HTMLElement;
  if (!d || !el.hasAttribute("data-value")) return;
  const all = [...e.currentTarget.querySelectorAll<HTMLElement>("[data-value]")].filter((x) => x.offsetParent && getComputedStyle(x).visibility === "visible");
  const to = all[all.indexOf(el) + d];
  if (!to) return;
  e.preventDefault();
  to.focus();
}

export function Details({ report }: { report: Report }) {
  return (
    <div className="space-y-6" onKeyDown={walkValues}>
      {report.sections.map((s, i) => (
        <Group key={s.title + i} s={s} at={i} cat={report.id} />
      ))}
    </div>
  );
}
