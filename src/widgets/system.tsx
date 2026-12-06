import type { MouseEvent, WheelEvent } from "react";
import { native } from "../lib/native";
import { nudgeVolume, useMedia, useSystemStatus } from "../lib/system";
import { BatteryIcon, BellIcon, MusicIcon, NetworkIcon, PlayPauseIcon, SkipIcon, VolumeIcon } from "./icons";

/** Open (or close) the control center under/over the clicked widget. */
function openControlCenter(event: MouseEvent<HTMLElement>) {
  const rect = event.currentTarget.getBoundingClientRect();
  void native.controlCenter(rect.left + rect.width / 2);
}

/** Wheel up = louder, wheel down = quieter, 2% a notch. */
function onVolumeWheel(event: WheelEvent) {
  nudgeVolume(event.deltaY < 0 ? 2 : -2);
}

const pill = "flex h-7 shrink-0 items-center rounded-full border border-white/10 bg-white/[.06] transition-colors hover:bg-white/[.11]";

/** Now playing: art, title and play/pause. Hidden when nothing plays. */
export function MediaWidget({ showArtist }: { showArtist: boolean }) {
  const media = useMedia();
  if (!media) return null;
  return (
    <div className={`${pill} group gap-1.5 ps-1 pe-1`} title={media.artist ? `${media.title} · ${media.artist}` : media.title}>
      <button type="button" onClick={openControlCenter} className="flex min-w-0 items-center gap-2 ps-0.5">
        {media.art ? (
          <img src={media.art} alt="" className="h-5 w-5 shrink-0 rounded-md object-cover" />
        ) : (
          <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded-md bg-white/10 text-muted">
            <MusicIcon size={11} />
          </span>
        )}
        <span className="max-w-[170px] truncate text-[12px]">
          <span className="font-semibold">{media.title}</span>
          {showArtist && media.artist && <span className="text-muted"> · {media.artist}</span>}
        </span>
      </button>
      {/* Media controls read left-to-right in every language. */}
      <div dir="ltr" className="flex items-center">
        <button
          type="button"
          aria-label="הקודם"
          onClick={() => void native.mediaControl("previous")}
          className="hidden h-5 w-5 items-center justify-center rounded-full text-muted hover:text-white group-hover:flex"
        >
          <SkipIcon size={10} flip />
        </button>
        <button
          type="button"
          aria-label={media.playing ? "השהיה" : "ניגון"}
          onClick={() => void native.mediaControl("playPause")}
          className="flex h-5 w-5 items-center justify-center rounded-full hover:bg-white/15"
        >
          <PlayPauseIcon playing={media.playing} size={11} />
        </button>
        <button
          type="button"
          aria-label="הבא"
          onClick={() => void native.mediaControl("next")}
          className="hidden h-5 w-5 items-center justify-center rounded-full text-muted hover:text-white group-hover:flex"
        >
          <SkipIcon size={10} />
        </button>
      </div>
    </div>
  );
}

/** Network, volume and battery icons. Click: control center. Wheel: volume. */
export function SystemStatusWidget() {
  const status = useSystemStatus();
  const { network, battery } = status;
  const networkLabel =
    network.kind === "wifi" ? network.name ?? "Wi-Fi" : network.kind === "ethernet" ? "מחובר בכבל" : "אין חיבור";
  const volumeLabel = status.volume === null ? "אין התקן שמע" : status.muted ? "מושתק" : `עוצמה ${status.volume}%`;
  const batteryLabel = battery ? ` · סוללה ${battery.percent}%${battery.charging ? " (בטעינה)" : ""}` : "";
  return (
    <button
      type="button"
      onClick={openControlCenter}
      onWheel={onVolumeWheel}
      title={`${networkLabel} · ${volumeLabel}${batteryLabel}`}
      className={`${pill} gap-2.5 px-3`}
    >
      <NetworkIcon network={network} size={14} />
      <VolumeIcon volume={status.volume} muted={status.muted} size={14} />
      {battery && (
        <span className="flex items-center gap-1">
          <BatteryIcon battery={battery} size={13} />
          <span className="font-mono text-[11px]">{battery.percent}%</span>
        </span>
      )}
    </button>
  );
}

function Meter({ label, value }: { label: string; value: number }) {
  const hot = value >= 85;
  return (
    <span className="flex items-center gap-1.5">
      <span className="text-[10px] font-semibold tracking-wider text-muted">{label}</span>
      <span className="h-1.5 w-7 overflow-hidden rounded-full bg-white/10">
        <span
          className="block h-full rounded-full transition-[width] duration-500"
          style={{ width: `${value}%`, background: hot ? "#f2a33a" : "var(--color-accent)" }}
        />
      </span>
      <span className="w-7 text-end font-mono text-[11px]">{value}%</span>
    </span>
  );
}

/** CPU and memory load, refreshed every two seconds. */
export function PerformanceWidget({ showRam }: { showRam: boolean }) {
  const status = useSystemStatus();
  return (
    <button
      type="button"
      onClick={openControlCenter}
      title={`מעבד ${status.cpu}% · זיכרון ${status.ramUsedGb}/${status.ramTotalGb} GB`}
      dir="ltr"
      className={`${pill} gap-3 px-3`}
    >
      <Meter label="CPU" value={status.cpu} />
      {showRam && <Meter label="RAM" value={status.ram} />}
    </button>
  );
}

/** Opens the Windows notification center (Win+N). */
export function NotificationsWidget() {
  return (
    <button
      type="button"
      aria-label="התראות ולוח שנה"
      title="התראות ולוח שנה"
      onClick={() => void native.openNotifications()}
      className="flex h-7 w-8 shrink-0 items-center justify-center rounded-lg transition-colors hover:bg-white/10"
    >
      <BellIcon size={15} />
    </button>
  );
}
