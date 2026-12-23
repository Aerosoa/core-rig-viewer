// One picture per category, drawn from the facts and the live readings.
import type { ReactNode } from "react";
import { bytes, day, hz, link, rate } from "./format";
import { devices, driveKind, mainAdapter, sold } from "./describe";
import { Icon, type IconName } from "./icons";
import { useLive, useStore } from "./store";
import type { Cat, Display, Drive, Facts, Gpu, Part, Slot } from "./types";
import { Badge, Card, ceiling, COLOR, cx, Ring, Meter, Spark, toneFor, type Tone } from "./ui";

type Has<K extends keyof Facts> = NonNullable<Facts[K]>;
const pct = (v: number) => `${Math.round(v)}%`;

const Title = ({ children, side }: { children: ReactNode; side?: ReactNode }) => (
  <div className="mb-3 flex items-baseline gap-2">
    <h3 className="text-sm font-semibold">{children}</h3>
    {side && <span className="num ml-auto text-xs text-label2">{side}</span>}
  </div>
);

function Figure({ label, value, sub }: { label: string; value: ReactNode; sub?: ReactNode }) {
  return (
    <div className="min-w-0">
      <div className="text-xs text-label2">{label}</div>
      <div className="text-[22px] leading-7 font-semibold tracking-[-0.015em]">{value}</div>
      {sub && <div className="num truncate text-xs text-label2">{sub}</div>}
    </div>
  );
}

const Wait = () => <span className="a-wait text-label3">…</span>;

// ---- Processor ----

function Threads({ count }: { count: number }) {
  const t = useLive((s) => s.now?.threads);
  return (
    <div role="group" aria-label="Load of each thread" className="flex h-[92px] items-end gap-[3px]">
      {Array.from({ length: t?.length ?? count }, (_, i) => {
        const v = t?.[i] ?? 0;
        return (
          <div key={i} className="group relative flex h-full min-w-0 flex-1 flex-col justify-end" title={`Thread ${i + 1}`}>
            <span className="pop num pointer-events-none absolute bottom-full left-1/2 z-10 mb-1 -translate-x-1/2 rounded-[7px] px-2 py-1 text-2xs whitespace-nowrap opacity-0 transition-opacity group-hover:opacity-100">
              <b className="font-semibold">{pct(v)}</b> thread {i + 1}
            </span>
            <div role="meter" aria-label={`Thread ${i + 1}`} aria-valuenow={Math.round(v)} aria-valuemin={0} aria-valuemax={100} className="meter relative mx-auto h-full w-full max-w-6 overflow-hidden rounded-t-[4px] bg-accent/12 group-hover:bg-accent/20">
              <div className="absolute inset-x-0 bottom-0 rounded-t-[4px] bg-accent transition-[height] duration-700 ease-out" style={{ height: `${Math.max(v, 1.5)}%` }} />
            </div>
          </div>
        );
      })}
    </div>
  );
}

