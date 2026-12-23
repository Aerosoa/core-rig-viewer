// The only way out of this page: messages to the Rust side of CORE.
import type { Event } from "./types";

declare global {
  interface Window {
    ipc?: { postMessage(s: string): void };
    __first?: { theme: "auto" | "light" | "dark"; frosted: boolean };
    __core?: { reply(id: number, ok: boolean, v: unknown): void; event(e: Event): void };
  }
}

let next = 1;
let listener: (e: Event) => void = () => {};
const waiting = new Map<number, { ok(v: unknown): void; fail(e: Error): void }>();

window.__core = {
  reply(id, ok, v) {
    const w = waiting.get(id);
    waiting.delete(id);
    if (ok) w?.ok(v);
    else w?.fail(new Error(String(v)));
  },
  event: (e) => listener(e),
};

export const listen = (f: (e: Event) => void) => void (listener = f);

/** For commands that answer. */
export function call<T>(cmd: string, args: object = {}): Promise<T> {
  const id = next++;
  return new Promise<T>((ok, fail) => {
    waiting.set(id, { ok: ok as (v: unknown) => void, fail });
    window.ipc?.postMessage(JSON.stringify({ ...args, id, cmd }));
  });
}

/** For commands that do not. */
export function send(cmd: string, args: object = {}) {
  window.ipc?.postMessage(JSON.stringify({ ...args, id: next++, cmd }));
}
