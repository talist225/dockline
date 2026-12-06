import { useEffect, useRef, useSyncExternalStore } from "react";
import { DEFAULT_LIVE, type Config } from "../lib/config";
import { native, type ActivityUser } from "../lib/native";
import { activityStore, statusStore, useActivity, useSystemStatus } from "../lib/system";
import { VolumeIcon } from "../widgets/icons";
import { batteryColor, Gauge, Meter } from "../widgets/gauges";

/**
 * The island's live activity, like the iPhone's Dynamic Island: for a
 * moment it shows what just happened (a copy, the charger, the volume, an
 * app turning on the camera) instead of its items, then goes back. While
 * an app uses the camera or the microphone a dot stays on it.
 */

export type LiveEvent =
  | { kind: "copy"; what: string }
  | { kind: "power"; charging: boolean }
  | { kind: "volume" }
  | { kind: "privacy"; device: "camera" | "microphone"; name: string };

/** How long each one stays (ms). */
const SHOW_FOR: Record<LiveEvent["kind"], number> = { copy: 1800, power: 3000, volume: 1500, privacy: 3500 };

type Shown = { event: LiveEvent; id: number };

let shown: Shown | null = null;
let nextId = 0;
let timer = 0;
const subscribers = new Set<() => void>();

function notify() {
  subscribers.forEach((fn) => fn());
}

/** Show `event` in the island now (it replaces whatever was showing). */
export function announce(event: LiveEvent) {
  window.clearTimeout(timer);
  // The same kind again (the volume while it keeps moving) updates in place.
  shown = shown && shown.event.kind === event.kind ? { event, id: shown.id } : { event, id: ++nextId };
  notify();
  const ms = SHOW_FOR[event.kind];
  timer = window.setTimeout(() => {
    shown = null;
    notify();
  }, ms);
  // The volume changes under the mouse, so the island is showing anyway.
  if (event.kind !== "volume") void native.islandPeek(ms + 300).catch(() => {});
}

export function useLiveEvent(): Shown | null {
  return useSyncExternalStore(
    (fn) => {
      subscribers.add(fn);
      return () => subscribers.delete(fn);
    },
    () => shown,
  );
}

export function liveOf(config: Config) {
  return { ...DEFAULT_LIVE, ...config.topBar.live };
}

/** "MSTeams_8wekyb3d8bbwe" -> "MSTeams", "Microsoft.WindowsCamera_..." -> "WindowsCamera". */
export function packageName(family: string) {
  const name = family.split("_")[0] ?? family;
  return name.split(".").pop() || name;
}

async function nameOf(user: ActivityUser): Promise<string> {
  if (user.exe) {
    try {
      const meta = await native.appMeta(user.exe);
      if (meta.name) return meta.name;
    } catch {
      // Fall back to the file name.
    }
    return (user.exe.split("\\").pop() ?? user.exe).replace(/\.exe$/i, "");
  }
  return user.package ? packageName(user.package) : "";
}

const key = (user: ActivityUser) => user.exe ?? user.package ?? "";

/** Turn changes in Windows' state into island events. Once per island. */
export function useLiveWatchers(config: Config) {
  const live = liveOf(config);
  const settings = useRef(live);
  settings.current = live;

  useEffect(() => {
    let previous = activityStore.get();
    let started = false;
    const onActivity = () => {
      const next = activityStore.get();
      const before = previous;
      previous = next;
      // The first reading is how things are, not something that happened.
      if (!started) {
        started = true;
        return;
      }
      const wants = settings.current;
      if (wants.copy && next.copies > before.copies && next.copied) {
        announce({ kind: "copy", what: next.copied });
      }
      if (wants.privacy) {
        for (const device of ["camera", "microphone"] as const) {
          const known = new Set(before[device].map(key));
          const fresh = next[device].find((user) => !known.has(key(user)));
          if (fresh) void nameOf(fresh).then((name) => announce({ kind: "privacy", device, name }));
        }
      }
    };
    const stop = activityStore.subscribe(onActivity);
    return () => void stop();
  }, []);

  useEffect(() => {
    let charging = statusStore.get().battery?.charging ?? null;
    const onStatus = () => {
      const battery = statusStore.get().battery;
      if (!battery) return;
      if (charging !== null && battery.charging !== charging && settings.current.power) {
        announce({ kind: "power", charging: battery.charging });
      }
      charging = battery.charging;
    };
    const stop = statusStore.subscribe(onStatus);
    return () => void stop();
  }, []);
}