function Cpu({ f }: { f: Has<"cpu"> }) {
  const n = useLive((s) => s.now);
  const h = useLive((s) => s.history.cpu);
  const top = f.boost_mhz ?? f.base_mhz;
  return (
    <Card className="grid gap-x-8 gap-y-5 p-4 @2xl:grid-cols-[1fr_1.35fr]">
      <div className="flex flex-col">
        <div className="flex justify-between gap-4">
          <Figure label="Load" value={n ? pct(n.cpu) : <Wait />} />
          {n?.cpu_w != null && <Figure label="Package power" value={`${n.cpu_w.toFixed(1)} W`} />}
        </div>
        <div className="mt-auto pt-3">
          <Spark label="Processor load over the last minute" height={58} max={100} format={pct} series={[{ data: h, color: "var(--seg-1)", name: "Load" }]} />
          <div className="mt-1 flex justify-between text-2xs text-label2">
            <span>1 minute ago</span>
            <span>Now</span>
          </div>
        </div>
      </div>
      <div>
        <Title side={`${f.threads} threads on ${f.cores} cores`}>Load by thread</Title>
        <Threads count={f.threads} />
        {top && (
          <div className="mt-4">
            <div className="mb-1.5 flex items-baseline justify-between text-xs">
              <span className="text-label2">Clock now</span>
              <b className="num font-semibold">{n?.cpu_mhz ? `${(n.cpu_mhz / 1000).toFixed(2)} GHz` : <Wait />}</b>
            </div>
            <div className="relative">
              <Meter label="Clock compared with the maximum boost" value={((n?.cpu_mhz ?? 0) / top) * 100} />
              {f.base_mhz && f.boost_mhz && <span className="absolute -top-0.5 h-2.5 w-[1.5px] bg-label2" style={{ left: `${(f.base_mhz / f.boost_mhz) * 100}%` }} />}
            </div>
            {f.base_mhz && f.boost_mhz && (
              <div className="num relative mt-1 h-4 text-2xs text-label2">
                <span className="absolute -translate-x-1/2" style={{ left: `${(f.base_mhz / f.boost_mhz) * 100}%` }}>Base {(f.base_mhz / 1000).toFixed(2)}</span>
                <span className="absolute right-0">Boost {(f.boost_mhz / 1000).toFixed(2)} GHz</span>
              </div>
            )}
          </div>
        )}
      </div>
    </Card>
  );
}

// ---- Graphics ----

function Gauge({ label, value, unit, share, tone }: { label: string; value: number | null | undefined; unit: string; share: number; tone: Tone }) {
  const has = value !== null && value !== undefined;
  return (
    <div className="flex flex-col items-center gap-1.5">
      <Ring label={label} size={74} stroke={7} value={has ? share : 0} tone={has ? tone : "gray"}>
        {has ? (
          <>
            <div className="num text-[17px] leading-5 font-semibold">{Math.round(value)}</div>
            <div className="text-2xs leading-3 text-label2">{unit}</div>
          </>
        ) : (
          <Icon name="hidden" size={16} className="text-label3" />
        )}
      </Ring>
      <span className="text-xs text-label2">{label}</span>
    </div>
  );
}

function Lanes({ g }: { g: Gpu }) {
  const l = g.link;
  if (!l?.width) return null;
  const slot = Math.max(l.slot_width ?? 0, l.width);
  const wired = Math.min(l.wired_width ?? l.max_width ?? l.width, slot);
  const full = l.width >= wired;
  return (
    <div>
      <Title side={l.gen ? `PCIe ${l.gen}.0 x${l.width}` : `x${l.width}`}>PCI Express lanes</Title>
      <div role="img" aria-label={`${l.width} of ${slot} lanes active`} className="flex gap-[3px]">
        {Array.from({ length: slot }, (_, i) => (
          <span key={i} className="cell h-5 flex-1 rounded-[3px]" style={{ background: i < l.width! ? COLOR.accent : i < wired ? "color-mix(in srgb, var(--orange) 45%, transparent)" : "var(--fill)" }} />
        ))}
      </div>
      <p className="mt-2 text-xs leading-relaxed text-label2">
        {full ? `All ${wired} lanes this card can use here are active.` : `${l.width} of ${wired} usable lanes are active.`}
        {slot > wired && ` The slot has ${slot}, but the card is wired for ${wired}.`}
        {l.max_gen && l.slot_gen && l.max_gen > l.slot_gen && ` The card supports PCIe ${l.max_gen}.0, the slot PCIe ${l.slot_gen}.0.`}
      </p>
    </div>
  );
}

