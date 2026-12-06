import { useEffect, useState } from "react";
import type { Config } from "../lib/config";
import { native } from "../lib/native";
import { snapPx, useAppMeta, useDevicePixelRatio } from "../lib/hooks";
import AppIcon from "../widgets/AppIcon";

const MAX_ICONS = 7;

function PreviewIcon({ exe, size, grow }: { exe: string; size: number; grow: number }) {
  const meta = useAppMeta(exe);
  const grown = snapPx(size * grow);
  const pressed = snapPx(size * Math.min(grow, 1.12));
  return (
    <div data-dock-icon className="dock-item relative flex items-center justify-end" title={meta?.name ?? ""}>
      <div
        className="dock-tile"
        style={{
          width: size,
          height: size,
          ["--rest" as string]: `${size}px`,
          ["--grown" as string]: `${grown}px`,
          ["--grown-shift" as string]: `${snapPx((size - grown) / 2)}px`,
          ["--pressed" as string]: `${pressed}px`,
          ["--pressed-shift" as string]: `${snapPx((size - pressed) / 2)}px`,
          ["--lift" as string]: `${snapPx(2)}px`,
        }}
      >
        <div className="dock-face">
          <AppIcon meta={meta} size={size} grow={grow} fill />
        </div>
      </div>
    </div>
  );
}

/** The dock as it will look: your pinned apps at the chosen size, radius
 *  and hover growth, drawn with the dock's own classes. Hover it to try. */
export default function DockPreview({ config }: { config: Config }) {
  const dpr = useDevicePixelRatio();
  const [apps, setApps] = useState<string[]>([]);
  useEffect(() => {
    native
      .getPinned()
      .then((raw) => setApps(raw.filter((entry): entry is string => typeof entry === "string").slice(0, MAX_ICONS)))
      .catch(() => {});
  }, []);

  const size = snapPx(config.dock.iconSize, dpr);
  const grow = config.dock.hoverScale;
  const room = Math.ceil(size * (grow - 1)) + 16;

  return (
    <div className="settings-stage" style={{ paddingTop: room }} aria-label="תצוגה מקדימה של ה-dock">
      {apps.length === 0 ? (
        <p className="m-0 pb-6 text-[13px] text-muted">הצמידו אפליקציות ל-dock כדי לראות אותן כאן.</p>
      ) : (
        <div
          className="glass flex items-end px-3 pb-[7px]"
          style={{ gap: 8, height: size + 20, borderRadius: "var(--radius)", ["--glass-fill" as string]: "var(--dock-fill)" }}
        >
          {apps.map((exe) => (
            <PreviewIcon key={exe} exe={exe} size={size} grow={grow} />
          ))}
        </div>
      )}
    </div>
  );
}
