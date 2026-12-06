import { useEffect, useState, type ReactNode } from "react";
import { native } from "../lib/native";
import { useAppMeta, useSnapshot } from "../lib/hooks";
import type { WidgetRef, WidgetType } from "../lib/config";
import AppIcon from "./AppIcon";
import { MediaWidget, NotificationsWidget, PerformanceWidget, SystemStatusWidget } from "./system";
import { TrayWidget } from "./tray";
import { pinnedTrayKeys } from "../lib/config";

export const timeFormat = new Intl.DateTimeFormat("he-IL", { hour: "2-digit", minute: "2-digit", hour12: false });
export const dateFormat = new Intl.DateTimeFormat("he-IL", { weekday: "long", day: "numeric", month: "long" });

/** Re-renders once a minute, on the minute. No per-second timer. */
export function useMinuteClock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let timer = 0;
    const tick = () => {
      setNow(new Date());
      timer = window.setTimeout(tick, 60_000 - (Date.now() % 60_000) + 50);
    };
    tick();
    const resync = () => {
      window.clearTimeout(timer);
      tick();
    };
    document.addEventListener("visibilitychange", resync);
    window.addEventListener("focus", resync);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", resync);
      window.removeEventListener("focus", resync);
    };
  }, []);
  return now;
}

export function StartWidget() {
  return (
    <button
      type="button"
      aria-label="תפריט התחלה"
      onClick={() => void native.openStart()}
      className="flex h-7 w-8 items-center justify-center rounded-lg transition-colors hover:bg-white/10"
    >
      <svg width="16" height="16" viewBox="0 0 22 22" aria-hidden="true">
        <rect x="2" y="2" width="8" height="8" rx="2.5" fill="var(--color-accent)" />
        <rect x="12" y="2" width="8" height="8" rx="2.5" fill="var(--color-accent)" opacity="0.7" />
        <rect x="2" y="12" width="8" height="8" rx="2.5" fill="var(--color-accent)" opacity="0.7" />
        <rect x="12" y="12" width="8" height="8" rx="2.5" fill="var(--color-accent)" opacity="0.45" />
      </svg>
    </button>
  );
}

export function SearchWidget() {
  return (
    <button
      type="button"
      onClick={() => void native.openSearch()}
      className="flex h-7 shrink-0 items-center gap-2 rounded-full border border-white/10 bg-white/5 ps-3 pe-4 text-[12px] text-muted transition-colors hover:bg-white/10"
    >
      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
        <circle cx="11" cy="11" r="7" />
        <path d="M20 20l-3.5-3.5" />
      </svg>
      חיפוש
    </button>
  );
}

export function ActiveWindowWidget() {
  const { windows, active } = useSnapshot();
  const current = windows.find((w) => w.hwnd === active);
  const meta = useAppMeta(current?.exe);
  if (!current) return <span className="text-[13px] text-muted">שולחן העבודה</span>;
  const name = meta?.name ?? "";
  const showTitle = current.title && current.title !== name;
  return (
    <div className="flex min-w-0 items-center gap-2">
      <AppIcon meta={meta} size={16} />
      <span className="shrink-0 text-[13px] font-semibold">{name}</span>
      {showTitle && <span className="truncate text-[13px] text-muted">{current.title}</span>}
    </div>
  );
}

export function ClockWidget({ showDate }: { showDate: boolean }) {
  const now = useMinuteClock();
  return (
    <div className="flex h-7 shrink-0 items-center gap-2.5 rounded-full border border-white/10 bg-white/[.07] px-3.5">
      {showDate && <span className="text-[12px] text-muted">{dateFormat.format(now)}</span>}
      {showDate && (
        <svg width="8" height="8" viewBox="0 0 8 8" aria-hidden="true">
          <path d="M4 0L8 4L4 8L0 4Z" fill="var(--color-accent)" />
        </svg>
      )}
      <span className="font-mono text-[13px] font-semibold tracking-wide">{timeFormat.format(now)}</span>
    </div>
  );
}

export function DividerWidget() {
  return <div className="mx-1 h-4 w-px shrink-0 bg-white/15" />;
}

export const WIDGET_TYPES: { type: WidgetType; label: string }[] = [
  { type: "start", label: "כפתור התחלה" },
  { type: "search", label: "חיפוש" },
  { type: "activeWindow", label: "חלון פעיל" },
  { type: "clock", label: "שעון" },
  { type: "media", label: "מדיה" },
  { type: "tray", label: "סמלי מגש" },
  { type: "systemStatus", label: "רשת, שמע וסוללה" },
  { type: "performance", label: "מעבד וזיכרון" },
  { type: "notifications", label: "התראות" },
  { type: "divider", label: "קו מפריד" },
];

export function widgetLabel(type: string): string {
  return WIDGET_TYPES.find((w) => w.type === type)?.label ?? type;
}

export function renderWidget(ref: WidgetRef): ReactNode {
  switch (ref.widget) {
    case "start":
      return <StartWidget />;
    case "search":
      return <SearchWidget />;
    case "activeWindow":
      return <ActiveWindowWidget />;
    case "clock":
      return <ClockWidget showDate={ref.options.showDate !== false} />;
    case "divider":
      return <DividerWidget />;
    case "media":
      return <MediaWidget showArtist={ref.options.showArtist !== false} />;
    case "systemStatus":
      return <SystemStatusWidget />;
    case "performance":
      return <PerformanceWidget showRam={ref.options.showRam !== false} />;
    case "notifications":
      return <NotificationsWidget />;
    case "tray":
      return <TrayWidget pinned={pinnedTrayKeys(ref)} />;
    default:
      return null;
  }
}
