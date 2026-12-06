import type { DragEvent, MouseEvent, WheelEvent } from "react";
import { Menu } from "@tauri-apps/api/menu";
import AppIcon from "../widgets/AppIcon";
import { snapPx, useAppMeta } from "../lib/hooks";
import { native, type AppVolume } from "../lib/native";
import type { DockItem } from "./useDockItems";
import { closePopup, hoverEnd, hoverStart, showFolder } from "./previewHover";

export const DRAG_TYPE = "application/x-dock-item";

type Props = {
  item: DockItem;
  size: number;
  /** How much the icon grows under the pointer (config.dock.hoverScale). */
  grow: number;
  activeHwnd: number | null;
  leaving: boolean;
  /** Just launched from here, its window not up yet: bounce. */
  launching: boolean;
  onLaunch: (exe: string) => void;
  dropInto: boolean;
  onTogglePin: (exe: string) => void;
  onRenameFolder: (id: string) => void;
  onDissolveFolder: (id: string) => void;
  /** While Win is held: the number of its Win+number shortcut. */
  hint?: number;
};

function Indicator({ item }: { item: DockItem }) {
  const color = item.attention ? "#ffaa50" : "var(--dot-color)";
  if (item.focused && !item.attention) {
    return <div className="dock-indicator h-1 w-4 rounded-full" style={{ background: "var(--color-accent)" }} />;
  }
  const dots = item.kind === "folder" ? Math.min(item.windows.length, 1) : Math.min(item.windows.length, 3);
  return (
    <div className="dock-indicator flex h-1 gap-[3px]">
      {Array.from({ length: dots }, (_, i) => (
        <div key={i} className="h-1 w-1 rounded-full" style={{ background: color }} />
      ))}
    </div>
  );
}

/** A folder: up to four apps in a glass tile. Sized in percent, so it grows
 *  with the dock's face and every mini icon is cut for its real size. */
function FolderTile({ apps, size, grow }: { apps: string[]; size: number; grow: number }) {
  const mini = (size - 14) / 2;
  return (
    <div
      className="grid h-full w-full grid-cols-2 grid-rows-2"
      style={{
        gap: "7%",
        padding: "12%",
        borderRadius: "27%",
        background: "rgba(255,255,255,.12)",
        boxShadow: "inset 0 0 0 var(--hair, 1px) rgba(255,255,255,.1), inset 0 var(--hair, 1px) 0 rgba(255,255,255,.22)",
      }}
    >
      {apps.slice(0, 4).map((exe) => (
        <MiniIcon key={exe} exe={exe} size={mini} grow={grow} />
      ))}
    </div>
  );
}

function MiniIcon({ exe, size, grow }: { exe: string; size: number; grow: number }) {
  const meta = useAppMeta(exe);
  return <AppIcon meta={meta} size={size} grow={grow} fill />;
}

function anchorOf(event: MouseEvent): number {
  const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
  return box.left + box.width / 2;
}

/** Ctrl+wheel steps (points of volume). */
const VOLUME_STEP = 4;
/** Ctrl+wheel steps not sent yet, per app; and apps with a change on its way. */
const pendingVolume = new Map<string, number>();
const sendingVolume = new Set<string>();

function volumeLabel(name: string, volume: AppVolume | null): string {
  if (!volume) return `אין צליל מ-${name} כרגע`;
  return volume.muted ? `${name} · מושתק` : `${name} · ${volume.level}%`;
}

/** Hover a pinned app that isn't running: its name shows after a beat. */
const LABEL_DELAY = 350;
let labelTimer = 0;

