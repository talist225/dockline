import type { ReactNode } from "react";
import type { Config } from "../lib/config";
import { native, type AiProviderUsage, type AiUsageWindow } from "../lib/native";
import { useAiUsage } from "../lib/system";
import { Gauge, Meter } from "./gauges";
import { useMinuteClock } from "./widgets";
// Logos from Muelle (MIT, github.com/crafter-station/Muelle).
import claudeLogo from "../assets/usage/claude.svg";
import codexLogo from "../assets/usage/codex.svg";

/** The AI plans Dockline can read, with how each is drawn. */
export const AI_PROVIDERS: { id: string; name: string; app: string; logo: string; color: string }[] = [
  { id: "claude", name: "Claude", app: "Claude Code", logo: claudeLogo, color: "#d97757" },
  { id: "codex", name: "Codex", app: "Codex CLI", logo: codexLogo, color: "#5aa9ff" },
];

export function providerInfo(id: string) {
  return AI_PROVIDERS.find((p) => p.id === id);
}

/** "5 שעות", "7 ימים"... */
export function windowTitle(minutes: number): string {
  if (minutes >= 25 * 24 * 60) return "30 יום";
  if (minutes >= 2 * 24 * 60) return `${Math.round(minutes / (24 * 60))} ימים`;
  if (minutes >= 60) {
    const hours = Math.round(minutes / 60);
    return hours === 1 ? "שעה" : hours === 2 ? "שעתיים" : `${hours} שעות`;
  }
  return `${minutes} דק׳`;
}

function resetDate(window: AiUsageWindow): Date | null {
  if (window.resetsAtUnix) return new Date(window.resetsAtUnix * 1000);
  if (window.resetsAt) {
    const date = new Date(window.resetsAt);
    return Number.isNaN(date.getTime()) ? null : date;
  }
  return null;
}

const pad = (n: number) => String(n).padStart(2, "0");