function OneGpu({ g }: { g: Gpu }) {
  const n = useLive((s) => s.now?.gpus.find((x) => x.luid === g.luid));
  const hot = g.temp_limit_c ?? 90;
  const vram = n?.vram_total ? ((n.vram_used ?? 0) / n.vram_total) * 100 : null;
  return (
    <Card className="p-4">
      <div className="mb-4 flex items-center gap-2">
        <h3 className="min-w-0 truncate text-sm font-semibold">{g.name}</h3>
        <Badge tone="gray">{g.kind === "discrete" ? "Discrete" : g.kind === "integrated" ? "Integrated" : "Virtual"}</Badge>
        {g.rebar !== null && <Badge tone={g.rebar ? "green" : "orange"} icon={g.rebar ? "check" : "x"}>{g.rebar ? "Resizable BAR" : "Resizable BAR off"}</Badge>}
      </div>
      <div className="grid gap-x-8 gap-y-5 @2xl:grid-cols-[auto_1fr]">
        <div className="grid grid-cols-2 justify-items-center gap-4 @md:flex @md:justify-between @2xl:justify-start">
          <Gauge label="Load" value={n?.util} unit="%" share={n?.util ?? 0} tone="accent" />
          <Gauge label="Memory" value={vram} unit="%" share={vram ?? 0} tone={toneFor(vram ?? 0, 90, 97)} />
          <Gauge label="Heat" value={n?.temp} unit="°C" share={((n?.temp ?? 0) / hot) * 100} tone={toneFor(n?.temp ?? 0, hot - 8, hot)} />
          <Gauge label="Power" value={n?.power} unit="W" share={g.power_limit_w ? ((n?.power ?? 0) / g.power_limit_w) * 100 : 0} tone="accent" />
        </div>
        <Lanes g={g} />
      </div>
      {g.displays.length > 0 && (
        <p className="mt-4 flex items-center gap-2 border-t border-hair pt-3 text-xs text-label2">
          <Icon name="displays" size={15} /> Drives {g.displays.join(", ")}
        </p>
      )}
    </Card>
  );
}

const Graphics = ({ f }: { f: Has<"gpu"> }) => (
  <div className="space-y-3">
    {f.list.map((g) => (
      <OneGpu key={g.luid} g={g} />
    ))}
  </div>
);

// ---- Memory ----

function Stick({ s, label }: { s: Slot; label: string }) {
  return (
    <div>
      <div className="relative">
        <svg viewBox="0 0 300 70" className="block w-full" aria-hidden="true">
          {s.filled ? (
            <>
              <rect x="0" y="0" width="300" height="57" rx="5" fill="var(--rig-board)" />
              <rect x="0" y="0" width="5" height="57" rx="2.5" fill="var(--rig-lit)" />
              {Array.from({ length: 37 }, (_, i) => (i === 21 ? null : <rect key={i} x={7.5 + i * 7.75} y="58.5" width="5" height="10" rx="1" fill="var(--rig-part)" opacity="0.7" />))}
            </>
          ) : (
            <rect x="1" y="1" width="298" height="66" rx="5" fill="none" stroke="var(--label3)" strokeWidth="1.5" strokeDasharray="6 4" />
          )}
        </svg>
        <div className={cx("absolute inset-x-0 top-0 flex h-[82%] items-center justify-between gap-3 px-4", s.filled && "text-white")}>
          {s.filled ? (
            <>
              <span className="text-[17px] font-semibold">{s.capacity ? bytes(s.capacity) : "Installed"}</span>
              <span className="num min-w-0 text-right text-2xs leading-tight">
                <span className="block truncate font-medium">{[s.maker, s.kind && s.speed ? `${s.kind}-${s.speed}` : s.kind].filter(Boolean).join(" ")}</span>
                <span className="block truncate font-mono opacity-70">{s.part}</span>
              </span>
            </>
          ) : (
            <span className="mx-auto pt-2 text-label2">Empty slot</span>
          )}
        </div>
      </div>
      <p className="mt-1 truncate px-1 text-2xs text-label2">{label}</p>
    </div>
  );
}

