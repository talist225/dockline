import type { MouseEvent } from "react";
import { native, type TrayButton, type TrayIcon } from "../lib/native";
import { useTray } from "../lib/system";

/** Tell the app its icon was clicked, at the icon's center. */
function send(event: MouseEvent<HTMLElement>, id: string, button: TrayButton) {
  const rect = event.currentTarget.getBoundingClientRect();
  void native.trayClick(id, button, rect.left + rect.width / 2, rect.top + rect.height / 2);
}

/** One tray icon. Clicks go to its app, exactly as on the Windows taskbar. */
export function TrayIconButton({ icon, size }: { icon: TrayIcon; size: number }) {
  const label = icon.tip || icon.exe.split(/[\\/]/).pop() || "";
  return (
    <button
      type="button"
      title={icon.tip}
      aria-label={label}
      onClick={(e) => send(e, icon.id, "left")}
      onDoubleClick={(e) => send(e, icon.id, "double")}
      onContextMenu={(e) => {
        // The app's own menu, not the bar's.
        e.preventDefault();
        e.stopPropagation();
        send(e, icon.id, "right");
      }}
      onAuxClick={(e) => e.button === 1 && send(e, icon.id, "middle")}
      className="flex shrink-0 items-center justify-center rounded-md transition-colors hover:bg-white/[.12]"
      style={{ width: size + 10, height: size + 10 }}
    >
      {icon.icon ? (
        <img src={icon.icon} alt="" draggable={false} style={{ width: size, height: size }} />
      ) : (
        <span className="rounded bg-white/15 text-[9px] font-bold" style={{ width: size, height: size, lineHeight: `${size}px` }}>
          {label.slice(0, 1)}
        </span>
      )}
    </button>
  );
}

/**
 * Tray icons you chose to always see, plus a button for the rest.
 * `pinned` holds icon keys, in the order to show them.
 */
export function TrayWidget({ pinned }: { pinned: string[] }) {
  const icons = useTray();
  const shown = pinned.map((key) => icons.find((icon) => icon.key === key)).filter((icon): icon is TrayIcon => !!icon);
  const hiddenCount = icons.length - shown.length;
  if (icons.length === 0) return null;
  return (
    <div className="flex shrink-0 items-center gap-0.5">
      {hiddenCount > 0 && (
        <button
          type="button"
          aria-label={`עוד ${hiddenCount} סמלים`}
          title="סמלים נוספים"
          onClick={(e) => {
            const rect = e.currentTarget.getBoundingClientRect();
            void native.trayOverflow(rect.left + rect.width / 2, pinned);
          }}
          className="flex h-7 w-7 items-center justify-center rounded-md text-muted transition-colors hover:bg-white/[.12] hover:text-white"
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
            <circle cx="5" cy="12" r="1.8" />
            <circle cx="12" cy="12" r="1.8" />
            <circle cx="19" cy="12" r="1.8" />
          </svg>
        </button>
      )}
      {shown.map((icon) => (
        <TrayIconButton key={icon.id} icon={icon} size={16} />
      ))}
    </div>
  );
}