export default function DockIcon({
  item,
  size,
  grow,
  activeHwnd,
  leaving,
  launching,
  onLaunch,
  dropInto,
  onTogglePin,
  onRenameFolder,
  onDissolveFolder,
  hint,
}: Props) {
  const meta = useAppMeta(item.kind === "app" ? item.exe || item.windows[0]?.exe || "" : undefined);
  const name = item.kind === "folder" ? item.folder?.name ?? "" : meta?.name ?? item.windows[0]?.title ?? "";
  const grown = snapPx(size * grow);
  const pressed = snapPx(size * Math.min(grow, 1.12));
  const allMinimized = item.windows.length > 0 && item.windows.every((w) => w.minimized);
  const label = item.kind === "app" && item.windows.length === 1 ? item.windows[0].title : name;

  const onClick = (event: MouseEvent) => {
    if (item.kind === "folder") {
      showFolder(anchorOf(event), item.folder);
      return;
    }
    closePopup();
    const { windows } = item;
    const launch = () => {
      if (!item.exe) return;
      onLaunch(item.exe);
      void native.launch(item.exe);
    };
    // Shift+click: always a new window, like the Windows taskbar.
    if (windows.length === 0 || event.shiftKey) {
      launch();
      return;
    }
    if (windows.length === 1) {
      void native.toggleWindow(windows[0].hwnd);
      return;
    }
    // Several windows: cycle through them in a stable order.
    const ordered = [...windows].sort((a, b) => a.hwnd - b.hwnd);
    const index = ordered.findIndex((w) => w.hwnd === activeHwnd);
    const next = index === -1 ? windows[0] : ordered[(index + 1) % ordered.length];
    void native.focusWindow(next.hwnd);
  };

  const onMouseUp = (event: MouseEvent) => {
    // Middle click: new window.
    if (event.button === 1 && item.exe) {
      onLaunch(item.exe);
      void native.launch(item.exe);
    }
  };

  // Wheel over an app: step through its windows (one window: up shows it,
  // down minimizes it).
  // Ctrl+wheel: this app's own volume, as in Windows' Volume Mixer. Steps
  // add up while a change is on its way, so a fast scroll is never lost.
  const nudgeAppVolume = (event: WheelEvent) => {
    const key = item.key;
    const anchor = anchorOf(event);
    pendingVolume.set(key, (pendingVolume.get(key) ?? 0) + (event.deltaY < 0 ? VOLUME_STEP : -VOLUME_STEP));
    const send = () => {
      const delta = pendingVolume.get(key) ?? 0;
      pendingVolume.delete(key);
      if (!delta) {
        sendingVolume.delete(key);
        return;
      }
      sendingVolume.add(key);
      native
        .nudgeAppVolume(item.exe, item.windows.map((w) => w.hwnd), delta)
        .then((volume) => native.popupLabel(anchor, volumeLabel(name, volume)))
        .catch(() => {})
        .finally(send);
    };
    if (!sendingVolume.has(key)) send();
  };

  const onWheel = (event: WheelEvent) => {
    const { windows } = item;
    if (item.kind !== "app") return;
    if (event.ctrlKey) {
      if (item.exe || windows.length > 0) nudgeAppVolume(event);
      return;
    }
    if (windows.length === 0) return;
    closePopup();
    if (windows.length === 1) {
      const only = windows[0];
      const showing = only.hwnd === activeHwnd && !only.minimized;
      if ((event.deltaY < 0) !== showing) void native.toggleWindow(only.hwnd);
      return;
    }
    const ordered = [...windows].sort((a, b) => a.hwnd - b.hwnd);
    const index = ordered.findIndex((w) => w.hwnd === activeHwnd);
    const step = event.deltaY > 0 ? 1 : -1;
    const next = ordered[(index + step + ordered.length) % ordered.length] ?? ordered[0];
    void native.focusWindow(next.hwnd);
  };

  const onContextMenu = async (event: MouseEvent) => {
    event.preventDefault();
    event.stopPropagation();
    const anchor = anchorOf(event);
    closePopup();
    if (item.kind === "folder" && item.folder) {
      const id = item.folder.id;
      const menu = await Menu.new({
        items: [
          { id: "name", text: name, enabled: false },
          { item: "Separator" },
          { id: "rename", text: "שינוי שם…", action: () => onRenameFolder(id) },
          { id: "dissolve", text: "פירוק התיקייה", action: () => onDissolveFolder(id) },
        ],
      });
      await menu.popup();
      return;
    }
    const windowItems =
      item.windows.length > 1
        ? [
            ...item.windows.map((w) => ({
              id: `focus-${w.hwnd}`,
              text: w.title.length > 48 ? `${w.title.slice(0, 47)}…` : w.title,
              action: () => void native.focusWindow(w.hwnd),
            })),
            { item: "Separator" as const },
          ]
        : [];
    const hwnds = item.windows.map((w) => w.hwnd);
    const volume = await native.appVolume(item.exe, hwnds).catch(() => null);
    const volumeItems = volume
      ? [
          {
            id: "mute",
            text: volume.muted ? "ביטול השתקה" : `השתקה (עוצמה ${volume.level}%)`,
            action: () =>
              void native.setAppMute(item.exe, hwnds, !volume.muted).then((next) => native.popupLabel(anchor, volumeLabel(name, next))),
          },
          { id: "volume-hint", text: "Ctrl + גלגלת משנה את העוצמה", enabled: false },
          { item: "Separator" as const },
        ]
      : [];
    const menu = await Menu.new({
      items: [
        { id: "name", text: name, enabled: false },
        { item: "Separator" },
        ...windowItems,
        ...volumeItems,
        { id: "new", text: "חלון חדש", enabled: Boolean(item.exe), action: () => void native.launch(item.exe) },
        {
          id: "pin",
          text: item.pinned ? "ביטול הצמדה" : "הצמדה ל-dock",
          enabled: Boolean(item.exe),
          action: () => onTogglePin(item.exe),
        },
        ...(item.windows.length > 0
          ? [
              { item: "Separator" as const },
              {
                id: "close",
                text: item.windows.length > 1 ? "סגירת כל החלונות" : "סגירת החלון",
                action: () => item.windows.forEach((w) => void native.closeWindow(w.hwnd)),
              },
            ]
          : []),
      ],
    });
    await menu.popup();
  };

  const draggable = item.kind === "folder" || Boolean(item.exe);
  const onDragStart = (event: DragEvent) => {
    closePopup();
    event.dataTransfer.setData(DRAG_TYPE, JSON.stringify({ key: item.key, exe: item.exe, kind: item.kind }));
    event.dataTransfer.effectAllowed = "move";
  };

  const tileClass = [
    "dock-tile",
    launching ? "dock-launching" : "",
    item.attention ? "dock-attention" : "",
    dropInto ? "dock-drop-into" : "",
  ].join(" ");

  return (
    <button
      type="button"
      aria-label={label}
      data-dock-icon
      data-dock-key={item.key}
      draggable={draggable}
      onDragStart={onDragStart}
      onClick={onClick}
      onMouseUp={onMouseUp}
      onContextMenu={onContextMenu}
      onWheel={onWheel}
      onMouseEnter={(event) => {
        window.clearTimeout(labelTimer);
        if (item.kind === "app" && item.windows.length > 0) {
          hoverStart(anchorOf(event), item.windows.map((w) => w.hwnd));
        } else if (name) {
          const anchor = anchorOf(event);
          labelTimer = window.setTimeout(() => void native.popupLabel(anchor, name), LABEL_DELAY);
        }
      }}
      onMouseLeave={() => {
        window.clearTimeout(labelTimer);
        if (item.kind === "app" && item.windows.length > 0) hoverEnd();
        else void native.popupHideSoon();
      }}
      className={`dock-item relative flex items-center justify-end gap-[5px] outline-none ${leaving ? "dock-leaving" : ""}`}
      style={{ ["--w" as string]: `${size}px` }}
    >
      <div
        className={tileClass}
        style={{
          width: size,
          height: size,
          opacity: allMinimized ? 0.55 : 1,
          borderRadius: size * 0.27,
          // Sizes of the face when hovered and pressed, on whole screen pixels.
          ["--rest" as string]: `${size}px`,
          ["--grown" as string]: `${grown}px`,
          ["--grown-shift" as string]: `${snapPx((size - grown) / 2)}px`,
          ["--pressed" as string]: `${pressed}px`,
          ["--pressed-shift" as string]: `${snapPx((size - pressed) / 2)}px`,
          ["--lift" as string]: `${snapPx(2)}px`,
        }}
      >
        <div className="dock-face">
          {item.kind === "folder" && item.folder ? (
            <FolderTile apps={item.folder.apps} size={size} grow={grow} />
          ) : (
            <AppIcon meta={meta} size={size} grow={grow} fill />
          )}
        </div>
      </div>
      <Indicator item={item} />
      {hint !== undefined && (
        <span className="dock-hint" aria-hidden="true">
          {hint}
        </span>
      )}
    </button>
  );
}
