import { useMemo, useRef, useState, type ReactNode } from "react";
import { native, type SettingsPage } from "../lib/native";
import { statusStore, throttle, toggleMute, useMedia, useSystemStatus } from "../lib/system";
import { openSettings } from "../lib/bar";
import {
  BatteryIcon,
  BellIcon,
  BluetoothIcon,
  GearIcon,
  GridIcon,
  MusicIcon,
  NetworkIcon,
  PlayPauseIcon,
  SkipIcon,
  VolumeIcon,
} from "../widgets/icons";

// Heights must add up to CONTROL_H / CONTROL_MEDIA_H in popup.rs.

function close() {
  void native.popupHide();
}

function openPage(page: SettingsPage) {
  void native.openWindowsSettings(page);
  close();
}

export function Card({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`card ${className}`}>{children}</div>;
}

export function MediaCard() {
  const media = useMedia();
  if (!media) return null;
  return (
    <Card className="flex items-center gap-3 p-3" >
      {media.art ? (
        <img src={media.art} alt="" className="h-[72px] w-[72px] shrink-0 rounded-lg object-cover shadow-lg" />
      ) : (
        <span className="flex h-[72px] w-[72px] shrink-0 items-center justify-center rounded-lg bg-white/10 text-muted">
          <MusicIcon size={26} />
        </span>
      )}
      <div className="flex min-w-0 flex-1 flex-col gap-2">
        <div className="min-w-0">
          <div className="truncate text-[13px] font-semibold">{media.title}</div>
          {media.artist && <div className="truncate text-[12px] text-muted">{media.artist}</div>}
        </div>
        <div dir="ltr" className="flex items-center gap-1 self-start">
          <button type="button" aria-label="הקודם" onClick={() => void native.mediaControl("previous")} className="cc-round">
            <SkipIcon size={13} flip />
          </button>
          <button
            type="button"
            aria-label={media.playing ? "השהיה" : "ניגון"}
            onClick={() => void native.mediaControl("playPause")}
            className="cc-round cc-round-main"
          >
            <PlayPauseIcon playing={media.playing} size={14} />
          </button>
          <button type="button" aria-label="הבא" onClick={() => void native.mediaControl("next")} className="cc-round">
            <SkipIcon size={13} />
          </button>
        </div>
      </div>
    </Card>
  );
}

function Tile({ icon, title, detail, active, onClick }: { icon: ReactNode; title: string; detail: string; active: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="card card-button flex h-[76px] min-w-0 flex-1 flex-col items-start justify-between p-2.5 text-start"
      style={
        active
          ? {
              borderColor: "color-mix(in srgb, var(--color-accent) 50%, transparent)",
              background: "color-mix(in srgb, var(--color-accent) 20%, transparent)",
            }
          : undefined
      }
    >
      <span style={{ color: active ? "var(--color-accent)" : undefined }}>{icon}</span>
      <span className="w-full min-w-0">
        <span className="block truncate text-[12px] font-semibold">{title}</span>
        <span className="block truncate text-[11px] text-muted">{detail}</span>
      </span>
    </button>
  );
}

export function VolumeRow() {
  const status = useSystemStatus();
  const [dragging, setDragging] = useState<number | null>(null);
  const send = useMemo(() => throttle((level: number) => void native.setVolume(level), 40), []);
  const finish = useRef(() => {});
  finish.current = () => {
    if (dragging !== null) statusStore.set({ ...statusStore.get(), volume: dragging, muted: dragging === 0 ? status.muted : false });
    setDragging(null);
  };
  const disabled = status.volume === null;
  const value = dragging ?? status.volume ?? 0;
  return (
    <Card className="flex h-[52px] items-center gap-3 px-3">
      <button
        type="button"
        aria-label={status.muted ? "ביטול השתקה" : "השתקה"}
        disabled={disabled}
        onClick={toggleMute}
        className="cc-round shrink-0"
      >
        <VolumeIcon volume={value} muted={status.muted} size={16} />
      </button>
      <input
        type="range"
        min={0}
        max={100}
        value={value}
        disabled={disabled}
        aria-label="עוצמת שמע"
        dir="ltr"
        onChange={(e) => {
          const level = Number(e.target.value);
          setDragging(level);
          send(level);
        }}
        onPointerUp={() => finish.current()}
        onKeyUp={() => finish.current()}
        onBlur={() => finish.current()}
        className="cc-slider min-w-0 flex-1"
        style={{ ["--fill" as string]: `${status.muted ? 0 : value}%` }}
      />
      <span className="w-9 shrink-0 text-end font-mono text-[12px]">{disabled ? "—" : status.muted ? "0" : value}</span>
    </Card>
  );
}

