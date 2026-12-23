// Mirrors what the Rust side sends. Field names match src/model.rs, src/facts.rs and src/rules/mod.rs.
export type Cat = "overview" | "cpu" | "gpu" | "memory" | "board" | "storage" | "displays" | "network" | "power" | "peripherals" | "system";
export type Status = "ok" | "warn" | "bad" | "off" | "admin" | "na";
export type Severity = "critical" | "warning" | "optimization" | "upgrade";
export type Level = "high" | "medium" | "low";
export type Theme = "auto" | "light" | "dark";
export type Dock = "right" | "bottom";
export type Format = "markdown" | "compact" | "json" | "raw";

export interface Row {
  k: string;
  v: string | null;
  status?: Status;
  note?: string;
  sens?: string;
  live?: string;
  mono?: boolean;
}
export interface Section {
  title: string;
  sub?: string;
  note?: string;
  rows: Row[];
  folded?: boolean;
}
export interface Report {
  id: Cat;
  title: string;
  sections: Section[];
  ms: number;
  error?: string;
}
export interface Step {
  title: string;
  body: string;
  action?: string;
}
export interface Finding {
  id: string;
  severity: Severity;
  category: Cat;
  title: string;
  detected: string;
  target: string;
  why: string;
  impact: string;
  level: Level;
  points: number;
  actions: string[];
  guide: { intro: string; time: string; steps: Step[]; caution?: string };
  command?: string;
}
export interface Check {
  id: string;
  category: Cat;
  title: string;
  detail: string;
}
export interface Analysis {
  findings: Finding[];
  passed: Check[];
  unknown: Check[];
}
export interface Action {
  id: string;
  label: string;
  opens: string;
  target: string;
}
export interface Prefs {
  theme: Theme;
  dock: Dock;
  panel_open: boolean;
  shield: boolean;
  dismissed: string[];
}
export interface Init {
  version: string;
  admin: boolean;
  frosted: boolean;
  prefs: Prefs;
  actions: Action[];
  categories: { id: Cat; title: string }[];
  shield: string[];
}
export interface Hidden {
  kind: string;
  label: string;
  count: number;
}
export interface Copied {
  fields: number;
  hidden?: Hidden[];
  name?: string;
}

type N = number | null;
type S = string | null;
type B = boolean | null;
export interface Link {
  gen: N;
  width: N;
  max_gen: N;
  max_width: N;
  slot_gen: N;
  slot_width: N;
  wired_width: N;
}
export interface Gpu {
  name: string;
  vendor: string;
  board_vendor: S;
  kind: "discrete" | "integrated" | "virtual";
  luid: string;
  vram: number;
  driver: S;
  driver_date: S;
  link: Link | null;
  rebar: B;
  power_limit_w: N;
  temp_limit_c: N;
  displays: string[];
}
export interface Slot {
  label: string;
  channel: S;
  filled: boolean;
  capacity: N;
  maker: S;
  part: S;
  kind: S;
  form: S;
  speed: N;
  rated: N;
}
export interface Part {
  number: number;
  kind: string;
  letter: S;
  label: S;
  fs: S;
  size: number;
  free: N;
}
export interface Drive {
  index: number;
  model: string;
  bus: string;
  media: string;
  size: number;
  removable: boolean;
  boot: boolean;
  healthy: B;
  temp_c: N;
  wear_used: N;
  parts: Part[];
}
export interface Display {
  name: string;
  gpu: S;
  connection: string;
  primary: boolean;
  internal: boolean;
  width: number;
  height: number;
  hz: number;
  max_hz: N;
  hdr_on: B;
  scale: N;
  inches: N;
  x: number;
  y: number;
}
export interface Adapter {
  name: string;
  device: string;
  kind: string;
  index: number;
  physical: boolean;
  up: boolean;
  link_bps: N;
  max_bps: N;
  default_route: boolean;
  wifi_signal: N;
  wifi_band: S;
}
export interface Sensor {
  name: string;
  source: string;
  celsius: number;
  warn: N;
  live: S;
}
export interface Process {
  name: string;
  exe: string;
  count: number;
  cpu: number;
  ram: number;
}
export interface Peripheral {
  kind: string;
  name: string;
  detail: S;
  active: boolean;
}
export interface Facts {
  overview: { os_name: string; os_version: S; build_full: string; arch: string; hostname: string; maker: S; model: S; laptop: boolean; form_factor: S; uptime_s: number; admin: boolean } | null;
  cpu: { name: string; cores: number; threads: number; p_cores: N; e_cores: N; base_mhz: N; boost_mhz: N; l1: number; l2: number; l3: number; codename: S; package_power: boolean } | null;
  gpu: { list: Gpu[] } | null;
  memory: { installed: number; usable: number; ddr: S; speed: N; rated: N; channels: N; slots: Slot[]; slots_used: number; max_capacity: N; used_percent: number } | null;
  board: { vendor: S; product: S; chipset: S; bios_version: S; bios_date: S; bios_age_days: N; m2_slots: N; m2_slots_free: N; uefi: B; secure_boot: B; tpm: B; tpm_version: S; vbs: B; hvci: B } | null;
  storage: { drives: Drive[]; total: number; free: number } | null;
  displays: { list: Display[] } | null;
  network: { adapters: Adapter[] } | null;
  power: { plan: S; mode: S; on_ac: B; battery: { percent: N; health: N } | null; sensors: Sensor[] } | null;
  peripherals: { items: Peripheral[] } | null;
  system: { startup: { name: string; enabled: boolean }[]; processes: Process[]; problem_devices: { name: string }[]; game_mode: B; firewall: B; antivirus: B; fast_startup: B; reboot_pending: boolean } | null;
}

export interface LiveGpu {
  luid: string;
  util: N;
  vram_used: N;
  vram_total: N;
  temp: N;
  power: N;
  clock: N;
  fan: N;
}
export interface Live {
  rows: Record<string, string>;
  cpu: number;
  threads: number[];
  cpu_mhz: N;
  cpu_w: N;
  mem_percent: number;
  mem_used: number;
  mem_total: number;
  gpus: LiveGpu[];
  nets: { index: number; rx_bps: number; tx_bps: number }[];
  drives: { index: number; celsius: number }[];
  processes?: Process[];
}

export type Event =
  | { type: "part"; report: Report; facts: unknown }
  | { type: "findings"; analysis: Analysis }
  | { type: "done"; finished: number; ms: number }
  | { type: "live"; live: Live }
  | { type: "window"; maximized: boolean };