/** A dot for each device in use, like macOS's: green camera, orange microphone. */
export function PrivacyDots({ config }: { config: Config }) {
  const activity = useActivity();
  if (!liveOf(config).privacy) return null;
  const camera = activity.camera.length > 0;
  const microphone = activity.microphone.length > 0;
  if (!camera && !microphone) return null;
  return (
    <span className="flex items-center gap-1" aria-label="מצלמה או מיקרופון בשימוש">
      {camera && <i className="privacy-dot" data-device="camera" title="המצלמה בשימוש" />}
      {microphone && <i className="privacy-dot" data-device="microphone" title="המיקרופון בשימוש" />}
    </span>
  );
}

function ClipboardIcon() {
  return (
    <svg width={14} height={14} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="8" y="3" width="8" height="4" rx="1.5" />
      <path d="M16 5h1.5A1.5 1.5 0 0 1 19 6.5v13a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 19.5v-13A1.5 1.5 0 0 1 6.5 5H8" />
      <path d="m9 14 2 2 4-4" />
    </svg>
  );
}

function BoltIcon({ color }: { color: string }) {
  return (
    <svg width={13} height={13} viewBox="0 0 24 24" fill={color} aria-hidden="true">
      <path d="M13.2 2 4.5 13.6h6.1L9.8 22l8.7-11.6h-6.1L13.2 2Z" />
    </svg>
  );
}

const COPIED: Record<string, string> = {
  text: "הועתק טקסט",
  image: "הועתקה תמונה",
  files: "הועתקו קבצים",
};

function PowerView({ charging }: { charging: boolean }) {
  const battery = useSystemStatus().battery;
  const percent = battery?.percent ?? 0;
  const color = batteryColor(percent, charging);
  return (
    <>
      {charging && <BoltIcon color={color} />}
      <span className="text-[12px] font-medium">{charging ? "בטעינה" : "על סוללה"}</span>
      <span className="island-value text-[12.5px]" dir="ltr">
        {percent}%
      </span>
      <Gauge value={percent} color={color} />
    </>
  );
}

function VolumeView() {
  const { volume, muted } = useSystemStatus();
  const level = muted ? 0 : (volume ?? 0);
  return (
    <>
      <VolumeIcon volume={volume} muted={muted} size={14} />
      <span className="w-[92px]" dir="ltr">
        <Meter value={level} color="var(--color-ink)" />
      </span>
      <span className="island-value w-[30px] text-[12.5px]" dir="ltr">
        {level}%
      </span>
    </>
  );
}

/** What the island shows for an event. */
export function LiveView({ event }: { event: LiveEvent }) {
  switch (event.kind) {
    case "copy":
      return (
        <>
          <ClipboardIcon />
          <span className="text-[12px] font-medium">{COPIED[event.what] ?? "הועתק"}</span>
        </>
      );
    case "power":
      return <PowerView charging={event.charging} />;
    case "volume":
      return <VolumeView />;
    case "privacy":
      return (
        <>
          <i className="privacy-dot" data-device={event.device} />
          <span className="text-[12px] font-medium">{event.device === "camera" ? "המצלמה פועלת" : "המיקרופון פועל"}</span>
          {event.name && <span className="max-w-[120px] truncate text-[12px] text-muted">{event.name}</span>}
        </>
      );
  }
}
