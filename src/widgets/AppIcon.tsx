import type { AppMeta } from "../lib/native";

const TILE_COLORS = ["#3b6fd8", "#e0892b", "#2e9e5b", "#7c5cd6", "#d2496a", "#1f8a86", "#c9a227", "#4b5563"];

function colorFor(text: string): string {
  let hash = 0;
  for (const char of text) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return TILE_COLORS[hash % TILE_COLORS.length];
}

/** The app's real icon, or a colored letter tile when it has none. */
export default function AppIcon({ meta, size }: { meta: AppMeta | null; size: number }) {
  if (meta?.icon) {
    return <img src={meta.icon} width={size} height={size} alt="" draggable={false} className="block" />;
  }
  const name = meta?.name ?? "";
  return (
    <div
      aria-hidden="true"
      className="flex items-center justify-center font-semibold text-white"
      style={{
        width: size,
        height: size,
        borderRadius: size * 0.27,
        background: colorFor(name),
        fontSize: size * 0.42,
        boxShadow: "inset 0 1px 0 rgba(255,255,255,.3)",
      }}
    >
      {name.slice(0, 1).toUpperCase()}
    </div>
  );
}
