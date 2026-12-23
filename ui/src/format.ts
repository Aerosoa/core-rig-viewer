const trim = (v: number, d: number) => String(Number(v.toFixed(d)));

/** Binary units, the way Windows shows them. Matches `bytes` in src/util.rs. */
export function bytes(n: number): string {
  const k = 1024;
  if (n >= k ** 4) return `${trim(n / k ** 4, 2)} TB`;
  if (n >= k ** 3) return `${trim(n / k ** 3, 1)} GB`;
  if (n >= k ** 2) return `${trim(n / k ** 2, n < 10 * k * k ? 2 : 0)} MB`;
  return n >= k ? `${trim(n / k, 0)} KB` : `${n} B`;
}

/** Network speed with one steady number of digits, so it does not jump about. */
export function rate(bps: number): string {
  if (bps >= 1e9) return `${(bps / 1e9).toFixed(2)} Gbps`;
  if (bps >= 1e6) return `${(bps / 1e6).toFixed(1)} Mbps`;
  return `${Math.round(bps / 1e3)} Kbps`;
}

export function link(bps: number): string {
  return bps >= 1e9 ? `${trim(bps / 1e9, 1)} Gbps` : `${trim(bps / 1e6, 0)} Mbps`;
}

export const hz = (v: number) => (Math.abs(v - Math.round(v)) < 0.02 ? `${Math.round(v)} Hz` : `${v.toFixed(2)} Hz`);

export const short = (name: string) =>
  name.replace(/NVIDIA GeForce |NVIDIA |AMD Radeon |\(R\)|\(TM\)|Graphics$/g, "").trim();

/** "2024-05-24" as "24 May 2024". */
export const day = (iso: string) => {
  const [y, m, d] = iso.split("-").map(Number);
  const month = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split(" ")[m - 1];
  return month && d ? `${d} ${month} ${y}` : iso;
};

/** "1:16 PM" or "13:16", whichever this PC uses. */
export const clock = (unix: number) => new Date(unix * 1000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

/** What people type, and what it is called here. */
const ALSO: Record<string, string> = {
  vram: "video memory", ram: "memory", dimm: "memory", xmp: "running speed", expo: "running speed", mhz: "clock", temp: "temperature", temps: "temperature", heat: "temperature",
  ssd: "drive", hdd: "drive", disk: "drive", mobo: "motherboard", uefi: "bios", fps: "refresh rate", hertz: "refresh rate", monitor: "display", screen: "display", wifi: "wi-fi", lan: "ethernet", internet: "network",
  ip: "ip address", ping: "network", psu: "power", hags: "gpu scheduling", rebar: "resizable bar", sam: "resizable bar", hvci: "memory integrity", autostart: "start with windows", boot: "startup", mic: "microphone", gamepad: "controller", swap: "page file", pagefile: "page file",
};

/** Every typed word must appear somewhere. Higher is better, 0 is no match. */
export function match(query: string, name: string, rest = ""): number {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const n = name.toLowerCase();
  const all = `${n} ${rest.toLowerCase()}`;
  let points = 0;
  for (const w of words) {
    const other = ALSO[w];
    if (other && !n.includes(w) && all.includes(other)) {
      points += n.includes(other) ? 34 : 8;
      continue;
    }
    if (!all.includes(w)) return 0;
    points += n === w ? 60 : n.startsWith(w) ? 40 : new RegExp(`\\b${w.replace(/[^\w]/g, "\\$&")}`).test(n) ? 28 : n.includes(w) ? 16 : 6;
  }
  return points + Math.max(0, 12 - name.length / 6);
}