/** "מתאפס 15/11 17:10", like Muelle's "Reinicia". */
export function resetText(window: AiUsageWindow): string | null {
  const date = resetDate(window);
  if (!date) return null;
  return `מתאפס ${pad(date.getDate())}/${pad(date.getMonth() + 1)} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** The window the island shows: the short one, or the week. */
export function islandWindowOf(usage: AiProviderUsage, which: "short" | "week"): AiUsageWindow | undefined {
  const sorted = [...usage.windows].sort((a, b) => a.minutes - b.minutes);
  if (which === "week") return sorted.find((w) => w.minutes >= 2 * 24 * 60) ?? sorted[sorted.length - 1];
  return sorted[0];
}

function ordered(providers: AiProviderUsage[], config: Config | null): AiProviderUsage[] {
  const wanted = config?.aiUsage?.providers ?? [];
  return wanted.map((id) => providers.find((p) => p.id === id)).filter((p): p is AiProviderUsage => !!p);
}

export function stateText(usage: AiProviderUsage): string {
  const info = providerInfo(usage.id);
  switch (usage.state) {
    case "loading":
      return "טוען…";
    case "signIn":
      return `לא מחובר: היכנסו ל-${info?.app ?? usage.id} במחשב הזה`;
    case "unavailable":
      return "לא זמין כרגע (אין חיבור, או שאין מכסה להצגה)";
    default:
      return "";
  }
}

/** The island's reading: logo, bold percent and a ring per plan (Muelle's usage preview). */
export function AiIslandItem({ config }: { config: Config }) {
  const { providers } = useAiUsage();
  const list = ordered(providers, config);
  if (list.length === 0) return null;
  const which = config.aiUsage?.islandWindow ?? "short";
  return (
    <span dir="ltr" className="flex items-center gap-4">
      {list.map((usage) => {
        const info = providerInfo(usage.id);
        if (!info) return null;
        const window = usage.state === "ready" ? islandWindowOf(usage, which) : undefined;
        const title = window
          ? [info.name, windowTitle(window.minutes), `${window.usedPercent}%`, resetText(window)].filter(Boolean).join(" · ")
          : `${info.name}: ${stateText(usage)}`;
        return (
          <span key={usage.id} title={title} className="flex items-center gap-1.5">
            <img src={info.logo} alt="" className="h-[15px] w-[15px] shrink-0" style={{ opacity: window ? 1 : 0.55 }} />
            {window ? (
              <>
                <span className="island-value text-[12.5px]">{window.usedPercent}%</span>
                <Gauge value={window.usedPercent} color={info.color} />
              </>
            ) : (
              <span className="text-[12px] text-muted">{usage.state === "loading" ? "…" : "—"}</span>
            )}
          </span>
        );
      })}
    </span>
  );
}

function RefreshIcon({ size = 13 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M20 12a8 8 0 1 1-2.34-5.66" />
      <path d="M20 4v5h-5" />
    </svg>
  );
}

function LogoTile({ logo }: { logo: string }) {
  return (
    <span className="icon-tile" style={{ background: "#1c1d22", border: "var(--hair) solid rgba(255, 255, 255, 0.08)" }}>
      <img src={logo} alt="" className="h-5 w-5" />
    </span>
  );
}

/** One plan, laid out like Muelle's usage detail card. */
function ProviderCard({ usage }: { usage: AiProviderUsage }) {
  const info = providerInfo(usage.id);
  if (!info) return null;
  const sorted = [...usage.windows].sort((a, b) => a.minutes - b.minutes);
  const main = usage.state === "ready" ? sorted[0] : undefined;
  const rest = usage.state === "ready" ? sorted.slice(1) : [];

  let body: ReactNode;
  if (main) {
    const reset = resetText(main);
    body = (
      <>
        <div className="mt-3">
          <Meter value={main.usedPercent} color={info.color} />
        </div>
        {reset && <div className="mt-2 text-end text-[12px] text-muted">{reset}</div>}
        {rest.map((window) => (
          <div
            key={window.minutes}
            className="mt-2.5 flex items-center justify-between gap-3 border-t pt-2.5 text-[12px]"
            style={{ borderColor: "var(--card-stroke)" }}
          >
            <span className="font-semibold">
              {windowTitle(window.minutes)} · <span dir="ltr">{window.usedPercent}%</span>
            </span>
            <span className="text-muted">{resetText(window)}</span>
          </div>
        ))}
      </>
    );
  } else {
    body = <div className="mt-3 text-[12px] text-muted">{stateText(usage)}</div>;
  }

  return (
    <div className="card p-4">
      <div className="flex items-start gap-3">
        <LogoTile logo={info.logo} />
        <div className="min-w-0 flex-1">
          <div className="truncate text-[14px] font-semibold">{info.name}</div>
          <div className="truncate text-[12px] text-muted">{main ? windowTitle(main.minutes) : info.app}</div>
        </div>
        {main && (
          <div className="shrink-0 text-end">
            <div dir="ltr" className="island-value text-[24px] leading-none">
              {main.usedPercent}%
            </div>
            <div className="mt-1 text-[11px] text-muted">בשימוש</div>
          </div>
        )}
      </div>
      {body}
    </div>
  );
}

function ago(ms: number, now: Date): string {
  const minutes = Math.max(0, Math.floor((now.getTime() - ms) / 60_000));
  if (minutes === 0) return "עודכן עכשיו";
  if (minutes === 1) return "עודכן לפני דקה";
  return `עודכן לפני ${minutes} דק׳`;
}

/** The panel's AI section: a title with a refresh pill, a card per plan, and when it was read. */
export function AiUsageSection({ config }: { config: Config | null }) {
  const { providers } = useAiUsage();
  const now = useMinuteClock();
  const list = ordered(providers, config);
  if (!config?.aiUsage?.providers?.length) return null;
  const times = list.map((p) => p.fetchedAt).filter((t): t is number => !!t);
  const updated = times.length ? Math.min(...times) : null;
  return (
    <div className="flex flex-col gap-2.5" style={{ gridColumn: "1 / -1" }}>
      <div className="flex items-center gap-2 ps-1">
        <div className="flex-1 text-[14px] font-semibold">שימוש ב-AI</div>
        <button type="button" className="panel-pill" onClick={() => void native.refreshAiUsage()}>
          <RefreshIcon />
          רענון
        </button>
      </div>
      {list.length > 0 ? (
        <div className={`grid gap-2.5 ${list.length > 1 ? "grid-cols-2" : ""}`}>
          {list.map((usage) => (
            <ProviderCard key={usage.id} usage={usage} />
          ))}
        </div>
      ) : (
        <div className="card p-4 text-[12px] text-muted">טוען…</div>
      )}
      {updated && <div className="text-center text-[12px] text-muted">{ago(updated, now)}</div>}
    </div>
  );
}
