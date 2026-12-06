import type { SystemColors } from "./native";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Material = "acrylic" | "solid";
export type MonitorMode = "all" | "primary";
export type WindowsFrom = "all" | "monitor";
export type BarEdge = "top" | "bottom";
export type WidgetType =
  | "start"
  | "search"
  | "activeWindow"
  | "clock"
  | "divider"
  | "media"
  | "systemStatus"
  | "performance"
  | "notifications"
  | "tray";

export type WidgetRef = {
  id: string;
  widget: WidgetType | string;
  options: Record<string, unknown>;
};

export type TopBarMode = "bar" | "collapsed";

/** The island's live activity: what it shows as it happens. */
export type LiveConfig = {
  /** A dot while an app uses the camera or the microphone. */
  privacy: boolean;
  /** Charging started or stopped. */
  power: boolean;
  /** Something was copied. */
  copy: boolean;
  /** The volume while it changes from the island. */
  volume: boolean;
  /** Come back for a moment when it stepped aside for a window. */
  peek: boolean;
};

export const DEFAULT_LIVE: LiveConfig = { privacy: true, power: true, copy: true, volume: true, peek: true };
export type HandleItem = "clock" | "date" | "media" | "status" | "performance" | "notifications" | "ai";
export const HANDLE_ITEMS: { id: HandleItem; label: string; hint: string }[] = [
  { id: "clock", label: "שעה", hint: "08:30" },
  { id: "date", label: "תאריך", hint: "שבת 5.12" },
  { id: "media", label: "מה מתנגן", hint: "מופיע רק בזמן ניגון" },
  { id: "status", label: "רשת, שמע וסוללה", hint: "גלגלת מעל הידית משנה עוצמה" },
  { id: "performance", label: "מעבד וזיכרון", hint: "עומס נוכחי" },
  { id: "notifications", label: "התראות", hint: "פעמון" },
  { id: "ai", label: "שימוש ב-AI", hint: "Claude, Codex: כמה מהמכסה נוצל" },
];
export type ThemeStyle = "glass" | "minimal" | "pro";
export type Appearance = "dark" | "light" | "auto";
export type AccentSource = "custom" | "windows";
export type BarStyle = "strip" | "islands";
/** "blur" was in 0.15.0-0.15.1; it now shows the fade. */
export type ShelfStyle = "fade" | "blur" | "off";

export type Config = {
  /** Windows' own taskbar space stays reserved; desktop icons never move. */
  keepDesktop: boolean;
  version: number;
  monitors: MonitorMode;
  theme: {
    style: ThemeStyle;
    /** Dark, light, or following Windows. */
    appearance: Appearance;
    /** The picked accent, or Windows' own (which can follow the wallpaper). */
    accentSource: AccentSource;
    accent: string;
    font: string;
    monoFont: string;
    radius: number;
    material: Material;
    barOpacity: number;
    dockOpacity: number;
  };
  topBar: {
    enabled: boolean;
    /** "collapsed": a small handle; hovering it opens a panel with everything. */
    mode: TopBarMode;
    /** What the collapsed handle shows, in order. */
    handleItems: HandleItem[];
    /** When the collapsed handle steps aside. */
    hideMode: "never" | "overlap" | "always";
    style: BarStyle;
    position: BarEdge;
    height: number;
    margin: number;
    zones: { start: WidgetRef[]; center: WidgetRef[]; end: WidgetRef[] };
    /** What the island shows as it happens. */
    live: LiveConfig;
  };
  dock: {
    /** Step aside: never, when a window covers the dock, or always. */
    hideMode: "never" | "overlap" | "always";
    enabled: boolean;
    position: BarEdge;
    iconSize: number;
    hoverScale: number;
    margin: number;
    windowsFrom: WindowsFrom;
    /** Win+1..9, Win+0 open the dock's apps. */
    shortcuts: boolean;
    /** What fills the strip the dock keeps at the screen edge, beside it. */
    shelf: ShelfStyle;
    zones: { start: WidgetRef[]; end: WidgetRef[] };
  };
  /** AI plan usage in the top bar. */
  aiUsage: {
    /** Which plans to follow, in order ("claude", "codex"). */
    providers: string[];
    /** What the island shows: the short window (5 hours) or the week. */
    islandWindow: "short" | "week";
  };
  /** A thin accent-coloured outline around the active window. */
  focusFrame: { enabled: boolean; thickness: number };
};

