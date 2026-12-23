import type { ReactNode } from "react";
import { boardName, boardText, coresText, displayText, driveKind, gpuText, mainDrive, mainGpu, memoryText, osText, pcTitle, sold } from "./describe";
import { bytes, rate } from "./format";
import { Icon, type IconName } from "./icons";
import { Rig } from "./Rig";
import { go, grade, plural, score, SEVERITIES, SEVERITY_NAME, setPanel, useActive, useLive, useStore } from "./store";
import type { Cat } from "./types";
import { Badge, Card, ceiling, cx, Ring, SEVERITY, Spark, useCount, type Tone } from "./ui";
import { DriveBar, Figure, pct, Title, Wait } from "./visuals";

function Spec({ to, icon, label, name, detail }: { to: Cat; icon: IconName; label: string; name?: string | null; detail?: string | null }) {
  const ready = useStore((s) => to in s.facts);
  return (
    <button type="button" onClick={() => go(to)} className="group relative flex min-w-0 items-start gap-3 bg-card py-3 pr-3 pl-4 text-left transition-colors hover:bg-inset">
      <Icon name={icon} size={20} className="mt-0.5 text-accent" />
      <span className="min-w-0 flex-1">
        <span className="block text-2xs text-label2">{label}</span>
        {ready ? (
          <>
            <span className="num block truncate font-semibold" title={name ?? undefined}>{name ?? "Could not be read"}</span>
            <span className="num line-clamp-2 text-xs text-label2" title={detail ?? undefined}>{detail || " "}</span>
          </>
        ) : (
          <span className="a-wait mt-1 mb-1.5 block h-[27px] w-3/4 rounded bg-fill" />
        )}
      </span>
      <Icon name="right" size={10} className="absolute top-3.5 right-3 text-label3 opacity-0 transition-opacity group-hover:opacity-100" />
    </button>
  );
}

function Health() {
  const found = useActive();
  const done = useStore((s) => s.finished !== null);
  const n = score(found);
  const shown = useCount(done ? n : 0);
  const critical = found.some((f) => f.severity === "critical");
  const tone: Tone = !done ? "gray" : critical || n < 40 ? "red" : n < 75 ? "orange" : "green";
  return (
    <button type="button" onClick={() => setPanel(true)} title="Show what lowers the score" className="flex shrink-0 flex-col items-center rounded-[12px] px-3 pt-2 pb-1.5 transition-colors hover:bg-fill">
      <Ring label="Rig Health" size={118} stroke={11} value={done ? n : 0} tone={tone}>
        {done ? (
          <>
            <div className="text-[36px] leading-9 font-semibold tracking-[-0.02em]">{shown}</div>
            <div className="text-2xs text-label2">Rig Health</div>
          </>
        ) : (
          <span className="a-wait text-xs text-label2">Checking</span>
        )}
      </Ring>
      <span className="mt-2 font-semibold">{done ? grade(n) : " "}</span>
    </button>
  );
}

function Hero() {
  const f = useStore((s) => s.facts);
  const found = useActive();
  const done = useStore((s) => s.finished !== null);
  const g = mainGpu(f);
  const d = mainDrive(f);
  const screen = displayText(f);
  const more = (f.storage?.drives.length ?? 1) - 1;
  return (
    <Card className="overflow-hidden">
      <div className="flex items-center gap-6 px-5 py-5">
        <div className="hidden w-[212px] shrink-0 @xl:block">
          <Rig />
        </div>
        <div className="min-w-0 flex-1">
          <h2 className="text-[25px] leading-8 font-bold tracking-[-0.018em]">{pcTitle(f)}</h2>
          <p className="num text-label2">{osText(f) ?? " "}</p>
          <div className="mt-3 flex flex-wrap gap-1.5">
            {SEVERITIES.map((s) => {
              const c = found.filter((x) => x.severity === s).length;
              return c ? <Badge key={s} tone={SEVERITY[s].tone} icon={SEVERITY[s].icon}><span className="num">{plural(c, SEVERITY_NAME[s].toLowerCase(), s === "critical" ? "critical" : undefined)}</span></Badge> : null;
            })}
            {done && !found.length && <Badge tone="green" icon="okay">Nothing to fix</Badge>}
          </div>
        </div>
        <Health />
      </div>
      <div className="grid grid-cols-2 gap-px border-t border-hair bg-hair @4xl:grid-cols-3">
        <Spec to="cpu" icon="cpu" label="Processor" name={f.cpu?.name} detail={coresText(f)} />
        <Spec to="gpu" icon="gpu" label="Graphics" name={g?.name} detail={g && gpuText(g)} />
        <Spec to="memory" icon="memory" label="Memory" name={f.memory && bytes(f.memory.installed)} detail={memoryText(f)} />
        <Spec to="board" icon="board" label="Motherboard" name={boardName(f)} detail={boardText(f)} />
        <Spec to="storage" icon="storage" label="Storage" name={d && `${sold(d.size)} ${driveKind(d)}`} detail={d && [d.model, more > 0 && `+${more} more`].filter(Boolean).join(" · ")} />
        <Spec to="displays" icon="displays" label="Display" name={screen?.name} detail={screen?.detail} />
      </div>
    </Card>
  );
}