function Bar({ label, value, detail }: { label: string; value: number; detail: string }) {
  const hot = value >= 85;
  return (
    <div className="flex items-center gap-3">
      <span className="w-14 shrink-0 text-[12px] text-muted">{label}</span>
      <span dir="ltr" className="h-1.5 min-w-0 flex-1 overflow-hidden rounded-full bg-white/10">
        <span
          className="block h-full rounded-full transition-[width] duration-500"
          style={{ width: `${value}%`, background: hot ? "#f2a33a" : "var(--color-accent)" }}
        />
      </span>
      <span dir="ltr" className="w-[88px] shrink-0 text-end font-mono text-[11px]">{detail}</span>
    </div>
  );
}

export function PerformanceCard() {
  const status = useSystemStatus();
  const battery = status.battery;
  return (
    <Card className="flex h-[84px] flex-col justify-center gap-2.5 px-3">
      <Bar label="מעבד" value={status.cpu} detail={`${status.cpu}%`} />
      <Bar label="זיכרון" value={status.ram} detail={`${status.ramUsedGb} / ${status.ramTotalGb} GB`} />
      {battery ? (
        <div className="flex items-center gap-3">
          <span className="w-14 shrink-0 text-[12px] text-muted">סוללה</span>
          <BatteryIcon battery={battery} size={14} />
          <span className="flex-1 text-[11px] text-muted">{battery.charging ? "בטעינה" : "על סוללה"}</span>
          <span className="font-mono text-[11px]">{battery.percent}%</span>
        </div>
      ) : null}
    </Card>
  );
}

/** Network, Bluetooth and Windows quick settings. */
export function QuickTiles() {
  const { network } = useSystemStatus();
  const wifi = network.kind === "wifi";
  const networkTitle = wifi ? network.name ?? "Wi-Fi" : network.kind === "ethernet" ? "אתרנט" : "רשת";
  const networkDetail = !network.connected
    ? "אין אינטרנט"
    : wifi && network.signal !== null
      ? `קליטה ${network.signal}%`
      : network.kind === "ethernet"
        ? "מחובר"
        : "לא מחובר";
  return (
    <div className="flex gap-2">
      <Tile
        icon={<NetworkIcon network={network} size={18} />}
        title={networkTitle}
        detail={networkDetail}
        active={network.connected && network.kind !== "none"}
        onClick={() => openPage(wifi ? "network-wifi" : "network")}
      />
      <Tile icon={<BluetoothIcon />} title="Bluetooth" detail="התקנים" active={false} onClick={() => openPage("bluetooth")} />
      <Tile
        icon={<GridIcon />}
        title="הגדרות מהירות"
        detail="של Windows"
        active={false}
        onClick={() => {
          void native.openQuickSettings();
          close();
        }}
      />
    </div>
  );
}

export default function ControlCenter() {
  return (
    <div className="flex h-full flex-col gap-3 p-4">
      <MediaCard />
      <QuickTiles />
      <VolumeRow />
      <PerformanceCard />
      <div className="mt-auto flex h-9 items-center gap-2">        <button
          type="button"
          onClick={() => {
            void native.openNotifications();
            close();
          }}
          className="flex h-9 flex-1 items-center justify-center gap-2 rounded-lg text-[12px] text-muted hover:bg-white/[.08] hover:text-white"
        >
          <BellIcon size={14} /> התראות
        </button>
        <button
          type="button"
          onClick={() => openPage("sound")}
          className="flex h-9 flex-1 items-center justify-center gap-2 rounded-lg text-[12px] text-muted hover:bg-white/[.08] hover:text-white"
        >
          <VolumeIcon volume={60} muted={false} size={14} /> הגדרות שמע
        </button>
        <button
          type="button"
          aria-label="הגדרות שורת המשימות"
          title="הגדרות שורת המשימות"
          onClick={() => {
            void openSettings();
            close();
          }}
          className="flex h-9 w-9 items-center justify-center rounded-lg text-muted hover:bg-white/[.08] hover:text-white"
        >
          <GearIcon />
        </button>
      </div>
    </div>
  );
}
