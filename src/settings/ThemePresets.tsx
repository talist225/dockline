import { useState } from "react";
import type { Config, ThemeStyle } from "../lib/config";
import { Card } from "./controls";

type Theme = Config["theme"];

/** Each preset changes only the look. Bar positions, modes and widgets stay. */
const PRESETS: { style: ThemeStyle; name: string; hint: string; theme: Partial<Theme>; preview: string }[] = [
  {
    style: "glass",
    name: "זכוכית",
    hint: "טשטוש של Windows וקצה מואר",
    theme: { style: "glass", material: "acrylic", accent: "#A99BFF", barOpacity: 0.18, dockOpacity: 0.78, radius: 22 },
    preview: "#3a3466",
  },
  {
    style: "minimal",
    name: "מינימלי",
    hint: "שקט, אטום, בלי ברק",
    theme: { style: "minimal", material: "solid", accent: "#D9D6E8", barOpacity: 0.92, dockOpacity: 0.94, radius: 14 },
    preview: "#26242e",
  },
  {
    style: "pro",
    name: "מקצועי",
    hint: "צפוף, פינות ישרות יותר",
    theme: { style: "pro", material: "solid", accent: "#5FD4C0", barOpacity: 0.95, dockOpacity: 0.96, radius: 10 },
    preview: "#0f1a1f",
  },
];

const THEME_KEYS: (keyof Theme)[] = ["style", "accent", "font", "monoFont", "radius", "material", "barOpacity", "dockOpacity"];

/** Only known theme fields with the right types; anything else is ignored. */
function parseTheme(text: string): Partial<Theme> | null {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    return null;
  }
  if (!raw || typeof raw !== "object") return null;
  const source = ("theme" in raw ? (raw as { theme: unknown }).theme : raw) as Record<string, unknown>;
  if (!source || typeof source !== "object") return null;
  const out: Record<string, unknown> = {};
  for (const key of THEME_KEYS) {
    const value = source[key];
    if (value === undefined) continue;
    const numeric = key === "radius" || key === "barOpacity" || key === "dockOpacity";
    if (numeric ? typeof value === "number" && Number.isFinite(value) : typeof value === "string") out[key] = value;
  }
  return Object.keys(out).length > 0 ? (out as Partial<Theme>) : null;
}

export default function ThemePresets({ config, apply }: { config: Config; apply: (theme: Partial<Theme>) => void }) {
  const [importing, setImporting] = useState(false);
  const [text, setText] = useState("");
  const [note, setNote] = useState<{ text: string; error?: boolean } | null>(null);

  const exportTheme = async () => {
    const json = JSON.stringify({ theme: config.theme }, null, 2);
    try {
      await navigator.clipboard.writeText(json);
      setNote({ text: "הערכה הועתקה. אפשר להדביק ולשתף אותה" });
    } catch {
      setText(json);
      setImporting(true);
      setNote({ text: "לא הצלחתי להעתיק. הערכה מופיעה בתיבה למטה" });
    }
  };

  const importTheme = () => {
    const theme = parseTheme(text);
    if (!theme) {
      setNote({ text: "זה לא נראה כמו ערכת עיצוב. מדביקים את מה שהועתק ב\"ייצוא\"", error: true });
      return;
    }
    apply(theme);
    setImporting(false);
    setText("");
    setNote({ text: "הערכה הוחלה" });
  };

  return (
    <Card title="ערכות עיצוב">
      <div className="grid grid-cols-3 gap-3 p-4">
        {PRESETS.map((preset) => {
          const active = (config.theme.style ?? "glass") === preset.style;
          return (
            <button
              key={preset.style}
              type="button"
              onClick={() => apply(preset.theme)}
              aria-pressed={active}
              className="rounded-xl border p-3 text-start transition-colors hover:bg-white/[.06]"
              style={{
                borderColor: active ? "var(--color-accent)" : "rgba(255,255,255,.1)",
                borderWidth: active ? 2 : 1,
                background: "rgba(255,255,255,.03)",
              }}
            >
              <div className="flex h-12 items-start rounded-lg p-1.5" style={{ background: preset.preview }}>
                <div
                  className="h-2.5 w-full rounded-full"
                  style={{
                    background: preset.style === "glass" ? "rgba(255,255,255,.18)" : "rgba(255,255,255,.1)",
                    borderTop: preset.style === "glass" ? "1px solid rgba(255,255,255,.45)" : undefined,
                    borderRadius: preset.style === "pro" ? 3 : 999,
                  }}
                />
              </div>
              <div className="mt-2 text-[14px] font-semibold">{preset.name}</div>
              <div className="text-[12px] text-muted">{preset.hint}</div>
            </button>
          );
        })}
      </div>
      <div className="flex flex-wrap items-center gap-2 border-t border-white/[.06] px-5 py-3">
        <button type="button" onClick={() => void exportTheme()} className="h-9 rounded-lg border border-white/15 px-4 text-[13px] hover:bg-white/10">
          ייצוא הערכה הנוכחית
        </button>
        <button
          type="button"
          onClick={() => {
            setImporting((v) => !v);
            setNote(null);
          }}
          className="h-9 rounded-lg border border-white/15 px-4 text-[13px] hover:bg-white/10"
        >
          ייבוא ערכה
        </button>
        {note && (
          <span role="status" className="text-[12px]" style={{ color: note.error ? "#ff9a9e" : "var(--color-muted)" }}>
            {note.text}
          </span>
        )}
      </div>
      {importing && (
        <div className="flex flex-col gap-2 px-5 pb-4">
          <textarea
            dir="ltr"
            value={text}
            onChange={(e) => {
              setText(e.target.value);
              setNote(null);
            }}
            placeholder='{"theme": {"accent": "#A99BFF", ...}}'
            className="h-28 rounded-lg border border-white/10 bg-[#24223a] p-2 font-mono text-[12px]"
            style={{ userSelect: "text" }}
          />
          <div>
            <button type="button" onClick={importTheme} className="h-9 rounded-lg border border-white/15 px-4 text-[13px] hover:bg-white/10">
              החלה
            </button>
          </div>
        </div>
      )}
      <p className="m-0 px-5 pb-4 text-[12px] text-muted">ערכה משנה רק את המראה. המיקומים, המצב הממוזער והווידג'טים נשארים כמו שהם.</p>
    </Card>
  );
}