function LiveTile({ to, icon, label, value, sub, children }: { to: Cat; icon: IconName; label: string; value: ReactNode; sub?: ReactNode; children: ReactNode }) {
  return (
    <Card className="flex flex-col p-3.5 pb-3">
      <button type="button" onClick={() => go(to)} className="flex items-center gap-1.5 rounded text-left text-xs text-label2 hover:text-label">
        <Icon name={icon} size={15} className="text-accent" />
        <span className="flex-1">{label}</span>
        <Icon name="right" size={10} className="text-label3" />
      </button>
      <div className="mt-1 text-[24px] leading-8 font-semibold tracking-[-0.015em]">{value}</div>
      <div className="num mb-2 h-4 truncate text-xs text-label2">{sub}</div>
      {children}
    </Card>
  );
}

function LiveTiles() {
  const f = useStore((s) => s.facts);
  const n = useLive((s) => s.now);
  const h = useLive((s) => s.history);
  const g = mainGpu(f);
  const card = n?.gpus.find((x) => x.luid === g?.luid);
  const rx = h.rx.at(-1) ?? 0;
  const tx = h.tx.at(-1) ?? 0;
  const main = "var(--seg-1)";
  return (
    <div className="grid grid-cols-2 gap-2.5 @2xl:grid-cols-4">
      <LiveTile to="cpu" icon="cpu" label="Processor" value={n ? pct(n.cpu) : <Wait />} sub={n?.cpu_mhz && [`${(n.cpu_mhz / 1000).toFixed(2)} GHz`, n.cpu_w && `${n.cpu_w.toFixed(0)} W`].filter(Boolean).join(" · ")}>
        <Spark label="Processor load over the last minute" height={38} max={100} format={pct} series={[{ data: h.cpu, color: main, name: "Load" }]} />
      </LiveTile>
      <LiveTile to="gpu" icon="gpu" label="Graphics" value={!n ? <Wait /> : card?.util != null ? pct(card.util) : "Not exposed"} sub={card && [card.temp !== null && `${Math.round(card.temp)} °C`, card.power !== null && `${Math.round(card.power)} W`].filter(Boolean).join(" · ")}>
        <Spark label="Graphics load over the last minute" height={38} max={100} format={pct} series={[{ data: h.gpu, color: main, name: "Load" }]} />
      </LiveTile>
      <LiveTile to="memory" icon="memory" label="Memory" value={n ? pct(n.mem_percent) : <Wait />} sub={n && `${bytes(n.mem_used)} of ${bytes(n.mem_total)}`}>
        <Spark label="Memory in use over the last minute" height={38} max={100} format={pct} series={[{ data: h.mem, color: main, name: "In use" }]} />
      </LiveTile>
      <LiveTile to="network" icon="network" label="Network" value={n ? rate(rx) : <Wait />} sub={n && `${rate(tx)} up`}>
        <Spark label="Network traffic over the last minute" height={38} max={ceiling(Math.max(1e5, ...h.rx, ...h.tx))} format={rate} series={[{ data: h.rx, color: main, name: "Download" }, { data: h.tx, color: "var(--seg-2)", name: "Upload" }]} />
      </LiveTile>
    </div>
  );
}

export function Overview() {
  const f = useStore((s) => s.facts);
  const uptime = useLive((s) => s.now?.rows.uptime);
  const d = mainDrive(f);
  const st = f.storage;
  return (
    <div className="space-y-3">
      <Hero />
      <LiveTiles />
      <div className="grid gap-2.5 @2xl:grid-cols-[1.7fr_1fr]">
        <Card className="p-4">
          <Title side={st && `${bytes(st.free)} free of ${bytes(st.total)}`}>Storage</Title>
          {d ? <DriveBar d={d} /> : <div className={cx("h-7 rounded-[4px] bg-fill", !st && "a-wait")} />}
        </Card>
        <Card className="grid content-center gap-3 p-4">
          {[
            { icon: "power" as const, to: "power" as const, label: "Power mode", value: f.power?.plan ?? f.power?.mode, sub: f.power?.mode ? f.power.mode : f.power?.on_ac ? "Plugged in" : f.power?.on_ac === false ? "On battery" : undefined },
            { icon: "refresh" as const, to: "overview" as const, label: "Uptime", value: uptime, sub: undefined },
          ].map((x) => (
            <div key={x.label} className="flex items-center gap-3">
              <span className="grid size-9 shrink-0 place-items-center rounded-[9px] bg-fill">
                <Icon name={x.icon} size={20} className="text-accent" />
              </span>
              <Figure label={x.label} value={<span className="num text-[15px]">{x.value ?? <Wait />}</span>} sub={x.sub} />
            </div>
          ))}
        </Card>
      </div>
    </div>
  );
}
