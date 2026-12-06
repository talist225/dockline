import { Fragment, useLayoutEffect, useRef, type MouseEvent, type ReactNode, type WheelEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Menu } from "@tauri-apps/api/menu";
import { saveConfig, type Config, type HandleItem } from "../lib/config";
import { openSettings } from "../lib/bar";
import { native } from "../lib/native";
import { nudgeVolume, useMedia, useSystemStatus } from "../lib/system";
import { BatteryIcon, BellIcon, NetworkIcon, VolumeIcon } from "../widgets/icons";
import { timeFormat, useMinuteClock } from "../widgets/widgets";

/** Wait this long on hover before opening, so passing the mouse by doesn't. */
const OPEN_DELAY = 140;
/** Room on each side inside the handle. */
const PAD_X = 12;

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
  return <span className="font-mono text-[12px] font-semibold tracking-wide">{timeFormat.format(now)}</span>;
}

function DateItem() {
  const now = useMinuteClock();
  return <span className="text-[11px] text-muted">{shortDate.format(now)}</span>;
}

function MediaItem() {
  const media = useMedia();
  if (!media) return null;
  return (
    <span className="flex min-w-0 items-center gap-1.5">
      <Equalizer playing={media.playing} />
      <span className="max-w-[140px] truncate text-[11px]">{media.title}</span>
    </span>
  );
}

function StatusItem() {
  const status = useSystemStatus();
  return (
    <span className="flex items-center gap-2 text-muted">
      <NetworkIcon network={status.network} size={12} />
      <VolumeIcon volume={status.volume} muted={status.muted} size={12} />
      {status.battery && <BatteryIcon battery={status.battery} size={11} />}
    </span>
  );
}

function PerformanceItem() {
  const status = useSystemStatus();
  return (
    <span dir="ltr" className="font-mono text-[11px] text-muted">
      CPU <b className="text-ink">{status.cpu}%</b>
    </span>
  );
}

const ITEMS: Record<HandleItem, () => ReactNode> = {
  clock: () => <Clock />,
  date: () => <DateItem />,
  media: () => <MediaItem />,
  status: () => <StatusItem />,
  performance: () => <PerformanceItem />,
  notifications: () => <BellIcon size={12} />,
};

/**
 * The collapsed top bar: a compact pill with the items you chose (time,
 * date, music, status...). Hovering it opens the full panel. Its window
 * grows and shrinks to fit.
 */
export default function TopHandle({ config }: { config: Config }) {
  const timer = useRef(0);
  const content = useRef<HTMLSpanElement>(null);
  const media = useMedia();
  const solid = config.theme.material === "solid";
  const items = (config.topBar.handleItems?.length ? config.topBar.handleItems : ["clock"]) as HandleItem[];
  // Music without a track takes no room (and no divider).
  const visible = items.filter((item) => item !== "media" || media);

  // Report the width the content needs, so the window fits it.
  useLayoutEffect(() => {
    const element = content.current;
    if (!element) return;
    let last = 0;
    const report = () => {
      const width = Math.ceil(element.scrollWidth + PAD_X * 2);
      if (width !== last) {
        last = width;
        void invoke("set_dock_width", { width });
      }
    };
    report();
    const observer = new ResizeObserver(report);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const open = (target: HTMLElement) => {
    const rect = target.getBoundingClientRect();
    void native.topPanel(rect.left + rect.width / 2);
  };

  const onWheel = (event: WheelEvent) => {
    if (items.includes("status")) nudgeVolume(event.deltaY < 0 ? 2 : -2);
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
      className="glass flex h-full w-full items-center justify-center transition-[filter] hover:brightness-125"
      style={{ borderRadius: solid ? "999px" : "8px", paddingInline: PAD_X }}
    >
      <span ref={content} className="flex items-center gap-2.5 whitespace-nowrap">
        {visible.map((item, index) => (
          <Fragment key={item}>
            {index > 0 && <span className="h-3 w-px" style={{ background: "var(--glass-stroke)" }} aria-hidden="true" />}
            {ITEMS[item]()}
          </Fragment>
        ))}
        <svg width="9" height="9" viewBox="0 0 10 10" className="text-muted" aria-hidden="true">
          <path
            d={config.topBar.position === "top" ? "M2 3.5l3 3 3-3" : "M2 6.5l3-3 3 3"}
            fill="none"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      </span>
    </button>
  );
}
