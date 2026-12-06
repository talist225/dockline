import { useEffect, useRef, type ReactNode } from "react";
import { useConfig, type Config } from "../lib/config";
import { openSettings } from "../lib/bar";
import { useAppMeta, useSnapshot } from "../lib/hooks";
import { native, type SettingsPage } from "../lib/native";
import { useMedia, useSystemStatus, useTray } from "../lib/system";
import AppIcon from "../widgets/AppIcon";
import { BatteryIcon, BellIcon, BluetoothIcon, GearIcon, GridIcon, MusicIcon, NetworkIcon, PlayPauseIcon, SkipIcon } from "../widgets/icons";
import { dateFormat, timeFormat, useMinuteClock } from "../widgets/widgets";
import { TrayIconButton } from "../widgets/tray";
import { batteryColor, Meter } from "../widgets/gauges";
import { AiUsageSection } from "../widgets/aiUsage";
import { VolumeRow } from "./ControlCenter";

/** Widget types placed anywhere in the top bar. */
function topBarWidgets(config: Config | null): Set<string> {
  if (!config) return new Set();
  const { start, center, end } = config.topBar.zones;
  return new Set([...start, ...center, ...end].map((w) => w.widget));
}

const close = () => void native.popupHide();

function openPage(page: SettingsPage) {
  void native.openWindowsSettings(page);
  close();
}

const WEEKDAYS = ["א", "ב", "ג", "ד", "ה", "ו", "ש"];
const monthFormat = new Intl.DateTimeFormat("he-IL", { month: "long", year: "numeric" });

/** This month, Sunday first, today marked. */
function MonthGrid({ now }: { now: Date }) {
  const year = now.getFullYear();
  const month = now.getMonth();
  const first = new Date(year, month, 1).getDay();
  const days = new Date(year, month + 1, 0).getDate();
  const cells: (number | null)[] = [...Array(first).fill(null), ...Array.from({ length: days }, (_, i) => i + 1)];
  return (
    <div>
      <div className="mb-1.5 text-[12px] font-semibold">{monthFormat.format(now)}</div>
      <div className="grid grid-cols-7 gap-y-0.5 text-center text-[11px]">
        {WEEKDAYS.map((d) => (
          <span key={d} className="pb-0.5 text-muted">
            {d}
          </span>
        ))}
        {cells.map((day, i) => {
          const today = day === now.getDate();
          return (
            <span
              key={i}
              className="mx-auto flex h-[19px] w-[22px] items-center justify-center rounded-md font-mono"
              style={today ? { background: "var(--color-accent)", color: "var(--on-accent)", fontWeight: 700 } : { color: day ? undefined : "transparent" }}
            >
              {day ?? "·"}
            </span>
          );
        })}
      </div>
    </div>
  );
}

/** Clock, date and this month: the panel's anchor. */
function TimeCard() {
  const now = useMinuteClock();
  return (
    <div className="card flex flex-col gap-3 p-4" style={{ gridRow: "span 2" }}>
      <div>
        <div className="island-value text-[44px] leading-none tracking-tight">{timeFormat.format(now)}</div>
        <div className="mt-1.5 text-[13px] text-muted">{dateFormat.format(now)}</div>
      </div>
      <div className="h-px" style={{ background: "var(--card-stroke)" }} />
      <MonthGrid now={now} />
    </div>
  );
}

