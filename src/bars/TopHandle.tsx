import { Fragment, useLayoutEffect, useRef, type MouseEvent, type ReactNode, type WheelEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Menu } from "@tauri-apps/api/menu";
import { saveConfig, type Config, type HandleItem } from "../lib/config";
import { openSettings } from "../lib/bar";
import { native } from "../lib/native";
import { nudgeVolume, useMedia, useSystemStatus } from "../lib/system";
import { BellIcon, NetworkIcon, VolumeIcon } from "../widgets/icons";
import { timeFormat, useMinuteClock } from "../widgets/widgets";
import { batteryColor, Gauge } from "../widgets/gauges";
import { AiIslandItem } from "../widgets/aiUsage";
import { announce, liveOf, LiveView, PrivacyDots, useLiveEvent, useLiveWatchers } from "./liveActivity";

/** Wait this long on hover before opening, so passing the mouse by doesn't. */
const OPEN_DELAY = 140;
/** Room on each side inside the island. */
const PAD_X = 14;
/** The curved shoulders on each side of an island that hangs from the edge (styles.css --ear). */
const EAR = 10;

const shortDate = new Intl.DateTimeFormat("he-IL", { weekday: "short", day: "numeric", month: "numeric" });

/** Three little bars that move while music plays. */
function Equalizer({ playing }: { playing: boolean }) {
  return (
    <span className={`handle-eq ${playing ? "playing" : ""}`} aria-hidden="true">
      <i />
      <i />
      <i />
    </span>
  );
}

function Clock() {
  const now = useMinuteClock();
  return <span className="island-value text-[13px]">{timeFormat.format(now)}</span>;
}

function DateItem() {
  const now = useMinuteClock();
  return <span className="text-[12px] text-muted">{shortDate.format(now)}</span>;
}

function MediaItem() {
  const media = useMedia();
  if (!media) return null;
  return (
    <span className="flex min-w-0 items-center gap-2">
      {media.art ? (
        <img src={media.art} alt="" className="h-[18px] w-[18px] shrink-0 rounded-[5px] object-cover" />
      ) : null}
      <Equalizer playing={media.playing} />
      <span className="max-w-[150px] truncate text-[12px] font-medium">{media.title}</span>
    </span>
  );
}

function StatusItem() {
  const status = useSystemStatus();
  return (
    <span className="flex items-center gap-2.5">
      <NetworkIcon network={status.network} size={13} />
      <VolumeIcon volume={status.volume} muted={status.muted} size={13} />
      {status.battery && (
        <span className="flex items-center gap-1.5">
          <span className="island-value text-[12px]">{status.battery.percent}%</span>
          <Gauge value={status.battery.percent} color={batteryColor(status.battery.percent, status.battery.charging)} />
        </span>
      )}
    </span>
  );
}

/** Label, bold value and a ring: Muelle's usage reading. */
function Usage({ label, value, title }: { label: string; value: number; title: string }) {
  return (
    <span dir="ltr" title={title} className="flex items-center gap-1.5">
      <span className="text-[11px] font-medium text-muted">{label}</span>
      <span className="island-value text-[12.5px]">{value}%</span>
      <Gauge value={value} />
    </span>
  );
}

function PerformanceItem() {
  const status = useSystemStatus();
  return (
    <span className="flex items-center gap-3.5">
      <Usage label="CPU" value={status.cpu} title="עומס המעבד" />
      <Usage label="RAM" value={status.ram} title="זיכרון בשימוש" />
    </span>
  );
}

const ITEMS: Record<HandleItem, (config: Config) => ReactNode> = {
  clock: () => <Clock />,
  date: () => <DateItem />,
  media: () => <MediaItem />,
  status: () => <StatusItem />,
  performance: () => <PerformanceItem />,
  notifications: () => <BellIcon size={13} />,
  ai: (config) => <AiIslandItem config={config} />,
};

/**
 * The collapsed top bar: a dark island with the items you chose (time,
 * date, music, status...), hanging from the screen edge with curved
 * shoulders. Hovering it opens the full panel. Its window grows and shrinks
 * to fit.
 */
export default function TopHandle({ config }: { config: Config }) {
  const timer = useRef(0);
  const content = useRef<HTMLSpanElement>(null);
  const media = useMedia();
  // Alone on its edge it hangs from it; with the dock there it floats past it.
  const flush = !(config.dock.enabled && config.dock.position === config.topBar.position);
  const items = (config.topBar.handleItems?.length ? config.topBar.handleItems : ["clock"]) as HandleItem[];
  // Music without a track takes no room (and no divider).
  const visible = items.filter((item) => item !== "media" || media);
  useLiveWatchers(config);
  const live = useLiveEvent();

  // Report the width the content needs, so the window fits it.
  useLayoutEffect(() => {
    const element = content.current;
    if (!element) return;
    let last = 0;
    const report = () => {
      const width = Math.ceil(element.scrollWidth + PAD_X * 2 + (flush ? EAR * 2 : 0));
      if (width !== last) {
        last = width;
        void invoke("set_dock_width", { width });
      }
    };
    report();
    const observer = new ResizeObserver(report);
    observer.observe(element);
    return () => observer.disconnect();
  }, [flush]);

  const open = (target: HTMLElement) => {
    const rect = target.getBoundingClientRect();
    void native.topPanel(rect.left + rect.width / 2);
  };

  const onWheel = (event: WheelEvent) => {
    if (!items.includes("status")) return;
    nudgeVolume(event.deltaY < 0 ? 2 : -2);
    if (liveOf(config).volume) announce({ kind: "volume" });
  };

  const onContextMenu = async (event: MouseEvent) => {
    event.preventDefault();
    const menu = await Menu.new({
      items: [
        {
          id: "full",
          text: "הצגת שורה מלאה",
          action: () => void saveConfig({ ...config, topBar: { ...config.topBar, mode: "bar" } }),
        },
        { id: "items", text: "מה מוצג בידית…", action: () => void openSettings("topBar") },
        { id: "settings", text: "הגדרות…", action: () => void openSettings() },
        { item: "Separator" },
        { id: "quit", text: "יציאה וחזרה לשורת המשימות של Windows", action: () => void native.quit() },
      ],
    });
    await menu.popup();
  };

  return (
    <button
      type="button"
      aria-label="פתיחת השורה העליונה"
      onMouseEnter={(e) => {
        const target = e.currentTarget;
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => open(target), OPEN_DELAY);
      }}
      onMouseLeave={() => {
        window.clearTimeout(timer.current);
        void native.popupHideSoon();
      }}
      onClick={(e) => open(e.currentTarget)}
      onWheel={onWheel}
      onContextMenu={onContextMenu}
      data-flush={flush ? "" : undefined}
      data-edge={config.topBar.position}
      className="island flex items-center justify-center"
      style={{ paddingInline: PAD_X }}
    >
      <span ref={content} className="flex items-center gap-3 whitespace-nowrap">
        {live?.event.kind !== "privacy" && <PrivacyDots config={config} />}
        {live ? (
          <span key={`live-${live.id}`} className="island-swap flex items-center gap-2" role="status">
            <LiveView event={live.event} />
          </span>
        ) : (
          <span key="items" className="island-swap flex items-center gap-4">
            {visible.map((item) => (
              <Fragment key={item}>{ITEMS[item](config)}</Fragment>
            ))}
          </span>
        )}
      </span>
    </button>
  );
}
