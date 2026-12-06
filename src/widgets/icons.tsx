import type { SystemStatus } from "../lib/native";

type IconProps = { size?: number };

const stroke = {
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 2,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
};

/** Wi-Fi arcs lit by signal strength; ethernet plug; or offline mark. */
export function NetworkIcon({ network, size = 15 }: IconProps & { network: SystemStatus["network"] }) {
  if (network.kind === "ethernet") {
    return (
      <svg width={size} height={size} viewBox="0 0 24 24" {...stroke} aria-hidden="true">
        <rect x="3" y="3" width="18" height="13" rx="2" />
        <path d="M8 16v3M16 16v3M12 16v5M7 8h10" />
      </svg>
    );
  }
  if (network.kind === "none" || !network.connected) {
    return (
      <svg width={size} height={size} viewBox="0 0 24 24" {...stroke} aria-hidden="true">
        <path d="M2 8.5a15 15 0 0 1 20 0" opacity=".35" />
        <path d="M5.5 12.5a10 10 0 0 1 13 0" opacity=".35" />
        <path d="M4 4l16 16" />
      </svg>
    );
  }
  const signal = network.signal ?? 100;
  const lit = signal >= 70 ? 3 : signal >= 40 ? 2 : 1;
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" {...stroke} aria-hidden="true">
      <path d="M2 8.5a15 15 0 0 1 20 0" opacity={lit >= 3 ? 1 : 0.3} />
      <path d="M5.5 12.5a10 10 0 0 1 13 0" opacity={lit >= 2 ? 1 : 0.3} />
      <path d="M9 16.3a5 5 0 0 1 6 0" />
      <circle cx="12" cy="20" r="1" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function VolumeIcon({ volume, muted, size = 15 }: IconProps & { volume: number | null; muted: boolean }) {
  const off = muted || volume === 0 || volume === null;
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" {...stroke} aria-hidden="true">
      <path d="M11 5L6 9H3v6h3l5 4z" fill="currentColor" fillOpacity=".15" />
      {off ? (
        <path d="M16 9l5 6M21 9l-5 6" />
      ) : (
        <>
          <path d="M15.5 8.5a5 5 0 0 1 0 7" />
          {(volume ?? 0) > 50 && <path d="M18.5 5.5a9 9 0 0 1 0 13" />}
        </>
      )}
    </svg>
  );
}

export function BatteryIcon({ battery, size = 15 }: IconProps & { battery: NonNullable<SystemStatus["battery"]> }) {
  const low = battery.percent <= 15 && !battery.charging;
  const width = Math.max(1.5, (battery.percent / 100) * 13);
  return (
    <svg width={size + 4} height={size} viewBox="0 0 26 24" aria-hidden="true">
      <rect x="2" y="6" width="19" height="12" rx="3" fill="none" stroke="currentColor" strokeWidth="1.8" />
      <rect x="22.5" y="10" width="2" height="4" rx="1" fill="currentColor" opacity=".6" />
      <rect x="5" y="9" width={width} height="6" rx="1.2" fill={low ? "#f2555a" : battery.charging ? "#3ddc97" : "currentColor"} />
      {battery.charging && <path d="M12.5 7.5l-2.5 5h3l-2.5 4" fill="none" stroke="#0c0b1a" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />}
    </svg>
  );
}

export function BellIcon({ size = 15 }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" {...stroke} aria-hidden="true">
      <path d="M6 9a6 6 0 0 1 12 0c0 6 2.5 7.5 2.5 7.5h-17S6 15 6 9" />
      <path d="M10 20a2 2 0 0 0 4 0" />
    </svg>
  );
}

export function BluetoothIcon({ size = 18 }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" {...stroke} aria-hidden="true">
      <path d="M7 7l10 10-5 4V3l5 4L7 17" />
    </svg>
  );
}

export function GridIcon({ size = 18 }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" {...stroke} aria-hidden="true">
      <rect x="4" y="4" width="6.5" height="6.5" rx="1.8" />
      <rect x="13.5" y="4" width="6.5" height="6.5" rx="1.8" />
      <rect x="4" y="13.5" width="6.5" height="6.5" rx="1.8" />
      <rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.8" />
    </svg>
  );
}

export function GearIcon({ size = 16 }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" {...stroke} aria-hidden="true">
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
    </svg>
  );
}

export function PlayPauseIcon({ playing, size = 14 }: IconProps & { playing: boolean }) {
  return playing ? (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <rect x="6" y="5" width="4" height="14" rx="1.2" />
      <rect x="14" y="5" width="4" height="14" rx="1.2" />
    </svg>
  ) : (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M8 5.5v13a1 1 0 0 0 1.5.9l10.2-6.5a1 1 0 0 0 0-1.8L9.5 4.6A1 1 0 0 0 8 5.5z" />
    </svg>
  );
}

/** Points "forward" in reading order: flip with the `flip` prop for previous. */
export function SkipIcon({ size = 14, flip = false }: IconProps & { flip?: boolean }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" style={flip ? { transform: "scaleX(-1)" } : undefined}>
      <path d="M5 6.2v11.6a1 1 0 0 0 1.6.8l8-5.8a1 1 0 0 0 0-1.6l-8-5.8A1 1 0 0 0 5 6.2z" />
      <rect x="16.5" y="5" width="3" height="14" rx="1.2" />
    </svg>
  );
}

export function MusicIcon({ size = 14 }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" {...stroke} aria-hidden="true">
      <path d="M9 18V5l11-2v13" />
      <circle cx="6" cy="18" r="3" />
      <circle cx="17" cy="16" r="3" />
    </svg>
  );
}
