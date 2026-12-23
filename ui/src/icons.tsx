import type { ReactNode } from "react";

const dot = (x: number, y: number) => <path d={`M${x} ${y}v.01`} strokeWidth={2} />;

// CORE's own outline icons, drawn on a 20 × 20 grid with one line weight.
const PATHS = {
  overview: <><rect x="1.8" y="3.8" width="11.6" height="8.6" rx="1.7" /><path d="M5.2 15.8h4.8M7.6 12.4v3.4" /><rect x="15.2" y="3.8" width="3.2" height="12" rx="1.1" />{dot(16.8, 6.4)}</>,
  cpu: <><rect x="4.9" y="4.9" width="10.2" height="10.2" rx="2.3" /><rect x="7.9" y="7.9" width="4.2" height="4.2" rx=".9" /><path d="M7.6 4.9V2.6M12.4 4.9V2.6M7.6 17.4v-2.3M12.4 17.4v-2.3M4.9 7.6H2.6M4.9 12.4H2.6M17.4 7.6h-2.3M17.4 12.4h-2.3" /></>,
  gpu: <><path d="M2.1 3.6v13" /><path d="M2.1 5.6h14.4c.9 0 1.6.7 1.6 1.6v5c0 .9-.7 1.6-1.6 1.6H2.1" /><circle cx="7.3" cy="9.7" r="2.2" /><circle cx="13.3" cy="9.7" r="2.2" /><path d="M5.4 13.8v1.9h6v-1.9" /></>,
  memory: <><path d="M3.4 5.4h13.2c.8 0 1.4.6 1.4 1.4v1.3a1.2 1.2 0 0 0 0 2.4v3.3H2v-3.3a1.2 1.2 0 0 0 0-2.4V6.8c0-.8.6-1.4 1.4-1.4z" /><path d="M5.8 8.2v2.6M8.6 8.2v2.6M11.4 8.2v2.6M14.2 8.2v2.6" /></>,
  board: <><rect x="2.7" y="2.7" width="14.6" height="14.6" rx="2.6" /><rect x="5.7" y="5.7" width="4.7" height="4.7" rx="1" /><path d="M13.1 5.7v4.7M14.9 5.7v4.7M5.7 13.2h6.4M5.7 15h4" /></>,
  storage: <><path d="M5 4.6h10c.7 0 1.3.4 1.5 1.1l1.3 4.5v3.4c0 1-.8 1.8-1.8 1.8H4c-1 0-1.8-.8-1.8-1.8v-3.4l1.3-4.5C3.7 5 4.3 4.6 5 4.6z" /><path d="M2.4 10.5h15.2M5 13h3.6" />{dot(14.8, 13)}</>,
  displays: <><rect x="2.1" y="3.5" width="15.8" height="10.3" rx="1.9" /><path d="M7.3 16.8h5.4M10 13.8v3" /></>,
  network: <><circle cx="10" cy="10" r="7.4" /><ellipse cx="10" cy="10" rx="3.2" ry="7.4" /><path d="M3.3 7.3h13.4M3.3 12.7h13.4" /></>,
  power: <path d="M11.5 2.4 4.5 11.2h4.8l-.8 6.4 7-8.8h-4.8z" />,
  peripherals: <><path d="M3 12.6V10a7 7 0 0 1 14 0v2.6" /><rect x="2.8" y="11.4" width="3.5" height="5.4" rx="1.6" /><rect x="13.7" y="11.4" width="3.5" height="5.4" rx="1.6" /></>,
  system: <><path d="M2.8 5.4h7.3M14.5 5.4h2.7M2.8 10h2.3M9.5 10h7.7M2.8 14.6h6.3M13.5 14.6h3.7" /><circle cx="12.3" cy="5.4" r="2.1" /><circle cx="7.3" cy="10" r="2.1" /><circle cx="11.3" cy="14.6" r="2.1" /></>,
  search: <><circle cx="8.8" cy="8.8" r="5.4" /><path d="m12.9 12.9 4.1 4.1" /></>,
  refresh: <><path d="M16.5 10a6.5 6.5 0 1 1-1.9-4.6" /><path d="M16.7 2.6v3.5h-3.5" /></>,
  copy: <><rect x="7" y="7" width="10" height="10.4" rx="2.1" /><path d="M13.2 7V4.7c0-1.2-.9-2.1-2.1-2.1H5.1C3.9 2.6 3 3.5 3 4.7v6.2C3 12.1 3.9 13 5.1 13H7" /></>,
  sun: <><circle cx="10" cy="10" r="3.2" /><path d="M10 2.4v1.8M10 15.8v1.8M2.4 10h1.8M15.8 10h1.8M4.6 4.6l1.3 1.3M14.1 14.1l1.3 1.3M4.6 15.4l1.3-1.3M14.1 5.9l1.3-1.3" /></>,
  moon: <path d="M16.6 12.2A7 7 0 0 1 7.8 3.4a7 7 0 1 0 8.8 8.8z" />,
  auto: <><circle cx="10" cy="10" r="7" /><path d="M10 3a7 7 0 0 1 0 14z" fill="currentColor" stroke="none" /></>,
  panelRight: <><rect x="2.3" y="3.6" width="15.4" height="12.8" rx="2.5" /><path d="M12.3 3.6v12.8" /></>,
  panelBottom: <><rect x="2.3" y="3.6" width="15.4" height="12.8" rx="2.5" /><path d="M2.3 11.6h15.4" /></>,
  critical: <><path d="M6.9 2.6h6.2l4.3 4.3v6.2l-4.3 4.3H6.9l-4.3-4.3V6.9z" /><path d="M10 6.5v4.3" />{dot(10, 13.4)}</>,
  warning: <><path d="M8.6 3.6 2.3 14.4c-.6 1.1.1 2.3 1.3 2.3h12.8c1.2 0 1.9-1.2 1.3-2.3L11.4 3.6c-.6-1-2.2-1-2.8 0z" /><path d="M10 7.7v3.7" />{dot(10, 13.9)}</>,
  optimization: <><path d="M3.9 15.4a7.4 7.4 0 1 1 12.2 0" /><path d="m10.7 11 2.9-3.7" /><circle cx="10" cy="11.9" r="1.2" /></>,
  upgrade: <><circle cx="10" cy="10" r="7.3" /><path d="M10 13.5V6.8M7.1 9.5 10 6.6l2.9 2.9" /></>,
  okay: <><circle cx="10" cy="10" r="7.3" /><path d="m6.9 10.3 2.2 2.2 4.1-4.7" /></>,
  help: <><circle cx="10" cy="10" r="7.3" /><path d="M8 8.1a2 2 0 1 1 2.9 1.8c-.6.3-.9.7-.9 1.4" />{dot(10, 13.7)}</>,
  check: <path d="m4.4 10.6 3.6 3.7 7.6-8.6" />,
  x: <path d="m5.4 5.4 9.2 9.2M14.6 5.4l-9.2 9.2" />,
  right: <path d="m7.6 4.6 5.4 5.4-5.4 5.4" />,
  down: <path d="m4.6 7.6 5.4 5.4 5.4-5.4" />,
  arrow: <path d="M3.6 10h12.6M11.6 5.4l4.6 4.6-4.6 4.6" />,
  external: <><path d="M11.6 3.4h5v5M16.4 3.6l-6.7 6.7" /><path d="M14.8 11.6v3c0 1.1-.9 2-2 2H5.4c-1.1 0-2-.9-2-2V7.2c0-1.1.9-2 2-2h3" /></>,
  book: <path d="M10 5.4C8.6 4.2 6.6 3.7 3.4 3.7v11.4c3.2 0 5.2.5 6.6 1.7 1.4-1.2 3.4-1.7 6.6-1.7V3.7c-3.2 0-5.2.5-6.6 1.7zm0 0v11.4" />,
  terminal: <><rect x="2.3" y="3.6" width="15.4" height="12.8" rx="2.5" /><path d="m5.8 7.6 2.6 2.4-2.6 2.4M10.2 12.6h3.8" /></>,
  shield: <><path d="M10 2.4c1.9 1.4 4 2.1 6.4 2.2v4.8c0 4-2.5 6.7-6.4 8.2-3.9-1.5-6.4-4.2-6.4-8.2V4.6C6 4.5 8.1 3.8 10 2.4z" /><path d="m7.2 9.9 2 2 3.6-4.1" /></>,
  lock: <><rect x="4.5" y="8.8" width="11" height="8" rx="2.1" /><path d="M6.8 8.8V6.4a3.2 3.2 0 0 1 6.4 0v2.4" /></>,
  hidden: <><path d="m3 3 14 14" /><path d="M8.1 4.9c.6-.2 1.2-.3 1.9-.3 4 0 6.6 2.9 7.8 5.4a11 11 0 0 1-2.2 3M12.2 14.9c-.7.3-1.4.5-2.2.5-4 0-6.6-2.9-7.8-5.4a11 11 0 0 1 3.2-3.6" /></>,
  info: <><circle cx="10" cy="10" r="7.3" /><path d="M10 9.3v4.3" />{dot(10, 6.6)}</>,
  braces: <path d="M7.4 3.2C5.6 3.2 5 4 5 5.6v1.8C5 9 4.2 9.8 3 10c1.2.2 2 1 2 2.6v1.8c0 1.6.6 2.4 2.4 2.4M12.6 3.2c1.8 0 2.4.8 2.4 2.4v1.8c0 1.6.8 2.4 2 2.6-1.2.2-2 1-2 2.6v1.8c0 1.6-.6 2.4-2.4 2.4" />,
  list: <><path d="M7.4 5h9.4M7.4 10h9.4M7.4 15h9.4" />{dot(3.4, 5)}{dot(3.4, 10)}{dot(3.4, 15)}</>,
  save: <><path d="M10 12.4V2.9M6.8 6 10 2.8 13.2 6" /><path d="M6.4 8.4H5.2c-1 0-1.8.8-1.8 1.8v5.2c0 1 .8 1.8 1.8 1.8h9.6c1 0 1.8-.8 1.8-1.8v-5.2c0-1-.8-1.8-1.8-1.8h-1.2" /></>,
  undo: <><path d="M3.6 8.4h8.2a4.4 4.4 0 0 1 0 8.8H8" /><path d="M6.9 4.9 3.4 8.4l3.5 3.5" /></>,
  heat: <><path d="M12 11.3V4.6a2 2 0 1 0-4 0v6.7a3.7 3.7 0 1 0 4 0z" /><path d="M10 13.8V7.8" /></>,
  router: <><rect x="2.7" y="10.6" width="14.6" height="5.8" rx="1.9" />{dot(5.9, 13.5)}{dot(8.7, 13.5)}<path d="M13.6 10.6V6.2M11.2 4.6a3.5 3.5 0 0 1 4.8 0" /></>,
  output: <><path d="M3 7.8v4.4h2.8l4 3.4V4.4l-4 3.4z" /><path d="M12.8 7.6a3.4 3.4 0 0 1 0 4.8M15 5.4a6.6 6.6 0 0 1 0 9.2" /></>,
  input: <><rect x="7.3" y="2.5" width="5.4" height="9.2" rx="2.7" /><path d="M4.6 9.4a5.4 5.4 0 0 0 10.8 0M10 14.8v2.7" /></>,
  keyboard: <><rect x="1.8" y="5.1" width="16.4" height="9.8" rx="2.1" />{dot(4.9, 8.2)}{dot(7.4, 8.2)}{dot(10, 8.2)}{dot(12.6, 8.2)}{dot(15.1, 8.2)}<path d="M5.8 11.8h8.4" /></>,
  mouse: <><rect x="5.5" y="2.5" width="9" height="15" rx="4.5" /><path d="M10 5.6V8" /></>,
  camera: <><rect x="2.1" y="5.3" width="11" height="9.4" rx="2.1" /><path d="m13.1 9.1 4.6-2.7v7.2l-4.6-2.7" /></>,
  controller: <><path d="M6.4 5.6h7.2c2.6 0 4.2 2.4 4.6 6.2.2 2-.6 3.2-1.9 3.2-1.9 0-2.4-2.6-3.9-2.6H7.6c-1.5 0-2 2.6-3.9 2.6-1.3 0-2.1-1.2-1.9-3.2.4-3.8 2-6.2 4.6-6.2z" /><path d="M6.4 7.8v2.8M5 9.2h2.8" />{dot(12.6, 8.4)}{dot(14.2, 10)}</>,
  bluetooth: <path d="m5.8 6.6 8 6.6-3.8 3.4V3.4l3.8 3.4-8 6.6" />,
  usb: <><path d="M10 14.4V3.2M8.2 5 10 3.1 11.8 5M10 12.4c-2.8 0-4.2-.8-4.2-2.8M10 10.8c2.8 0 4.2-.8 4.2-2.8" /><circle cx="10" cy="15.9" r="1.4" /><circle cx="5.8" cy="8.4" r="1.1" /><rect x="13.1" y="5.7" width="2.2" height="2.2" rx=".3" /></>,
} satisfies Record<string, ReactNode>;

export type IconName = keyof typeof PATHS;

export function Icon({ name, size = 18, className = "", color }: { name: IconName; size?: number; className?: string; /** An exact color. */ color?: string }) {
  return (
    <svg viewBox="0 0 20 20" width={size} height={size} fill="none" stroke="currentColor" strokeWidth={size < 16 ? 1.7 : 1.45} strokeLinecap="round" strokeLinejoin="round" className={`shrink-0 ${className}`} style={color ? { color } : undefined} aria-hidden="true">
      {PATHS[name]}
    </svg>
  );
}