function Ram({ f }: { f: Has<"memory"> }) {
  const n = useLive((s) => s.now);
  const p = n?.mem_percent ?? f.used_percent;
  const h = useLive((s) => s.history.mem);
  return (
    <Card className="p-4">
      <div className="grid gap-x-8 gap-y-4 @2xl:grid-cols-[1.35fr_1fr]">
        <div>
          <div className="flex justify-between gap-4">
            <Figure label="In use" value={n ? bytes(n.mem_used) : <Wait />} />
            <Figure label="Available" value={n ? bytes(n.mem_total - n.mem_used) : <Wait />} />
            <Figure label="Usable" value={bytes(f.usable)} />
          </div>
          <div className="mt-3">
            <Meter thick={10} label="Memory in use" value={p} tone={toneFor(p, 80, 92)} />
          </div>
        </div>
        <Spark label="Memory in use over the last minute" height={70} max={100} format={pct} series={[{ data: h, color: "var(--seg-1)", name: "In use" }]} />
      </div>
      <div className="mt-5 border-t border-hair pt-4">
        <Title side={f.speed && f.rated && f.rated > f.speed ? `Running at ${f.speed} of ${f.rated} MT/s` : f.speed ? `${f.speed} MT/s` : undefined}>
          Slots, {f.slots_used} of {f.slots.length} used
        </Title>
        <div className="grid gap-x-4 gap-y-3 @xl:grid-cols-2">
          {f.slots.map((s, i) => (
            <Stick key={s.label + i} s={s} label={[s.label, s.channel && !s.label.includes(s.channel) && s.channel].filter(Boolean).join(" · ")} />
          ))}
        </div>
      </div>
    </Card>
  );
}

// ---- Motherboard ----

function Tile({ icon, name, state, good, detail }: { icon: IconName; name: string; state: string; good: boolean | null; detail?: string | null }) {
  const tone: Tone = good === null ? "gray" : good ? "green" : "orange";
  return (
    <Card className="p-3">
      <div className="flex items-center justify-between">
        <Icon name={icon} size={20} className="text-accent" />
        <span className="size-2 rounded-full" style={{ background: COLOR[tone] }} />
      </div>
      <div className="mt-2 text-xs text-label2">{name}</div>
      <div className="truncate font-semibold">{state}</div>
      {detail && <div className="num truncate text-2xs text-label2">{detail}</div>}
    </Card>
  );
}
const onOff = (b: boolean | null, yes = "On", no = "Off") => (b === null ? "Unknown" : b ? yes : no);

function Board({ f }: { f: Has<"board"> }) {
  const old = useStore((s) => s.analysis.findings.some((x) => x.id === "bios-age"));
  return (
  <div className="grid grid-cols-2 gap-2.5 @lg:grid-cols-3 @3xl:grid-cols-6">
    <Tile icon="board" name="Boot mode" state={f.uefi === null ? "Unknown" : f.uefi ? "UEFI" : "Legacy"} good={f.uefi} />
    <Tile icon="shield" name="Secure Boot" state={onOff(f.secure_boot)} good={f.secure_boot} />
    <Tile icon="lock" name="TPM" state={f.tpm === null ? "Unknown" : f.tpm ? `Version ${f.tpm_version ?? "found"}` : "Off"} good={f.tpm} />
    <Tile icon="cpu" name="Virtualization security" state={onOff(f.vbs, "Running", "Off")} good={f.vbs} />
    <Tile icon="memory" name="Memory integrity" state={onOff(f.hvci)} good={f.hvci} />
    <Tile icon="refresh" name="BIOS" state={f.bios_version ?? "Unknown"} good={f.bios_date === null ? null : !old} detail={f.bios_date && day(f.bios_date)} />
  </div>
  );
}

// ---- Storage ----

interface Seg {
  name: string;
  size: number;
  /** Chart color 1 to 3, 0 for "everything else". */
  hue: 0 | 1 | 2 | 3;
}
const fill = (s: Seg) => (s.hue ? `var(--seg-${s.hue})` : s.name === "Free" ? "var(--fill)" : "var(--label3)");
const ink = (s: Seg) => (s.hue ? `var(--on-${s.hue})` : s.name === "Free" ? "var(--label)" : "var(--card)");

