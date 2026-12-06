import { useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { native, type Activity, type AiUsageSnapshot, type MediaInfo, type SystemColors, type SystemStatus, type TrayIcon } from "./native";

/**
 * One live value per window, shared by every widget that shows it.
 * Rust pushes changes; we only ask once, at the start.
 */
export function liveValue<T>(initial: T, event: string, load: () => Promise<T>) {
  let value = initial;
  let started = false;
  const subscribers = new Set<() => void>();
  const set = (next: T) => {
    value = next;
    subscribers.forEach((notify) => notify());
  };
  const start = () => {
    if (started) return;
    started = true;
    void listen<T>(event, (e) => set(e.payload));
    load().then(set).catch(() => {});
  };
  return {
    get: () => value,
    /** Show a change right away, before Rust confirms it. */
    set,
    subscribe: (notify: () => void) => {
      start();
      subscribers.add(notify);
      return () => subscribers.delete(notify);
    },
  };
}

const EMPTY_STATUS: SystemStatus = {
  cpu: 0,
  ram: 0,
  ramUsedGb: 0,
  ramTotalGb: 0,
  volume: null,
  muted: false,
  battery: null,
  network: { connected: true, kind: "none", name: null, signal: null },
};

export const mediaStore = liveValue<MediaInfo | null>(null, "media-changed", native.getMedia);
export const statusStore = liveValue<SystemStatus>(EMPTY_STATUS, "system-changed", native.getSystemStatus);

export const trayStore = liveValue<TrayIcon[]>([], "tray-changed", native.getTray);

const NO_ACTIVITY: Activity = { camera: [], microphone: [], copies: 0, copied: null };
export const activityStore = liveValue<Activity>(NO_ACTIVITY, "activity-changed", native.getActivity);

/** Camera and microphone in use, copies: live. */
export function useActivity(): Activity {
  return useSyncExternalStore(activityStore.subscribe, activityStore.get);
}

const NO_USAGE: AiUsageSnapshot = { providers: [] };
export const aiUsageStore = liveValue<AiUsageSnapshot>(NO_USAGE, "ai-usage-changed", native.getAiUsage);

/** AI plan usage (Claude Code, Codex), live. */
export function useAiUsage(): AiUsageSnapshot {
  return useSyncExternalStore(aiUsageStore.subscribe, aiUsageStore.get);
}

export function useTray(): TrayIcon[] {
  return useSyncExternalStore(trayStore.subscribe, trayStore.get);
}

export const colorsStore = liveValue<SystemColors | null>(null, "system-colors", native.getSystemColors);

/** Windows' light/dark mode and accent color, live. */
export function useSystemColors(): SystemColors | null {
  return useSyncExternalStore(colorsStore.subscribe, colorsStore.get);
}

export function useMedia(): MediaInfo | null {
  return useSyncExternalStore(mediaStore.subscribe, mediaStore.get);
}

export function useSystemStatus(): SystemStatus {
  return useSyncExternalStore(statusStore.subscribe, statusStore.get);
}

/** Change the volume by `delta` (scroll wheel, keys). Optimistic. */
export function nudgeVolume(delta: number) {
  const status = statusStore.get();
  if (status.volume === null) return;
  const level = Math.max(0, Math.min(100, status.volume + delta));
  statusStore.set({ ...status, volume: level, muted: level === 0 ? status.muted : false });
  void native.setVolume(level);
}

export function toggleMute() {
  const status = statusStore.get();
  statusStore.set({ ...status, muted: !status.muted });
  void native.setMute(!status.muted);
}

/** Calls `fn` at most once per `ms`, always ending with the last value. */
export function throttle<A extends unknown[]>(fn: (...args: A) => void, ms: number) {
  let last = 0;
  let timer = 0;
  let pending: A | null = null;
  return (...args: A) => {
    const now = Date.now();
    pending = args;
    if (now - last >= ms) {
      last = now;
      fn(...args);
      pending = null;
      return;
    }
    window.clearTimeout(timer);
    timer = window.setTimeout(() => {
      last = Date.now();
      if (pending) fn(...pending);
      pending = null;
    }, ms - (now - last));
  };
}
