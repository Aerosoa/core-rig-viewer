// CORE's own drawings: the logo and a picture of the PC.
import { useStore } from "./store";
import { mainGpu } from "./describe";

/** An open hexagon that reads as a C, around its core. */
export const Logo = ({ size = 20 }: { size?: number }) => (
  <svg viewBox="0 0 24 24" width={size} height={size} fill="none" aria-hidden="true">
    <path d="M19.4 7.7 12 3.4 4.6 7.7v8.6l7.4 4.3 7.4-4.3" stroke="var(--accent)" strokeWidth="2.7" strokeLinecap="round" strokeLinejoin="round" />
    <circle cx="12" cy="12" r="3" fill="var(--accent)" />
  </svg>
);

const screen = (x: number, y: number, w: number, h: number) => (
  <>
    <rect x={x} y={y} width={w} height={h} rx="5" fill="var(--rig-inside)" />
    <rect x={x + 4} y={y + 4} width={w - 8} height={h - 8} rx="2.5" fill="url(#screen)" />
    <path d={`M${x + 13} ${y + h * 0.7}l${w * 0.12}-${h * 0.13} ${w * 0.1} ${h * 0.08} ${w * 0.14}-${h * 0.25} ${w * 0.12} ${h * 0.13} ${w * 0.14}-${h * 0.2} ${w * 0.16} ${h * 0.09}`} fill="none" stroke="#fff" strokeOpacity="0.85" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
    <path d={`M${x + 13} ${y + h * 0.83}h${w - 26}`} stroke="#fff" strokeOpacity="0.28" strokeWidth="1.5" strokeLinecap="round" />
  </>
);

/** Shows only parts that were found: memory sticks in their slots, the graphics card, SSDs and drives. */
export function Rig() {
  const f = useStore((s) => s.facts);
  const slots = f.memory?.slots.slice(0, 8) ?? [];
  const card = mainGpu(f)?.kind === "discrete";
  const nvme = Math.min(2, f.storage?.drives.filter((d) => d.bus === "NVMe").length ?? 0);
  const sata = Math.min(3, f.storage?.drives.filter((d) => d.bus === "SATA").length ?? 0);
  const screens = f.displays?.list.length ?? 1;
  const part = { fill: "var(--rig-part)" };
  const lit = { fill: "var(--rig-lit)" };
  return (
    <svg viewBox="0 0 250 160" className="w-full" aria-hidden="true">
      <defs>
        <linearGradient id="screen" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#2b50c4" />
          <stop offset="1" stopColor="#4fb2f4" />
        </linearGradient>
      </defs>
      {f.overview?.laptop ? (
        <>
          {screen(45, 10, 160, 106)}
          <path d="M26 120h198l13 19a5 5 0 0 1-4 8H17a5 5 0 0 1-4-8z" fill="var(--rig-case)" stroke="var(--rig-line)" />
          <path d="M44 126h162M40 132h170" stroke="var(--rig-line)" strokeWidth="2.4" strokeLinecap="round" />
        </>
      ) : (
        <>
          {screens > 1 && <g opacity="0.45">{screen(22, 22, 116, 72)}</g>}
          <path d="M61 112h14v26H61z" fill="var(--rig-part)" />
          <rect x="36" y="137" width="64" height="6" rx="3" fill="var(--rig-case)" stroke="var(--rig-line)" />
          {screen(4, 38, 128, 78)}

          <path d="M160 143h14v5h-14zM218 143h14v5h-14z" {...part} />
          <rect x="149" y="9" width="97" height="135" rx="7" fill="var(--rig-case)" stroke="var(--rig-line)" />
          <rect x="155" y="15" width="74" height="103" rx="4" fill="var(--rig-inside)" />
          <rect x="155" y="122" width="74" height="16" rx="3" fill="var(--rig-inside)" />
          <path d="M235 21v96M240 21v96" stroke="var(--rig-line)" strokeWidth="1.8" strokeLinecap="round" strokeDasharray="1 4" />
          <circle cx="237.5" cy="130" r="2.6" {...lit} />
          <path d="M161 127h22M161 131h22" stroke="var(--rig-part)" strokeWidth="1.6" strokeLinecap="round" />
          {Array.from({ length: sata }, (_, i) => <rect key={i} x={211 - i * 13} y="125.5" width="10.5" height="9" rx="1.5" {...lit} opacity="0.75" />)}

          <rect x="160" y="20" width="53" height="78" rx="2.5" fill="var(--rig-board)" />
          <circle cx="179" cy="42" r="13" {...part} />
          {Array.from({ length: 7 }, (_, i) => <path key={i} d="M179 37.6c2.6-2.4 3.2-4.6 2.6-6.6" stroke="var(--rig-inside)" strokeWidth="1.5" strokeLinecap="round" fill="none" transform={`rotate(${i * 51.4} 179 42)`} />)}
          <circle cx="179" cy="42" r="3.4" {...lit} />
          {slots.map((s, i) => {
            const gap = Math.min(4.2, 15 / Math.max(slots.length, 1));
            return <rect key={i} x={196 + i * gap} y="28" width={gap * 0.62} height="29" rx="0.8" fill={s.filled ? "var(--rig-lit)" : "var(--rig-part)"} opacity={s.filled ? 1 : 0.45} />;
          })}
          {nvme > 0 && <rect x="165" y="61.5" width="26" height="4.4" rx="1" {...lit} opacity="0.8" />}
          {nvme > 1 && <rect x="165" y="91" width="26" height="4.4" rx="1" {...lit} opacity="0.8" />}
          {card && (
            <>
              <rect x="158" y="71" width="62" height="15" rx="2.5" {...part} />
              <path d="M164 81.5h40" stroke="var(--rig-lit)" strokeWidth="2" strokeLinecap="round" />
            </>
          )}
          {[22, 52, 82].map((y) => <rect key={y} x="221" y={y} width="5.5" height="27" rx="1.5" {...part} opacity="0.8" />)}
        </>
      )}
    </svg>
  );
}