/** What fills a drive. Volumes keep their color, small system partitions are added together. */
export function segments(d: Drive): { used: Seg[]; free: number } {
  const lettered = d.parts.filter((p) => p.letter);
  const name = (p: Part) => `${p.letter!.replace(/:?\\?$/, ":")}${p.label ? ` ${p.label}` : ""}`;
  const own = lettered.slice(0, 2);
  const used: Seg[] = own.map((p, i) => ({ name: `Used on ${name(p)}`, size: p.size - (p.free ?? 0), hue: i === 0 ? 1 : 2 }));
  const rest = lettered.slice(2).reduce((a, p) => a + p.size - (p.free ?? 0), 0);
  if (rest) used.push({ name: "Used on other volumes", size: rest, hue: 0 });
  const system = d.parts.filter((p) => !p.letter).reduce((a, p) => a + p.size, 0);
  if (system) used.push({ name: "System partitions", size: system, hue: 3 });
  return { used: used.filter((s) => s.size > 0), free: lettered.reduce((a, p) => a + (p.free ?? 0), 0) };
}

export function DriveBar({ d }: { d: Drive }) {
  const { used, free } = segments(d);
  const whole = used.reduce((a, s) => a + s.size, 0) + free || d.size;
  const parts = [...used, { name: "Free", size: free, hue: 0 as const }].filter((s) => s.size > 0);
  return (
    <div>
      <div className="flex h-7 gap-[2px]">
        {parts.map((s) => {
          const share = s.size / whole;
          return (
            <div key={s.name} tabIndex={0} role="img" aria-label={`${s.name}: ${bytes(s.size)}, ${pct(share * 100)}`} className="cell group relative flex min-w-[3px] items-center rounded-[4px] outline-offset-2 transition-[flex-grow] duration-700 ease-out hover:brightness-110" style={{ flexGrow: Math.max(share, 0.004), flexBasis: 0, background: fill(s) }}>
              {share > 0.17 && <span className="num overflow-hidden px-2 text-2xs font-semibold whitespace-nowrap" style={{ color: ink(s) }}>{bytes(s.size)}</span>}
              <span className="pop pointer-events-none absolute bottom-full left-1/2 z-10 mb-1.5 -translate-x-1/2 rounded-[8px] px-2.5 py-1.5 text-xs whitespace-nowrap opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100">
                <b className="num font-semibold">{bytes(s.size)}</b> <span className="num text-label2">{pct(share * 100)} · {s.name}</span>
              </span>
            </div>
          );
        })}
      </div>
      <ul className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs text-label2">
        {parts.map((s) => (
          <li key={s.name} className="num flex items-center gap-1.5">
            <span className="cell size-2.5 rounded-[3px]" style={{ background: s.name === "Free" ? "var(--fill2)" : fill(s) }} />
            {s.name}
            {s.size / whole <= 0.17 && <span className="text-label">{bytes(s.size)}</span>}
          </li>
        ))}
      </ul>
    </div>
  );
}

function OneDrive({ d }: { d: Drive }) {
  const t = useLive((s) => s.now?.drives.find((x) => x.index === d.index)?.celsius) ?? d.temp_c;
  const good = d.healthy;
  return (
    <Card className="p-4">
      <div className="mb-3 flex items-start gap-3">
        <span className="grid size-9 shrink-0 place-items-center rounded-[9px] bg-fill">
          <Icon name={d.removable ? "usb" : "storage"} size={21} className="text-label2" />
        </span>
        <div className="min-w-0 flex-1">
          <h3 className="truncate font-semibold">{d.model}</h3>
          <p className="num text-xs text-label2">{[sold(d.size), driveKind(d), d.boot && "Windows drive"].filter(Boolean).join(" · ")}</p>
        </div>
        <div className="flex flex-wrap justify-end gap-1.5">
          {good !== null && <Badge tone={good ? "green" : "red"} icon={good ? "check" : "critical"}>{good ? "Healthy" : "Failing"}</Badge>}
          {t !== null && <Badge tone={toneFor(t, 65, 75) === "accent" ? "gray" : toneFor(t, 65, 75)} icon="heat"><span className="num">{t} °C</span></Badge>}
          {d.wear_used !== null && <Badge tone={d.wear_used >= 90 ? "red" : d.wear_used >= 70 ? "orange" : "gray"}><span className="num">{100 - d.wear_used}% life left</span></Badge>}
        </div>
      </div>
      <DriveBar d={d} />
    </Card>
  );
}

