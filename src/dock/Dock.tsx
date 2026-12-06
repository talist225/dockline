import { useEffect, useLayoutEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { native } from "../lib/native";
import { hasFiles, sendFiles } from "../lib/files";
import type { Config } from "../lib/config";
import { useEditMode, type Identity } from "../lib/bar";
import { snapPx, useDevicePixelRatio, useSnapshot } from "../lib/hooks";
import { barMenuHandler } from "../bars/BarMenu";
import Zone from "../bars/Zone";
import DockIcon, { DRAG_TYPE } from "./DockIcon";
import { useDockItems, type DockItem } from "./useDockItems";
import { dissolveFolder, dropInto, move, pin, renameFolder, unpin } from "./pinned";

const GAP = 8;
const SIDE_ROOM = 12; // window room on each side so a scaled edge icon isn't clipped
const LEAVE_MS = 220;
const LAUNCH_MAX_MS = 6000;
/** Wait before shrinking the window, so a closing icon can finish its exit. */
const SHRINK_DELAY_MS = LEAVE_MS + 60;

type Drop = { into: string } | { index: number } | null;
/** Files dragged in from Explorer: onto an app (open with it) or between icons (pin). */
type FileDrop = { open: string } | { index: number } | null;
/** Rest on a running app with files this long and its window comes forward. */
const RAISE_MS = 700;

/**
 * Keeps removed items on screen briefly so they can animate out, then
 * drops them for good. Each one has its own timer: later updates (a title
 * change, another window opening) must never cancel the removal, or an
 * invisible item would keep its space and leave a gap in the dock.
 */
function useLeavingItems(items: DockItem[]) {
  const [leaving, setLeaving] = useState<DockItem[]>([]);
  const previous = useRef<DockItem[]>(items);
  const timers = useRef(new Map<string, number>());

  useEffect(() => {
    const keys = new Set(items.map((i) => i.key));
    const gone = previous.current.filter((i) => !keys.has(i.key));
    previous.current = items;
    // Back before it finished leaving (a window reopened): stop the exit.
    for (const [key, timer] of timers.current) {
      if (keys.has(key)) {
        window.clearTimeout(timer);
        timers.current.delete(key);
      }
    }
    setLeaving((list) => {
      const kept = list.filter((i) => !keys.has(i.key));
      const fresh = gone.filter((g) => !kept.some((k) => k.key === g.key));
      return fresh.length === 0 && kept.length === list.length ? list : [...kept, ...fresh];
    });
    for (const item of gone) {
      if (timers.current.has(item.key)) continue;
      const timer = window.setTimeout(() => {
        timers.current.delete(item.key);
        setLeaving((list) => list.filter((i) => i.key !== item.key));
      }, LEAVE_MS);
      timers.current.set(item.key, timer);
    }
  }, [items]);

  useEffect(() => {
    const all = timers.current;
    return () => all.forEach((timer) => window.clearTimeout(timer));
  }, []);

  return leaving;
}

/** Apps just launched from the dock, until a window of theirs shows up. */
function useLaunching(items: DockItem[]) {
  const [launching, setLaunching] = useState<Set<string>>(new Set());
  useEffect(() => {
    if (launching.size === 0) return;
    const opened = items.filter((i) => i.windows.length > 0 && launching.has(i.exe)).map((i) => i.exe);
    if (opened.length > 0) {
      setLaunching((set) => {
        const next = new Set(set);
        opened.forEach((exe) => next.delete(exe));
        return next;
      });
    }
  }, [items, launching]);
  const start = (exe: string) => {
    setLaunching((set) => new Set(set).add(exe));
    // Some apps open no window (or reuse another one): stop bouncing anyway.
    window.setTimeout(() => {
      setLaunching((set) => {
        if (!set.has(exe)) return set;
        const next = new Set(set);
        next.delete(exe);
        return next;
      });
    }, LAUNCH_MAX_MS);
  };
  return { launching, start };
}

export default function Dock({ config, identity }: { config: Config; identity: Identity }) {
  const fullSnapshot = useSnapshot();
  const { editing, start } = useEditMode(config);
  const panelRef = useRef<HTMLDivElement>(null);
  const appsRef = useRef<HTMLDivElement>(null);
  const dpr = useDevicePixelRatio();
  // On whole screen pixels, so no icon edge lands between two of them.
  const icon = snapPx(config.dock.iconSize, dpr);
  const top = config.dock.position === "top";
  const [drop, setDrop] = useState<Drop>(null);

  useEffect(() => {
    document.documentElement.dataset.dockEdge = config.dock.position;
  }, [config.dock.position]);

  // "Only this monitor": show the windows that are on this dock's screen.
  const snapshot = useMemo(() => {
    if (config.dock.windowsFrom !== "monitor") return fullSnapshot;
    return { ...fullSnapshot, windows: fullSnapshot.windows.filter((w) => w.monitor === identity.monitor) };
  }, [fullSnapshot, config.dock.windowsFrom, identity.monitor]);

  const { items, pinned, setPinned } = useDockItems(snapshot);
  const leaving = useLeavingItems(items);
  const { launching, start: startLaunch } = useLaunching(items);
  const pinnedCount = pinned.length;
  const latest = useRef({ items, pinned });
  latest.current = { items, pinned };

  // Win+number (Rust watches the keys): act like a click on that icon.
  const [hints, setHints] = useState(false);
  useEffect(() => {
    const stops = [
      listen<boolean>("dock-hints", (event) => setHints(event.payload)),
      listen<{ index: number; newWindow: boolean }>("dock-activate", ({ payload }) => {
        const item = latest.current.items[payload.index];
        if (!item) return;
        if (payload.newWindow && item.exe) {
          startLaunch(item.exe);
          void native.launch(item.exe);
          return;
        }
        const el = appsRef.current?.querySelector<HTMLElement>(`[data-dock-key="${CSS.escape(item.key)}"]`);
        el?.click();
      }),
      // Programs and shortcuts dropped between the icons, resolved by Rust.
      listen<{ index: number; keys: string[] }>("dock-pin", ({ payload }) => {
        let next = latest.current.pinned;
        payload.keys.forEach((key, i) => {
          next = pin(next, key, payload.index + i);
        });
        setPinned(next);
      }),
    ];
    return () => stops.forEach((stop) => void stop.then((unlisten) => unlisten()));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Show leaving items where they were, fading out.
  const shown = useMemo(() => {
    const list: { item: DockItem; leaving: boolean }[] = items.map((item) => ({ item, leaving: false }));
    for (const item of leaving) list.push({ item, leaving: true });
    return list;
  }, [items, leaving]);

  const startCount = config.dock.zones.start.length;
  const endCount = config.dock.zones.end.length;

  // Tell Rust how wide the dock is, so it can center the window.
  useLayoutEffect(() => {
    const panel = panelRef.current;
    if (!panel) return;
    // Grow right away (new icons need the room); shrink a moment later, so
    // a leaving icon can fold away smoothly inside the current window.
    let sent = 0;
    let shrinkTimer = 0;
    // In whole screen pixels, with the same room on both sides, so the
    // centered panel (and every icon in it) starts on a whole pixel too.
    const measure = () => {
      const scale = window.devicePixelRatio || 1;
      const inner = Math.max(panel.scrollWidth, panel.getBoundingClientRect().width);
      return (Math.ceil(inner * scale) + 2 * Math.round(SIDE_ROOM * scale)) / scale;
    };
    const report = () => {
      const width = measure();
      window.clearTimeout(shrinkTimer);
      if (width >= sent) {
        sent = width;
        void invoke("set_dock_width", { width });
      } else {
        shrinkTimer = window.setTimeout(() => {
          sent = measure();
          void invoke("set_dock_width", { width: sent });
        }, SHRINK_DELAY_MS);
      }
    };
    report();
    const observer = new ResizeObserver(report);
    observer.observe(panel);
    return () => {
      observer.disconnect();
      window.clearTimeout(shrinkTimer);
    };
  }, [items.length, startCount, endCount, editing, icon, dpr]);

  // ---- drag to reorder, pin, or make folders ----
  const targetAt = (clientX: number, dragging: { key: string; kind: string }): Drop => {
    const icons = appsRef.current ? Array.from(appsRef.current.querySelectorAll<HTMLElement>("[data-dock-key]")) : [];
    const rtl = getComputedStyle(appsRef.current ?? document.body).direction === "rtl";
    for (const el of icons) {
      const key = el.dataset.dockKey ?? "";
      const box = el.getBoundingClientRect();
      const inner = box.width * 0.25;
      // Over the middle of another pinned icon: drop into it (folder).
      const target = items.find((i) => i.key === key);
      if (
        dragging.kind === "app" &&
        key !== dragging.key &&
        target?.pinned &&
        clientX > box.left + inner &&
        clientX < box.right - inner
      ) {
        return { into: key };
      }
    }
    const before = icons.filter((el) => {
      const box = el.getBoundingClientRect();
      const middle = box.left + box.width / 2;
      return rtl ? clientX < middle : clientX > middle;
    }).length;
    return { index: Math.min(before, pinnedCount) };
  };

  const readDrag = (event: DragEvent): { key: string; exe: string; kind: string } | null => {
    const raw = event.dataTransfer.getData(DRAG_TYPE);
    return raw ? (JSON.parse(raw) as { key: string; exe: string; kind: string }) : null;
  };

  // During dragover the data itself is hidden by the browser; remember it.
  const dragging = useRef<{ key: string; kind: string } | null>(null);

  const onDragOver = (event: DragEvent) => {
    if (!event.dataTransfer.types.includes(DRAG_TYPE) || !dragging.current) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    setDrop(targetAt(event.clientX, dragging.current));
  };

  const onDrop = (event: DragEvent) => {
    event.preventDefault();
    const data = readDrag(event);
    const target = dragging.current ? targetAt(event.clientX, dragging.current) : null;
    setDrop(null);
    dragging.current = null;
    if (!data || !target) return;
    if ("into" in target) {
      setPinned(dropInto(pinned, data.exe, target.into, Date.now().toString(36)));
    } else if (pinned.some((entry) => (typeof entry === "string" ? entry : `folder:${entry.id}`) === data.key)) {
      setPinned(move(pinned, data.key, target.index));
    } else if (data.exe) {
      setPinned(pin(pinned, data.exe, target.index));
    }
  };

  // ---- files from Explorer ----
  const [fileDrop, setFileDrop] = useState<FileDrop>(null);
  const raise = useRef({ key: "", timer: 0 });
  const stopRaise = () => {
    window.clearTimeout(raise.current.timer);
    raise.current = { key: "", timer: 0 };
  };

  /** The app icon under the pointer (its middle), if any. */
  const appAt = (clientX: number): { item: DockItem; center: number } | null => {
    const icons = appsRef.current ? Array.from(appsRef.current.querySelectorAll<HTMLElement>("[data-dock-key]")) : [];
    for (const el of icons) {
      const box = el.getBoundingClientRect();
      const edge = box.width * 0.18;
      if (clientX < box.left + edge || clientX > box.right - edge) continue;
      const item = items.find((i) => i.key === el.dataset.dockKey);
      if (item?.kind === "app" && item.exe) return { item, center: box.left + box.width / 2 };
    }
    return null;
  };

  const onFileOver = (event: DragEvent) => {
    event.preventDefault();
    event.stopPropagation();
    const hit = appAt(event.clientX);
    if (hit) {
      event.dataTransfer.dropEffect = "copy";
      if (!fileDrop || !("open" in fileDrop) || fileDrop.open !== hit.item.key) {
        setFileDrop({ open: hit.item.key });
        const { center } = hit;
        native
          .appMeta(hit.item.exe)
          .then((meta) => native.popupLabel(center, `פתיחה ב-${meta.name}`))
          .catch(() => {});
        stopRaise();
        const target = hit.item.windows[0];
        if (target) {
          // Like the Windows taskbar: rest on a running app and its window comes up.
          raise.current = { key: hit.item.key, timer: window.setTimeout(() => void native.focusWindow(target.hwnd), RAISE_MS) };
        }
      }
      return;
    }
    stopRaise();
    const index = targetAt(event.clientX, { key: "", kind: "file" });
    event.dataTransfer.dropEffect = "link";
    if (index && "index" in index && (!fileDrop || !("index" in fileDrop) || fileDrop.index !== index.index)) {
      setFileDrop(index);
      void native.popupHideSoon();
    }
  };

  const endFileDrag = () => {
    stopRaise();
    setFileDrop(null);
    void native.popupHideSoon();
  };

  const onFileDrop = (event: DragEvent) => {
    event.preventDefault();
    event.stopPropagation();
    const target = fileDrop;
    endFileDrag();
    if (!target) return;
    if ("open" in target) {
      const item = items.find((i) => i.key === target.open);
      if (item?.exe) sendFiles({ action: "open", key: item.exe }, event.dataTransfer.files);
    } else {
      sendFiles({ action: "pin", index: target.index }, event.dataTransfer.files);
    }
  };

  const togglePin = (exe: string) => {
    if (!exe) return;
    const isPinned = items.some((i) => i.pinned && (i.exe === exe || i.folder?.apps.includes(exe)));
    setPinned(isPinned ? unpin(pinned, exe) : pin(pinned, exe));
  };

  const hasStart = editing || startCount > 0;
  const hasEnd = editing || endCount > 0;
  const marker = <div className="dock-marker shrink-0 self-center rounded-full" style={{ width: 3, height: icon * 0.8, background: "var(--color-accent)" }} />;

  return (
    <div
      className={`flex h-full justify-center ${top ? "items-start" : "items-end"}`}
      onContextMenu={editing ? undefined : barMenuHandler(start)}
    >
      <div
        ref={panelRef}
        className={`glass flex px-3 ${top ? "items-start pt-[7px]" : "items-end pb-[7px]"}`}
        style={{
          gap: GAP,
          height: icon + 20,
          borderRadius: "var(--radius)",
          ["--glass-fill" as string]: "var(--dock-fill)",
        }}
      >
        {hasStart && (
          <Zone zone="dock.start" label="Dock · התחלה" align="center" config={config} editing={editing} className="self-center" />
        )}
        {hasStart && <div className="h-7 w-px shrink-0 self-center bg-white/15" />}

        <div
          ref={appsRef}
          onDragStartCapture={(event) => {
            const el = (event.target as HTMLElement).closest<HTMLElement>("[data-dock-key]");
            const item = items.find((i) => i.key === el?.dataset.dockKey);
            dragging.current = item ? { key: item.key, kind: item.kind } : null;
          }}
          onDragEnd={() => {
            dragging.current = null;
            setDrop(null);
          }}
          onDragOver={(event) => (hasFiles(event) ? onFileOver(event) : onDragOver(event))}
          onDragLeave={(event) => {
            if (event.currentTarget.contains(event.relatedTarget as Node)) return;
            setDrop(null);
            if (fileDrop) endFileDrag();
          }}
          onDrop={(event) => (hasFiles(event) ? onFileDrop(event) : onDrop(event))}
          className={`flex ${top ? "items-start" : "items-end"} ${editing ? "pointer-events-none opacity-40" : ""}`}
          style={{ gap: GAP }}
        >
          {items.length === 0 && leaving.length === 0 && (
            <span className="self-center px-4 text-[12px] text-muted">אין אפליקציות פתוחות</span>
          )}
          {shown.map(({ item, leaving: isLeaving }, index) => (
            <div key={item.key} className="contents">
              {index > 0 && shown[index - 1].item.pinned && !item.pinned && (
                <div aria-hidden="true" className="w-px shrink-0 self-center" style={{ height: icon * 0.6, background: "var(--glass-stroke)" }} />
              )}
              {((drop && "index" in drop && drop.index === index) || (fileDrop && "index" in fileDrop && fileDrop.index === index)) &&
                !isLeaving &&
                marker}
              <DockIcon
                item={item}
                size={icon}
                grow={config.dock.hoverScale}
                activeHwnd={snapshot.active}
                leaving={isLeaving}
                launching={launching.has(item.exe)}
                onLaunch={startLaunch}
                dropInto={
                  Boolean(drop && "into" in drop && drop.into === item.key) ||
                  Boolean(fileDrop && "open" in fileDrop && fileDrop.open === item.key)
                }
                hint={hints && !isLeaving && index < 10 ? (index + 1) % 10 : undefined}
                onTogglePin={togglePin}
                onRenameFolder={(id) => {
                  const folder = item.folder;
                  const name = window.prompt("שם התיקייה", folder?.name ?? "");
                  if (name !== null) setPinned(renameFolder(pinned, id, name));
                }}
                onDissolveFolder={(id) => setPinned(dissolveFolder(pinned, id))}
              />
            </div>
          ))}
          {((drop && "index" in drop && drop.index >= items.length) ||
            (fileDrop && "index" in fileDrop && fileDrop.index >= items.length)) &&
            marker}
        </div>

        {hasEnd && <div className="h-7 w-px shrink-0 self-center bg-white/15" />}
        {hasEnd && (
          <Zone zone="dock.end" label="Dock · סוף" align="center" config={config} editing={editing} className="self-center" />
        )}
      </div>
    </div>
  );
}
