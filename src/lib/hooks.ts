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

export function prefersReducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}