const Storage = ({ f }: { f: Has<"storage"> }) => (
  <div className="space-y-3">
    {f.drives.map((d) => (
      <OneDrive key={d.index} d={d} />
    ))}
  </div>
);

// ---- Displays ----

function Displays({ f }: { f: Has<"displays"> }) {
  if (!f.list.length) return null;
  const x0 = Math.min(...f.list.map((d) => d.x));
  const y0 = Math.min(...f.list.map((d) => d.y));
  const w = Math.max(...f.list.map((d) => d.x + d.width)) - x0;
  const h = Math.max(...f.list.map((d) => d.y + d.height)) - y0;
  const one = f.list.length === 1;
  return (
    <Card className="px-4 pt-6 pb-5">
      <div className="mx-auto" style={{ maxWidth: one ? 330 : 620 }}>
        <div className="relative" style={{ aspectRatio: `${w} / ${h}` }}>
          {f.list.map((d) => (
            <Screen key={d.name + d.x + d.y} d={d} box={{ left: `${((d.x - x0) / w) * 100}%`, top: `${((d.y - y0) / h) * 100}%`, width: `${(d.width / w) * 100}%`, height: `${(d.height / h) * 100}%` }} />
          ))}
        </div>
        {one && !f.list[0].internal && (
          <svg viewBox="0 0 330 44" className="block w-full" aria-hidden="true">
            <path d="M152 0h26v35h-26z" fill="var(--rig-part)" />
            <rect x="106" y="34" width="118" height="8" rx="4" fill="var(--rig-case)" stroke="var(--rig-line)" />
          </svg>
        )}
      </div>
      {!one && <p className="mt-3 text-center text-xs text-label2">Arranged as in Windows, drawn to scale.</p>}
    </Card>
  );
}
const Screen = ({ d, box }: { d: Display; box: Record<string, string> }) => (
  <div className="absolute p-[2px]" style={box}>
    <div className="screen grid size-full place-items-center rounded-[7px] border-[5px] border-(--rig-inside) text-center text-white">
      <div className="min-w-0 px-2">
        <div className="truncate text-[15px] font-semibold">{d.name}</div>
        <div className="num text-xs">{d.width} × {d.height}</div>
        <div className="num mt-1.5 inline-block rounded-full bg-black/25 px-2 py-0.5 text-xs font-medium">
          {hz(d.hz)}
          {d.max_hz !== null && d.max_hz > d.hz + 1 && ` of ${hz(d.max_hz)}`}
        </div>
      </div>
    </div>
  </div>
);

// ---- Network ----