/** What's playing, or (when nothing is) the app in front. */
function NowCard({ showMedia }: { showMedia: boolean }) {
  const media = useMedia();
  const { windows, active } = useSnapshot();
  const current = windows.find((w) => w.hwnd === active);
  const meta = useAppMeta(current?.exe);

  if (showMedia && media) {
    return (
      <div className="card flex min-w-0 items-center gap-3 p-3">
        {media.art ? (
          <img src={media.art} alt="" className="h-12 w-12 shrink-0 rounded-[10px] object-cover" />
        ) : (
          <span className="flex h-12 w-12 shrink-0 items-center justify-center rounded-[10px] bg-white/10 text-muted">
            <MusicIcon size={18} />
          </span>
        )}
        <div className="min-w-0 flex-1">
          <div className="truncate text-[12px] font-semibold">{media.title}</div>
          {media.artist && <div className="truncate text-[11px] text-muted">{media.artist}</div>}
          <div dir="ltr" className="mt-1 flex items-center gap-0.5">
            <button type="button" aria-label="הקודם" onClick={() => void native.mediaControl("previous")} className="cc-round" style={{ width: 26, height: 26 }}>
              <SkipIcon size={11} flip />
            </button>
            <button
              type="button"
              aria-label={media.playing ? "השהיה" : "ניגון"}
              onClick={() => void native.mediaControl("playPause")}
              className="cc-round cc-round-main"
              style={{ width: 28, height: 28 }}
            >
              <PlayPauseIcon playing={media.playing} size={12} />
            </button>
            <button type="button" aria-label="הבא" onClick={() => void native.mediaControl("next")} className="cc-round" style={{ width: 26, height: 26 }}>
              <SkipIcon size={11} />
            </button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="card flex min-w-0 items-center gap-3 p-3">
      {current ? <AppIcon meta={meta} size={36} /> : <span className="h-9 w-9 shrink-0 rounded-[10px] bg-white/10" />}
      <div className="min-w-0 flex-1">
        <div className="truncate text-[12px] font-semibold">{current ? meta?.name ?? "" : "שולחן העבודה"}</div>
        <div className="truncate text-[11px] text-muted">{current?.title ?? "אין חלון פעיל"}</div>
      </div>
    </div>
  );
}

function Tile({ icon, title, detail, active, onClick }: { icon: ReactNode; title: string; detail: string; active?: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="card card-button flex min-w-0 flex-col items-start justify-between gap-2 p-2.5 text-start"
      style={
        active
          ? { borderColor: "color-mix(in srgb, var(--color-accent) 40%, transparent)" }
          : undefined
      }
    >
      <span
        className="icon-tile"
        style={{
          width: 30,
          height: 30,
          borderRadius: 9,
          color: active ? "var(--color-accent)" : undefined,
          background: active ? "color-mix(in srgb, var(--color-accent) 18%, transparent)" : "rgba(255, 255, 255, 0.07)",
        }}
      >
        {icon}
      </span>
      <span className="w-full min-w-0">
        <span className="block truncate text-[12px] font-semibold">{title}</span>
        <span className="block truncate text-[11px] text-muted">{detail}</span>
      </span>
    </button>
  );
}

function Tiles() {
  const { network } = useSystemStatus();
  const wifi = network.kind === "wifi";
  const online = network.connected && network.kind !== "none";
  return (
    <div className="grid grid-cols-2 gap-2">
      <Tile
        icon={<NetworkIcon network={network} size={17} />}
        title={wifi ? network.name ?? "Wi-Fi" : network.kind === "ethernet" ? "אתרנט" : "רשת"}
        detail={!network.connected ? "אין אינטרנט" : wifi && network.signal !== null ? `קליטה ${network.signal}%` : online ? "מחובר" : "לא מחובר"}
        active={online}
        onClick={() => openPage(wifi ? "network-wifi" : "network")}
      />
      <Tile icon={<BluetoothIcon size={17} />} title="Bluetooth" detail="התקנים" onClick={() => openPage("bluetooth")} />
      <Tile
        icon={<GridIcon size={17} />}
        title="הגדרות מהירות"
        detail="Windows"
        onClick={() => {
          void native.openQuickSettings();
          close();
        }}
      />
      <Tile
        icon={<BellIcon size={17} />}
        title="התראות"
        detail="ולוח שנה"
        onClick={() => {
          void native.openNotifications();
          close();
        }}
      />
    </div>
  );
}

function TrayCard() {
  const icons = useTray();
  if (icons.length === 0) return null;
  return (
    <div className="card flex flex-wrap items-center gap-1 p-2" style={{ gridColumn: "1 / -1" }}>
      {icons.map((icon) => (
        <TrayIconButton key={icon.id} icon={icon} size={20} />
      ))}
    </div>
  );
}

function ChipIcon({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" aria-hidden="true">
      <rect x="6" y="6" width="12" height="12" rx="2.5" />
      <rect x="9.5" y="9.5" width="5" height="5" rx="1" />
      <path d="M9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3" />
    </svg>
  );
}

/**
 * One reading in Muelle's usage-card layout: icon tile, name, a big
 * figure, a bar, and a quieter line under a hairline.
 */
function UsageCard({
  icon,
  tint,
  title,
  subtitle,
  value,
  unit,
  color,
  footer,
  footerEnd,
}: {
  icon: ReactNode;
  tint: string;
  title: string;
  subtitle: string;
  value: number;
  unit: string;
  color?: string;
  footer?: ReactNode;
  footerEnd?: ReactNode;
}) {
  return (
    <div className="card p-4">
      <div className="flex items-start gap-3">
        <span className="icon-tile" style={{ color: tint, background: `color-mix(in srgb, ${tint} 16%, transparent)` }}>
          {icon}
        </span>
        <div className="min-w-0 flex-1">
          <div className="truncate text-[14px] font-semibold">{title}</div>
          <div className="truncate text-[12px] text-muted">{subtitle}</div>
        </div>
        <div className="shrink-0 text-end">
          <div dir="ltr" className="island-value text-[24px] leading-none">
            {value}%
          </div>
          <div className="mt-1 text-[11px] text-muted">{unit}</div>
        </div>
      </div>
      <div className="mt-3">
        <Meter value={value} color={color} />
      </div>
      {(footer || footerEnd) && (
        <div className="mt-3 flex items-center justify-between gap-3 border-t pt-2.5 text-[12px]" style={{ borderColor: "var(--card-stroke)" }}>
          <span className="font-semibold">{footer}</span>
          <span className="text-muted">{footerEnd}</span>
        </div>
      )}
    </div>
  );
}

/** Processor and memory, and the battery when there is one. */
function Usage() {
  const status = useSystemStatus();
  const battery = status.battery;
  const gb = (value: number) => value.toFixed(value >= 10 ? 0 : 1);
  return (
    <div className={`grid gap-2.5 ${battery ? "grid-cols-2" : ""}`} style={{ gridColumn: "1 / -1" }}>
      <UsageCard
        icon={<ChipIcon />}
        tint="var(--color-accent)"
        title="מעבד"
        subtitle="עומס נוכחי"
        value={status.cpu}
        unit="בשימוש"
        footer={
          <>
            זיכרון · <span dir="ltr">{status.ram}%</span>
          </>
        }
        footerEnd={
          status.ramTotalGb > 0 ? (
            <span dir="ltr">
              {gb(status.ramUsedGb)} / {gb(status.ramTotalGb)} GB
            </span>
          ) : null
        }
      />
      {battery && (
        <UsageCard
          icon={<BatteryIcon battery={battery} size={18} />}
          tint={batteryColor(battery.percent, battery.charging)}
          title="סוללה"
          subtitle={battery.charging ? "בטעינה" : "על סוללה"}
          value={battery.percent}
          unit="טעונה"
          color={batteryColor(battery.percent, battery.charging)}
          footer={battery.charging ? "מחוברת לחשמל" : "לא מחוברת לחשמל"}
          footerEnd={
            <button type="button" className="hover:underline" onClick={() => openPage("batterysaver")}>
              הגדרות סוללה
            </button>
          }
        />
      )}
    </div>
  );
}

function greeting(hour: number): string {
  if (hour >= 5 && hour < 12) return "בוקר טוב";
  if (hour >= 12 && hour < 17) return "צהריים טובים";
  if (hour >= 17 && hour < 21) return "ערב טוב";
  return "לילה טוב";
}

function PillAction({ label, onClick, children, text }: { label: string; onClick: () => void; children: ReactNode; text?: string }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={() => {
        onClick();
        close();
      }}
      className="panel-pill"
      style={text ? undefined : { width: 30, paddingInline: 0, justifyContent: "center" }}
    >
      {children}
      {text}
    </button>
  );
}

