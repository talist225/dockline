import { useEffect, useState } from "react";
import { native, type AppMeta, type Snapshot } from "./native";

const EMPTY: Snapshot = { windows: [], active: null };

/** Live list of taskbar windows, pushed from Rust on every real change. */
export function useSnapshot(): Snapshot {
  const [snapshot, setSnapshot] = useState<Snapshot>(EMPTY);
  useEffect(() => {
    let alive = true;
    native.snapshot().then((first) => alive && setSnapshot(first)).catch(() => {});
    const unlisten = native.onWindowsChanged((next) => alive && setSnapshot(next));
    return () => {
      alive = false;
      void unlisten.then((stop) => stop());
    };
  }, []);
  return snapshot;
}

const metaCache = new Map<string, Promise<AppMeta>>();

function fallbackMeta(exe: string): AppMeta {
  const file = exe.split(/[\\/]/).pop() ?? exe;
  return { exe, name: file.replace(/\.exe$/i, "") || "אפליקציה", icon: null };
}

export function loadAppMeta(exe: string): Promise<AppMeta> {
  if (!exe) return Promise.resolve(fallbackMeta(exe));
  let pending = metaCache.get(exe);
  if (!pending) {
    pending = native.appMeta(exe).catch(() => fallbackMeta(exe));
    metaCache.set(exe, pending);
  }
  return pending;
}

/** App name and icon, cached for the whole session. */
export function useAppMeta(exe: string | undefined): AppMeta | null {
  const [meta, setMeta] = useState<AppMeta | null>(null);
  useEffect(() => {
    if (exe === undefined) {
      setMeta(null);
      return;
    }
    let alive = true;
    void loadAppMeta(exe).then((loaded) => alive && setMeta(loaded));
    return () => {
      alive = false;
    };
  }, [exe]);
  return meta;
}

/** Screen pixels per CSS pixel (1.25 at 125% scaling). Updates when the
 *  window moves to a monitor with another scale. */
export function useDevicePixelRatio(): number {
  const [dpr, setDpr] = useState(() => window.devicePixelRatio || 1);
  useEffect(() => {
    const query = window.matchMedia(`(resolution: ${dpr}dppx)`);
    const update = () => setDpr(window.devicePixelRatio || 1);
    query.addEventListener("change", update);
    return () => query.removeEventListener("change", update);
  }, [dpr]);
  return dpr;
}

/** Round a CSS length so it lands on whole screen pixels. */
export function snapPx(value: number, dpr = window.devicePixelRatio || 1): number {
  return Math.round(value * dpr) / dpr;
}

const iconCache = new Map<string, Promise<string | null>>();

/** The app's icon cut at exactly `px` screen pixels (null until it's ready,
 *  or when the app has none: then the small icon from app_meta stays). */
export function useAppIcon(exe: string | undefined, px: number): string | null {
  const [icon, setIcon] = useState<string | null>(null);
  useEffect(() => {
    if (!exe) {
      setIcon(null);
      return;
    }
    const size = Math.max(16, Math.min(256, Math.ceil(px)));
    const key = `${exe}|${size}`;
    let pending = iconCache.get(key);
    if (!pending) {
      pending = native.appIcon(exe, size).catch(() => null);
      iconCache.set(key, pending);
    }
    let alive = true;
    void pending.then((url) => alive && setIcon(url));
    return () => {
      alive = false;
    };
  }, [exe, px]);
  return icon;
}

export function prefersReducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}
