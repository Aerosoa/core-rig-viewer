import type { KeyboardEvent } from "react";
import { send } from "./bridge";
import { Icon, type IconName } from "./icons";
import { Logo } from "./Rig";
import { go, SEVERITIES, store, useActive, useStore } from "./store";
import type { Cat, Severity } from "./types";
import { COLOR, cx, SEVERITY } from "./ui";

/** Round window buttons. Neutral until the pointer is over one. */
function WindowButtons() {
  const max = useStore((s) => s.maximized);
  const all = [
    { op: "close", label: "Close", d: "M4.6 4.6l4.8 4.8M9.4 4.6L4.6 9.4" },
    { op: "minimize", label: "Minimize", d: "M4.2 7h5.6" },
    { op: "maximize", label: max ? "Restore" : "Maximize", d: max ? "M4.6 5.8h3.6v3.6H4.6zM6.3 4.2h3.5v3.5" : "M4.6 4.6h4.8v4.8H4.6z" },
  ];
  return (
    <div className="no-drag in-bar -mx-2 flex gap-[7px] px-2">
      {all.map((b) => (
        <button
          key={b.op}
          type="button"
          tabIndex={-1}
          aria-label={b.label}
          title={b.label}
          onClick={() => send("window", { op: b.op })}
          className={cx("size-[15px] rounded-full bg-fill2 text-label2 transition-colors duration-150 hover:text-white active:brightness-85", b.op === "close" ? "hover:bg-red" : "hover:bg-solid")}
        >
          <svg viewBox="0 0 14 14" className="size-full" fill="none" stroke="currentColor" strokeWidth={1.25} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d={b.d} />
          </svg>
        </button>
      ))}
    </div>
  );
}

const NONE: { id: Cat; title: string }[] = [];
/** A little air before these. */
const NEW_GROUP = new Set<Cat>(["cpu", "displays", "system"]);

export function Sidebar() {
  const cats = useStore((s) => s.info?.categories ?? NONE);
  const page = useStore((s) => s.page);
  const waiting = useStore((s) => s.waiting);
  const admin = useStore((s) => s.info?.admin);
  const version = useStore((s) => s.info?.version);
  const focused = useStore((s) => s.focused);
  const found = useActive();

  const move = (e: KeyboardEvent<HTMLUListElement>) => {
    const d = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    const to = cats[cats.findIndex((c) => c.id === page) + d];
    if (!d || !to) return;
    e.preventDefault();
    go(to.id);
    e.currentTarget.querySelector<HTMLElement>(`[data-cat="${to.id}"]`)?.focus();
  };

  return (
    <nav aria-label="Categories" className="sidebar flex w-[238px] shrink-0 flex-col border-r border-hair tight:w-[78px]">
      <div className="drag flex h-[52px] shrink-0 items-center justify-between pr-4 pl-[18px] tight:justify-center tight:px-0">
        <WindowButtons />
        <span className="flex items-center gap-1.5 text-label2 tight:hidden" title={version && `CORE ${version}`}>
          <Logo size={16} />
          <span className="text-xs font-semibold tracking-[0.09em]">CORE</span>
        </span>
      </div>
      <ul className="min-h-0 flex-1 overflow-y-auto px-2.5 pb-3" onKeyDown={move}>
        {cats.map((c) => {
          const mine = found.filter((f) => f.category === c.id);
          const worst: Severity | undefined = SEVERITIES.find((s) => mine.some((f) => f.severity === s));
          const on = c.id === page;
          return (
            <li key={c.id} className={cx(NEW_GROUP.has(c.id) && "mt-3.5")}>
              <button
                type="button"
                data-cat={c.id}
                title={c.title}
                aria-current={on ? "page" : undefined}
                tabIndex={on ? 0 : -1}
                onClick={() => go(c.id)}
                className={cx(
                  "relative flex h-[32px] w-full items-center gap-2.5 rounded-[8px] px-2.5 text-left text-sm transition-colors duration-150 tight:justify-center",
                  on ? (focused ? "bg-solid text-white" : "bg-fill2 text-label") : "text-label hover:bg-fill",
                )}
              >
                <Icon name={c.id as IconName} className={on && focused ? "" : "text-accent"} />
                <span className="min-w-0 flex-1 truncate tight:sr-only">{c.title}</span>
                {waiting.includes(c.id) ? (
                  <Icon name="refresh" size={12} className="a-turn opacity-60" />
                ) : (
                  worst && (
                    <span className={cx("num flex h-[17px] min-w-[17px] items-center justify-center gap-1 rounded-full px-1.5 text-2xs font-medium tight:absolute tight:top-1 tight:right-2 tight:h-1.5 tight:min-w-0 tight:bg-transparent tight:p-0", on && focused ? "bg-white/22" : "bg-fill text-label2")} title={`${mine.length} to look at`}>
                      <span className="size-1.5 rounded-full" style={{ background: on && focused ? "#fff" : COLOR[SEVERITY[worst].tone] }} />
                      <span className="tight:sr-only">{mine.length}</span>
                    </span>
                  )
                )}
              </button>
            </li>
          );
        })}
      </ul>
      <div className="shrink-0 border-t border-hair p-2.5">
        {admin === false ? (
          <button type="button" onClick={() => store.set({ elevate: true })} title="Restart as administrator" className="flex w-full items-center gap-2.5 rounded-[8px] px-2 py-1.5 text-left transition-colors hover:bg-fill tight:justify-center">
            <Icon name="lock" className="text-label2" />
            <span className="min-w-0 tight:sr-only">
              <span className="block text-xs font-medium">Standard user</span>
              <span className="block text-2xs text-label2">Restart as administrator</span>
            </span>
          </button>
        ) : (
          admin && (
            <div title="Running as administrator" className="flex items-center gap-2.5 px-2 py-1.5 tight:justify-center">
              <Icon name="shield" className="text-green" />
              <span className="min-w-0 tight:sr-only">
                <span className="block text-xs font-medium">Administrator</span>
                <span className="block text-2xs text-label2">All sensors unlocked</span>
              </span>
            </div>
          )
        )}
      </div>
    </nav>
  );
}