/** The panel's title and its main actions, as pills (Muelle's header). */
function Header() {
  const now = useMinuteClock();
  return (
    <div className="flex items-center gap-2 ps-1" style={{ gridColumn: "1 / -1" }}>
      <div className="flex-1 text-[16px] font-semibold">{greeting(now.getHours())}</div>
      <PillAction label="תפריט התחלה" onClick={() => void native.openStart()}>
        <svg width="13" height="13" viewBox="0 0 22 22" aria-hidden="true">
          <rect x="2" y="2" width="8" height="8" rx="2.5" fill="var(--color-accent)" />
          <rect x="12" y="2" width="8" height="8" rx="2.5" fill="var(--color-accent)" opacity="0.7" />
          <rect x="2" y="12" width="8" height="8" rx="2.5" fill="var(--color-accent)" opacity="0.7" />
          <rect x="12" y="12" width="8" height="8" rx="2.5" fill="var(--color-accent)" opacity="0.45" />
        </svg>
      </PillAction>
      <PillAction label="חיפוש" onClick={() => void native.openSearch()}>
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
          <circle cx="11" cy="11" r="7" />
          <path d="M20 20l-3.5-3.5" />
        </svg>
      </PillAction>
      <PillAction label="הגדרות שורת המשימות" text="הגדרות" onClick={() => void openSettings()}>
        <GearIcon size={13} />
      </PillAction>
    </div>
  );
}

/**
 * The collapsed top bar, opened: a "bento" of cards.
 * Sections follow the widgets you put in the top bar.
 */
export default function TopPanel() {
  const config = useConfig();
  const has = topBarWidgets(config);
  const ref = useRef<HTMLDivElement>(null);

  // Tell Rust our real height so the window fits the content exactly.
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    let last = 0;
    const report = () => {
      const height = Math.ceil(element.getBoundingClientRect().height);
      if (height !== last) {
        last = height;
        void native.popupFit(height);
      }
    };
    report();
    const observer = new ResizeObserver(report);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const showStatus = has.has("systemStatus");
  return (
    <div ref={ref} className="grid gap-2.5 p-3.5" style={{ gridTemplateColumns: "minmax(0, 1.1fr) minmax(0, 1fr)" }}>
      <Header />
      <AiUsageSection config={config} />
      <TimeCard />
      <NowCard showMedia={has.has("media")} />
      <Tiles />
      {showStatus && (
        <div style={{ gridColumn: "1 / -1" }}>
          <VolumeRow />
        </div>
      )}
      {(showStatus || has.has("performance")) && <Usage />}
      {has.has("tray") && <TrayCard />}
    </div>
  );
}
