import type { AppMeta } from "../lib/native";
import { useAppIcon, useDevicePixelRatio } from "../lib/hooks";

const TILE_COLORS = ["#3b6fd8", "#e0892b", "#2e9e5b", "#7c5cd6", "#d2496a", "#1f8a86", "#c9a227", "#4b5563"];

function colorFor(text: string): string {
  let hash = 0;
  for (const char of text) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return TILE_COLORS[hash % TILE_COLORS.length];
}

type Props = {
  meta: AppMeta | null;
  /** Size in CSS pixels at rest. */
  size: number;
  /** The most it ever grows (the dock's hover scale): the icon is cut for
   *  that size, so it stays sharp when it grows. */
  grow?: number;
  /** Fill the parent instead of a fixed size (the dock's growing face). */
  fill?: boolean;
};

/** The app's real icon, or a colored letter tile when it has none.
 *  Shows the small icon at once, then swaps in one cut at exactly the
 *  screen pixels it is drawn at, so the browser never stretches a bitmap. */
export default function AppIcon({ meta, size, grow = 1, fill = false }: Props) {
  const dpr = useDevicePixelRatio();
  const sharp = useAppIcon(meta?.icon ? meta.exe : undefined, size * grow * dpr);
  const box = fill ? { width: "100%", height: "100%" } : { width: size, height: size };
  const src = sharp ?? meta?.icon;
  if (src) {
    return <img src={src} style={box} alt="" draggable={false} decoding="async" className="block" />;
  }
  const name = meta?.name ?? "";
  return (
    <div
      aria-hidden="true"
      className="flex items-center justify-center font-semibold text-white"
      style={{
        ...box,
        borderRadius: "27%",
        background: colorFor(name),
        fontSize: size * 0.42,
        boxShadow: "inset 0 var(--hair, 1px) 0 rgba(255,255,255,.3)",
      }}
    >
      {name.slice(0, 1).toUpperCase()}
    </div>
  );
}