export type ZoneKey = "topBar.start" | "topBar.center" | "topBar.end" | "dock.start" | "dock.end";

export const ZONES: { key: ZoneKey; label: string }[] = [
  { key: "topBar.start", label: "שורה עליונה · התחלה" },
  { key: "topBar.center", label: "שורה עליונה · מרכז" },
  { key: "topBar.end", label: "שורה עליונה · סוף" },
  { key: "dock.start", label: "Dock · התחלה" },
  { key: "dock.end", label: "Dock · סוף" },
];

export function getZone(config: Config, key: ZoneKey): WidgetRef[] {
  switch (key) {
    case "topBar.start":
      return config.topBar.zones.start;
    case "topBar.center":
      return config.topBar.zones.center;
    case "topBar.end":
      return config.topBar.zones.end;
    case "dock.start":
      return config.dock.zones.start;
    case "dock.end":
      return config.dock.zones.end;
  }
}

/** Returns a new config with one zone replaced. */
export function setZone(config: Config, key: ZoneKey, items: WidgetRef[]): Config {
  const next = structuredClone(config);
  switch (key) {
    case "topBar.start":
      next.topBar.zones.start = items;
      break;
    case "topBar.center":
      next.topBar.zones.center = items;
      break;
    case "topBar.end":
      next.topBar.zones.end = items;
      break;
    case "dock.start":
      next.dock.zones.start = items;
      break;
    case "dock.end":
      next.dock.zones.end = items;
      break;
  }
  return next;
}

/** Move a widget to another zone (or another spot in the same zone). */
export function moveWidget(config: Config, from: ZoneKey, id: string, to: ZoneKey, index: number): Config {
  const source = getZone(config, from);
  const moving = source.find((w) => w.id === id);
  if (!moving) return config;
  const sourceIndex = source.indexOf(moving);
  let next = setZone(config, from, source.filter((w) => w.id !== id));
  const target = [...getZone(next, to)];
  const insertAt = from === to && sourceIndex < index ? index - 1 : index;
  target.splice(Math.max(0, Math.min(insertAt, target.length)), 0, moving);
  next = setZone(next, to, target);
  return next;
}

export function removeWidget(config: Config, zone: ZoneKey, id: string): Config {
  return setZone(config, zone, getZone(config, zone).filter((w) => w.id !== id));
}

export function addWidget(config: Config, zone: ZoneKey, widget: WidgetType): Config {
  const defaults: Partial<Record<WidgetType, Record<string, unknown>>> = {
    clock: { showDate: true },
    media: { showArtist: true },
    performance: { showRam: true },
    tray: { pinned: [] },
  };
  const options: Record<string, unknown> = { ...(defaults[widget] ?? {}) };
  const item: WidgetRef = { id: `${widget}-${Date.now().toString(36)}`, widget, options };
  return setZone(config, zone, [...getZone(config, zone), item]);
}

export function updateWidgetOptions(config: Config, zone: ZoneKey, id: string, options: Record<string, unknown>): Config {
  return setZone(
    config,
    zone,
    getZone(config, zone).map((w) => (w.id === id ? { ...w, options: { ...w.options, ...options } } : w)),
  );
}

export const saveConfig = (config: Config) => invoke<void>("set_config", { config });

/** Live settings: updates whenever config.json changes (here or by hand). */
export function useConfig(): Config | null {
  const [config, setConfig] = useState<Config | null>(null);
  useEffect(() => {
    let alive = true;
    invoke<Config>("get_config").then((c) => alive && setConfig(c)).catch(() => {});
    const unlisten = listen<Config>("config-changed", (e) => alive && setConfig(e.payload));
    return () => {
      alive = false;
      void unlisten.then((stop) => stop());
    };
  }, []);
  return config;
}

