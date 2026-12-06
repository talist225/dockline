import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { native, type Snapshot, type WindowInfo } from "../lib/native";
import { allPinnedApps, entryKey, normalize, type PinnedEntry, type PinnedFolder } from "./pinned";

export type DockItem = {
  /** Stable key: the exe path, `folder:<id>`, or a window id when the path is unknown. */
  key: string;
  kind: "app" | "folder";
  exe: string;
  pinned: boolean;
  /** Most recently used first. For folders: every window of its apps. */
  windows: WindowInfo[];
  focused: boolean;
  attention: boolean;
  folder?: PinnedFolder;
};

/**
 * Pinned entries first (apps and folders, in your order), then running apps
 * in the order they first opened. The order never jumps around when you
 * switch windows.
 */
export function useDockItems(snapshot: Snapshot) {
  const [pinned, setPinnedState] = useState<PinnedEntry[]>([]);
  const firstSeen = useRef(new Map<string, number>());

  useEffect(() => {
    native.getPinned().then((raw) => setPinnedState(normalize(raw))).catch(() => {});
    // Every dock (one per monitor) shows the same pinned apps.
    const unlisten = listen<unknown[]>("pinned-changed", (event) => setPinnedState(normalize(event.payload)));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);

  const setPinned = useCallback((next: PinnedEntry[]) => {
    setPinnedState(next);
    void native.setPinned(next);
  }, []);

  const items = useMemo<DockItem[]>(() => {
    const groups = new Map<string, WindowInfo[]>();
    for (const window of snapshot.windows) {
      const key = window.exe || `hwnd:${window.hwnd}`;
      if (!firstSeen.current.has(key)) firstSeen.current.set(key, firstSeen.current.size);
      const list = groups.get(key) ?? [];
      list.push(window);
      groups.set(key, list);
    }
    const active = snapshot.windows.find((w) => w.hwnd === snapshot.active);
    const activeKey = active ? active.exe || `hwnd:${active.hwnd}` : null;

    const appItem = (key: string, isPinned: boolean): DockItem => {
      const windows = groups.get(key) ?? [];
      return {
        key,
        kind: "app",
        exe: key.startsWith("hwnd:") ? "" : key,
        pinned: isPinned,
        windows,
        focused: key === activeKey,
        attention: windows.some((w) => w.attention),
      };
    };

    const pinnedItems = pinned.map((entry): DockItem => {
      if (typeof entry === "string") return appItem(entry, true);
      const windows = entry.apps.flatMap((app) => groups.get(app) ?? []);
      return {
        key: entryKey(entry),
        kind: "folder",
        exe: "",
        pinned: true,
        windows,
        focused: activeKey !== null && entry.apps.includes(activeKey),
        attention: windows.some((w) => w.attention),
        folder: entry,
      };
    });

    const inPinned = allPinnedApps(pinned);
    const running = [...groups.keys()]
      .filter((key) => !inPinned.has(key))
      .sort((a, b) => (firstSeen.current.get(a) ?? 0) - (firstSeen.current.get(b) ?? 0))
      .map((key) => appItem(key, false));
    return [...pinnedItems, ...running];
  }, [snapshot, pinned]);

  return { items, pinned, setPinned };
}
