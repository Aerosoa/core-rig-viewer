// Short descriptions of the hardware, built only from facts that were really read.
import { bytes, hz, link, short } from "./format";
import type { Adapter, Drive, Facts, Gpu, Peripheral } from "./types";

type F = Partial<Facts>;
const join = (...parts: (string | 0 | null | undefined | false)[]) => parts.filter(Boolean).join(" · ");
const ghz = (mhz: number) => `${(mhz / 1000).toFixed(2)} GHz`;

export const pcTitle = (f: F) => {
  const o = f.overview;
  if (!o) return "This PC";
  if (o.model) return o.maker && !o.model.startsWith(o.maker) ? `${o.maker} ${o.model}` : o.model;
  return o.laptop ? "Laptop" : o.form_factor ? `${o.form_factor} PC` : "This PC";
};
export const osText = (f: F) => (f.overview ? `${f.overview.os_name} ${f.overview.os_version ?? ""}`.trim() : null);

export function coresText(f: F) {
  const c = f.cpu;
  if (!c) return null;
  const cores = c.p_cores && c.e_cores ? `${c.p_cores} P-cores + ${c.e_cores} E-cores` : `${c.cores} cores`;
  return join(`${cores}, ${c.threads} threads`, c.boost_mhz && `up to ${ghz(c.boost_mhz)}`);
}

/** The card games run on: discrete first, then the one with most memory. */
export function mainGpu(f: F): Gpu | undefined {
  const rank = (g: Gpu) => (g.kind === "discrete" ? 2 : g.kind === "integrated" ? 1 : 0);
  return [...(f.gpu?.list ?? [])].sort((a, b) => rank(b) - rank(a) || b.vram - a.vram)[0];
}
export const gpuText = (g: Gpu) => join(g.vram > 0 && g.kind === "discrete" && bytes(g.vram), g.board_vendor, g.driver && `Driver ${g.driver}`);

export function memoryText(f: F) {
  const m = f.memory;
  if (!m) return null;
  const channels = m.channels ? (["Single", "Dual", "Triple", "Quad"][m.channels - 1] ?? `${m.channels}`) + " channel" : null;
  return join(m.ddr && m.speed ? `${m.ddr}-${m.speed}` : m.ddr, channels, m.slots.length > 0 && `${m.slots_used} of ${m.slots.length} slots`);
}

export const boardName = (f: F) => {
  const b = f.board;
  if (!b?.product) return b?.vendor ?? null;
  const maker = b.vendor?.replace(/ASUSTeK.*/i, "ASUS").replace(/Micro-Star.*/i, "MSI").replace(/Gigabyte.*/i, "Gigabyte").replace(/,? (Inc|Corp|Co|Ltd)\.?.*$/i, "");
  return maker && !b.product.toLowerCase().startsWith(maker.toLowerCase()) ? `${maker} ${b.product}` : b.product;
};
export const boardText = (f: F) => join(f.board?.chipset, f.board?.bios_version && `BIOS ${f.board.bios_version}`);

/** Drives are sold in units of 1000, so a 476.9 GB drive reads "512 GB" as on its box. */
export const sold = (n: number) => (n >= 9.5e11 ? `${Number((n / 1e12).toFixed(1))} TB` : `${Math.round(n / 1e9)} GB`);
export const driveKind = (d: Drive) => (d.media === "SSD" ? `${d.bus} SSD` : d.media === "HDD" ? `${d.bus} hard drive` : `${d.bus} drive`);
export const mainDrive = (f: F) => f.storage?.drives.find((d) => d.boot) ?? f.storage?.drives[0];

export function displayText(f: F) {
  const list = f.displays?.list ?? [];
  const d = list.find((x) => x.primary) ?? list[0];
  return d ? { name: d.name, detail: join(`${d.width} × ${d.height}`, hz(d.hz), list.length > 1 && `+${list.length - 1} more`) } : null;
}

export const mainAdapter = (f: F): Adapter | undefined => {
  const a = f.network?.adapters ?? [];
  return a.find((x) => x.default_route && x.physical) ?? a.find((x) => x.default_route) ?? a.find((x) => x.up && x.physical);
};

const KINDS = ["output", "input", "keyboard", "mouse", "camera", "controller", "bluetooth", "usb"];
/** Devices in use, sorted by kind. One that is already listed as a keyboard or speaker is not repeated as plain USB. */
export function devices(f: F): Peripheral[] {
  const all = (f.peripherals?.items ?? []).filter((i) => i.active && KINDS.includes(i.kind));
  const known = all.filter((i) => i.kind !== "usb").map((i) => i.name);
  return all
    .filter((i) => i.kind !== "usb" || !known.some((n) => n === i.name || n.includes(`(${i.name})`)))
    .sort((a, b) => KINDS.indexOf(a.kind) - KINDS.indexOf(b.kind));
}

/** One line under a page title. */
export function pageText(id: string, f: F): string {
  const g = mainGpu(f);
  const a = mainAdapter(f);
  const count = (n: number | undefined, one: string) => (n === undefined ? null : `${n} ${n === 1 ? one : one + "s"}`);
  const t: Record<string, string | null | undefined> = {
    overview: f.overview && join(`Build ${f.overview.build_full}`, f.overview.arch),
    cpu: f.cpu && join(f.cpu.name, coresText(f)),
    gpu: g && join(short(g.name), gpuText(g)),
    memory: f.memory && join(bytes(f.memory.installed), memoryText(f)),
    board: f.board && join(boardName(f), boardText(f)),
    storage: f.storage && join(count(f.storage.drives.length, "drive"), `${bytes(f.storage.free)} free of ${bytes(f.storage.total)}`),
    displays: f.displays && join(count(f.displays.list.length, "display"), displayText(f)?.detail),
    network: f.network && (a ? join(a.name, a.link_bps && link(a.link_bps)) : "Not connected"),
    power: f.power && join(f.power.plan, f.power.battery ? `Battery ${f.power.battery.percent ?? "?"}%` : f.power.on_ac && "Plugged in"),
    peripherals: f.peripherals && count(devices(f).length, "device") + " in use",
    system: f.system && join(`${f.system.startup.filter((s) => s.enabled).length} startup programs`, count(f.system.problem_devices.length, "device problem")),
  };
  return t[id] ?? "";
}
