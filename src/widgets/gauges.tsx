/** Usage colors: the accent while there is room, then amber, then red. */
export function usageColor(percent: number): string {
  if (percent >= 90) return "#ff5f57";
  if (percent >= 75) return "#ff9f43";
  return "var(--color-accent)";
}

/** Battery reads the other way round: low is the warning. */
export function batteryColor(percent: number, charging: boolean): string {
  if (charging) return "#34c759";
  if (percent <= 10) return "#ff5f57";
  if (percent <= 20) return "#ff9f43";
  return "var(--color-accent)";
}

const clamp = (value: number) => Math.max(0, Math.min(100, Number.isFinite(value) ? value : 0));

/** A small ring that fills to `value` percent (Muelle's usage ring). */
export function Gauge({ value, size = 15, color }: { value: number; size?: number; color?: string }) {
  const r = 7;
  const length = 2 * Math.PI * r;
  const filled = (clamp(value) / 100) * length;
  return (
    <svg className="gauge shrink-0" width={size} height={size} viewBox="0 0 18 18" aria-hidden="true">
      <circle className="gauge-track" cx="9" cy="9" r={r} />
      <circle
        className="gauge-arc"
        cx="9"
        cy="9"
        r={r}
        stroke={color ?? usageColor(value)}
        strokeDasharray={`${filled} ${length}`}
        transform="rotate(-90 9 9)"
        opacity={filled > 0 ? 1 : 0}
      />
    </svg>
  );
}

/** A thin usage bar. */
export function Meter({ value, color }: { value: number; color?: string }) {
  return (
    <div className="meter" role="presentation">
      <i style={{ width: `${clamp(value)}%`, background: color ?? usageColor(value) }} />
    </div>
  );
}