function Network({ f }: { f: Has<"network"> }) {
  const a = mainAdapter({ network: f });
  const n = useLive((s) => s.now?.nets.find((x) => x.index === a?.index));
  const rx = useLive((s) => s.history.rx);
  const tx = useLive((s) => s.history.tx);
  if (!a)
    return (
      <Card className="flex items-center gap-3 p-4">
        <Icon name="network" size={24} className="text-label3" />
        <span className="text-label2">No active network connection.</span>
      </Card>
    );
  const slow = a.link_bps !== null && a.max_bps !== null && a.kind === "ethernet" && a.link_bps < a.max_bps;
  const tone: Tone = slow ? "orange" : "green";
  const max = ceiling(Math.max(1e5, ...rx, ...tx));
  const stop = (icon: IconName, name: string) => (
    <div className="flex w-20 flex-col items-center gap-1.5 text-center text-xs">
      <span className="grid size-12 place-items-center rounded-[13px] bg-fill">
        <Icon name={icon} size={25} className="text-accent" />
      </span>
      {name}
    </div>
  );
  return (
    <Card className="grid items-center gap-x-8 gap-y-5 p-4 @2xl:grid-cols-2">
      <div className="flex items-start justify-center">
        {stop("overview", "This PC")}
        <div className="relative mt-[23px] flex-1">
          <div className="h-[2px] w-full rounded-full" style={{ background: COLOR[tone] }} />
          <div className="mt-2 text-center">
            <div className="num text-[17px] leading-5 font-semibold">{a.link_bps ? link(a.link_bps) : "Unknown"}</div>
            <div className="num text-2xs text-label2">{slow ? `of ${link(a.max_bps!)} possible` : a.kind === "wifi" ? [a.wifi_band, a.wifi_signal !== null && `${a.wifi_signal}% signal`].filter(Boolean).join(" · ") : "Full speed"}</div>
          </div>
        </div>
        {stop("router", "Router")}
      </div>
      <div>
        <div className="mb-2 flex gap-5 text-xs">
          {[["Download", n?.rx_bps, "var(--seg-1)"], ["Upload", n?.tx_bps, "var(--seg-2)"]].map(([name, v, color]) => (
            <span key={name as string} className="flex items-baseline gap-1.5">
              <span className="h-[3px] w-3 self-center rounded-full" style={{ background: color as string }} />
              <span className="text-label2">{name}</span>
              <b className="num font-semibold">{v === undefined ? <Wait /> : rate(v as number)}</b>
            </span>
          ))}
        </div>
        <div className="relative border-y border-hair pt-px">
          <span className="num absolute top-0.5 left-0 text-2xs text-label3">{rate(max)}</span>
          <Spark label="Network traffic over the last minute" height={74} max={max} format={rate} series={[{ data: rx, color: "var(--seg-1)", name: "Download" }, { data: tx, color: "var(--seg-2)", name: "Upload" }]} />
        </div>
      </div>
    </Card>
  );
}

// ---- Power and heat ----

function Power({ f }: { f: Has<"power"> }) {
  const now = useLive((s) => s.now?.rows);
  const b = f.battery;
  return (
    <div className="grid gap-2.5 @2xl:grid-cols-[1.5fr_1fr]">
      <Card className="p-4">
        <Title>Temperatures</Title>
        {f.sensors.length ? (
          <ul className="space-y-3">
            {f.sensors.map((s) => {
              const c = (s.live && now?.[s.live] && parseFloat(now[s.live])) || s.celsius;
              const warn = s.warn ?? 90;
              return (
                <li key={s.name}>
                  <div className="mb-1 flex items-baseline justify-between gap-3">
                    <span className="min-w-0 truncate">{s.name}</span>
                    <b className="num font-semibold">{Math.round(c)} °C</b>
                  </div>
                  <Meter label={s.name} value={(c / Math.max(100, warn)) * 100} tone={toneFor(c, warn - 8, warn)} />
                </li>
              );
            })}
          </ul>
        ) : (
          <p className="text-label2">No sensor on this PC reports a temperature to Windows.</p>
        )}
      </Card>
      <Card className="flex flex-col justify-center gap-4 p-4">
        <div className="flex items-center gap-3">
          <Icon name="power" size={26} className="text-accent" />
          <Figure label="Power plan" value={<span className="text-[17px]">{f.plan ?? "Unknown"}</span>} sub={f.on_ac === null ? undefined : f.on_ac ? "Plugged in" : "On battery"} />
        </div>
        {b && (
          <div className="flex items-center gap-4 border-t border-hair pt-4">
            <Ring label="Battery charge" size={64} stroke={7} value={b.percent ?? 0} tone={(b.percent ?? 100) <= 20 ? "red" : "green"}>
              <span className="num font-semibold">{b.percent ?? "?"}%</span>
            </Ring>
            <Figure label="Battery health" value={b.health !== null ? `${b.health}%` : "Unknown"} sub="of its original capacity" />
          </div>
        )}
      </Card>
    </div>
  );
}

