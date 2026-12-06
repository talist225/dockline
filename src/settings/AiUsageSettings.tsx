import type { Config, HandleItem } from "../lib/config";
import { native } from "../lib/native";
import { useAiUsage } from "../lib/system";
import { AI_PROVIDERS, stateText, windowTitle } from "../widgets/aiUsage";
import { Card, Row, Segmented, Toggle } from "./controls";

/**
 * Which AI plans show their usage, in what order, and what the island
 * shows for each. Dockline only reads the sign-in each tool saved on this
 * PC; it never changes it.
 */
export default function AiUsageSettings({ config, update }: { config: Config; update: (next: Config) => void }) {
  const { providers: usage } = useAiUsage();
  const settings = config.aiUsage ?? { providers: [], islandWindow: "short" as const };
  const chosen = settings.providers;
  const set = (patch: Partial<Config["aiUsage"]>) => update({ ...config, aiUsage: { ...settings, ...patch } });

  const toggle = (id: string, on: boolean) => set({ providers: on ? [...chosen, id] : chosen.filter((p) => p !== id) });
  const move = (id: string, step: -1 | 1) => {
    const index = chosen.indexOf(id);
    const target = index + step;
    if (index < 0 || target < 0 || target >= chosen.length) return;
    const next = [...chosen];
    [next[index], next[target]] = [next[target], next[index]];
    set({ providers: next });
  };

  const handleItems: HandleItem[] = config.topBar.handleItems?.length ? config.topBar.handleItems : ["clock"];
  const inIsland = handleItems.includes("ai");
  const setInIsland = (on: boolean) => {
    const items: HandleItem[] = on ? [...handleItems.filter((i) => i !== "ai"), "ai"] : handleItems.filter((i) => i !== "ai");
    update({ ...config, topBar: { ...config.topBar, handleItems: items.length ? items : ["clock"] } });
  };

  // Chosen plans first, in their order; then the rest.
  const ordered = [
    ...chosen.map((id) => AI_PROVIDERS.find((p) => p.id === id)).filter((p): p is (typeof AI_PROVIDERS)[number] => !!p),
    ...AI_PROVIDERS.filter((p) => !chosen.includes(p.id)),
  ];

  return (
    <>
      <Card title="תוכניות">
        <div className="border-b border-white/[.06] px-5 py-4">
          <div className="mb-1 text-[14px] font-semibold">מה מוצג</div>
          <div className="mb-3 text-[12px] text-muted">
            כמה מהמכסה של כל תוכנית כבר נוצל, לפי החיבור שהכלי עצמו שמר במחשב הזה. קריאה בלבד: שום דבר בחיבור לא משתנה
          </div>
          <div className="flex flex-col gap-1.5">
            {ordered.map((provider) => {
              const on = chosen.includes(provider.id);
              const index = chosen.indexOf(provider.id);
              const reading = usage.find((u) => u.id === provider.id);
              let status = "כבוי";
              if (on && reading) {
                if (reading.state === "ready") {
                  status = [...reading.windows]
                    .sort((a, b) => a.minutes - b.minutes)
                    .map((w) => `${windowTitle(w.minutes)}: ${w.usedPercent}%`)
                    .join(" · ");
                } else status = stateText(reading);
              } else if (on) status = "טוען…";
              return (
                <div key={provider.id} className="flex items-center gap-3 rounded-lg bg-white/[.03] px-3 py-2">
                  <span
                    className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[9px]"
                    style={{ background: "#1c1d22", border: "var(--hair) solid rgba(255, 255, 255, 0.08)" }}
                  >
                    <img src={provider.logo} alt="" className="h-[18px] w-[18px]" />
                  </span>
                  <div className="flex min-w-0 flex-1 flex-col">
                    <span className="text-[13px] font-semibold">
                      {provider.name} <span className="font-normal text-muted">· {provider.app}</span>
                    </span>
                    <span className="truncate text-[11px] text-muted">{status}</span>
                  </div>
                  {on && (
                    <div className="flex gap-1">
                      <button
                        type="button"
                        aria-label={`${provider.name} קודם`}
                        disabled={index === 0}
                        onClick={() => move(provider.id, -1)}
                        className="h-7 w-7 rounded-md border border-white/10 text-[12px] hover:bg-white/10 disabled:opacity-30"
                      >
                        ↑
                      </button>
                      <button
                        type="button"
                        aria-label={`${provider.name} אחר כך`}
                        disabled={index === chosen.length - 1}
                        onClick={() => move(provider.id, 1)}
                        className="h-7 w-7 rounded-md border border-white/10 text-[12px] hover:bg-white/10 disabled:opacity-30"
                      >
                        ↓
                      </button>
                    </div>
                  )}
                  <Toggle checked={on} onChange={(value) => toggle(provider.id, value)} label={provider.name} />
                </div>
              );
            })}
          </div>
        </div>
        <Row label="רענון" hint="המספרים מתעדכנים לבד כל 5 דקות">
          <button
            type="button"
            onClick={() => void native.refreshAiUsage()}
            className="h-8 rounded-lg border border-white/10 px-3.5 text-[13px] hover:bg-white/10"
          >
            רענון עכשיו
          </button>
        </Row>
      </Card>

      <Card title="באי שבשורה העליונה">
        <Row
          label="הצגה באי"
          hint={
            config.topBar.mode === "collapsed"
              ? "לוגו, אחוז וטבעת לכל תוכנית, כמו ב-Muelle"
              : "האי מופיע כשהשורה העליונה במצב ידית (שורה עליונה › תצוגה)"
          }
        >
          <Toggle label="הצגה באי" checked={inIsland} onChange={setInIsland} />
        </Row>
        <Row label="מה האי מראה" hint="המכסה הקצרה (5 שעות) או השבועית. בפאנל רואים את שתיהן">
          <Segmented<"short" | "week">
            label="מה האי מראה"
            value={settings.islandWindow}
            onChange={(islandWindow) => set({ islandWindow })}
            options={[
              { value: "short", label: "5 שעות" },
              { value: "week", label: "שבועי" },
            ]}
          />
        </Row>
      </Card>
    </>
  );
}