function quoteFont(name: string): string {
  return /^[\w-]+$/.test(name) ? name : `"${name.replace(/"/g, "")}"`;
}

/**
 * Push the theme into CSS variables; every component reads those.
 * `blurActive` says whether Windows acrylic really is behind the top bar.
 */
/** Light right now? (The settings window always stays dark.) */
export function isLight(config: Config, colors: SystemColors | null): boolean {
  const appearance = config.theme.appearance ?? "dark";
  return appearance === "light" || (appearance === "auto" && !!colors?.light);
}

/** The accent to draw with, from the picked color or from Windows. */
export function effectiveAccent(config: Config, colors: SystemColors | null, light: boolean): string {
  if (config.theme.accentSource === "windows" && colors) return light ? colors.accentOnLight : colors.accentOnDark;
  return config.theme.accent;
}

/** Dark text on a light accent, white on a dark one (WCAG relative luminance). */
export function onAccent(hex: string): string {
  const m = /^#?([0-9a-f]{6})/i.exec(hex);
  if (!m) return "#100e22";
  const n = parseInt(m[1], 16);
  const channel = (v: number) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  const luminance = 0.2126 * channel(n >> 16) + 0.7152 * channel((n >> 8) & 255) + 0.0722 * channel(n & 255);
  // Contrast against near-black vs white: pick the larger.
  return (luminance + 0.05) / 0.0545 >= 1.05 / (luminance + 0.05) ? "#100e22" : "#ffffff";
}

export function applyTheme(config: Config, blurActive: boolean, colors: SystemColors | null = null) {
  const root = document.documentElement.style;
  const t = config.theme;
  const settingsWindow = document.documentElement.dataset.window === "settings";
  const light = !settingsWindow && isLight(config, colors);
  const accent = effectiveAccent(config, colors, light);
  root.setProperty("--color-accent", accent);
  root.setProperty("--on-accent", onAccent(accent));
  if (light) document.documentElement.dataset.light = "";
  else delete document.documentElement.dataset.light;
  root.setProperty("--font-ui", `${quoteFont(t.font)}, "Segoe UI", system-ui, sans-serif`);
  root.setProperty("--font-mono", `${quoteFont(t.monoFont)}, Consolas, monospace`);
  root.setProperty("--radius", `${t.radius}px`);
  // Without real blur behind it, a see-through bar is hard to read.
  const reduce = window.matchMedia("(prefers-reduced-transparency: reduce)").matches;
  const barAlpha = reduce ? 1 : blurActive ? t.barOpacity : Math.max(t.barOpacity, 0.88);
  const dockAlpha = reduce ? 1 : t.dockOpacity;
  root.setProperty("--bar-fill", light ? `rgba(246, 245, 250, ${barAlpha})` : `rgba(20, 21, 25, ${barAlpha})`);
  root.setProperty("--dock-fill", light ? `rgba(248, 247, 252, ${dockAlpha})` : `rgba(20, 21, 25, ${dockAlpha})`);
  root.setProperty("--dock-icon", `${config.dock.iconSize}px`);
  root.setProperty("--dock-hover-scale", String(config.dock.hoverScale));
  document.documentElement.dataset.material = t.material;
  document.documentElement.dataset.style = t.style ?? "glass";
}

/** The first tray widget anywhere, with its zone (for "always show" choices). */
export function findWidget(config: Config, widget: WidgetType): { zone: ZoneKey; ref: WidgetRef } | null {
  for (const { key } of ZONES) {
    const ref = getZone(config, key).find((w) => w.widget === widget);
    if (ref) return { zone: key, ref };
  }
  return null;
}

export function pinnedTrayKeys(ref: WidgetRef | undefined): string[] {
  const value = ref?.options.pinned;
  return Array.isArray(value) ? value.filter((v): v is string => typeof v === "string") : [];
}