// ---- Audio and peripherals ----

const KIND: Record<string, { icon: IconName; name: string }> = {
  output: { icon: "output", name: "Sound output" },
  input: { icon: "input", name: "Sound input" },
  keyboard: { icon: "keyboard", name: "Keyboard" },
  mouse: { icon: "mouse", name: "Mouse" },
  camera: { icon: "camera", name: "Camera" },
  controller: { icon: "controller", name: "Game controller" },
  bluetooth: { icon: "bluetooth", name: "Bluetooth" },
  usb: { icon: "usb", name: "USB" },
};
function Peripherals({ f }: { f: Has<"peripherals"> }) {
  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-2.5">
      {devices({ peripherals: f }).map((i, n) => (
        <Card key={i.name + n} className="flex items-center gap-3 p-3">
          <span className="grid size-10 shrink-0 place-items-center rounded-[10px] bg-fill">
            <Icon name={KIND[i.kind].icon} size={22} className="text-accent" />
          </span>
          <span className="min-w-0">
            <span className="block text-2xs text-label2">{KIND[i.kind].name}</span>
            <span className="block truncate font-medium" title={i.name}>{i.name}</span>
            {i.detail && <span className="num block truncate text-2xs text-label2">{i.detail}</span>}
          </span>
        </Card>
      ))}
    </div>
  );
}

// ---- Programs ----

function System({ f }: { f: Has<"system"> }) {
  const list = useLive((s) => s.processes) ?? f.processes.slice(0, 8);
  const total = useLive((s) => s.now?.mem_total) ?? 0;
  const most = Math.max(...list.map((p) => p.ram), 1);
  return (
    <Card className="p-4">
      <Title side="Updates every few seconds">Heaviest programs</Title>
      <table className="w-full table-fixed text-left">
        <thead className="text-2xs text-label2">
          <tr>
            <th className="pb-1.5 font-medium">Program</th>
            <th className="w-[74px] pb-1.5 text-right font-medium">Processor</th>
            <th className="w-[38%] pb-1.5 pl-6 font-medium">Memory</th>
          </tr>
        </thead>
        <tbody>
          {list.slice(0, 8).map((p) => (
            <tr key={p.exe + p.name} className="border-t border-hair">
              <td className="truncate py-1.5 pr-3" title={p.exe}>
                {p.name}
                {p.count > 1 && <span className="num ml-1.5 text-2xs text-label2">{p.count} processes</span>}
              </td>
              <td className="num py-1.5 text-right text-label2">{p.cpu.toFixed(1)}%</td>
              <td className="py-1.5 pl-6">
                <span className="flex items-center gap-2.5">
                  <Meter label={`Memory of ${p.name}`} value={(p.ram / most) * 100} />
                  <span className="num w-14 shrink-0 text-right">{bytes(p.ram)}</span>
                </span>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {total > 0 && <p className="num mt-2.5 text-2xs text-label2">Bars compare the programs with each other. This PC has {bytes(total)} of usable memory.</p>}
    </Card>
  );
}

export function Visual({ cat }: { cat: Cat }) {
  const f = useStore((s) => s.facts);
  switch (cat) {
    case "cpu": return f.cpu ? <Cpu f={f.cpu} /> : null;
    case "gpu": return f.gpu ? <Graphics f={f.gpu} /> : null;
    case "memory": return f.memory ? <Ram f={f.memory} /> : null;
    case "board": return f.board ? <Board f={f.board} /> : null;
    case "storage": return f.storage ? <Storage f={f.storage} /> : null;
    case "displays": return f.displays ? <Displays f={f.displays} /> : null;
    case "network": return f.network ? <Network f={f.network} /> : null;
    case "power": return f.power ? <Power f={f.power} /> : null;
    case "peripherals": return f.peripherals ? <Peripherals f={f.peripherals} /> : null;
    case "system": return f.system ? <System f={f.system} /> : null;
    default: return null;
  }
}

export { Figure, Title, Wait, pct };
