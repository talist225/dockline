import {
  addWidget,
  getZone,
  moveWidget,
  removeWidget,
  updateWidgetOptions,
  ZONES,
  type Config,
  type WidgetType,
  type ZoneKey,
} from "../lib/config";
import { widgetLabel, WIDGET_TYPES } from "../widgets/widgets";
import { Card } from "./controls";

/** Every zone as a list: reorder, move between bars, options, add, remove. */
export default function WidgetsEditor({ config, update }: { config: Config; update: (next: Config) => void }) {
  const zones = ZONES.filter((z) => (z.key.startsWith("topBar") ? config.topBar.enabled : config.dock.enabled));
  return (
    <div className="flex flex-col gap-6">
      <p className="m-0 text-[13px] text-muted">
        אפשר גם לגרור ווידג'טים ישירות על השורה: קליק ימני על השורה ← "מצב עריכה".
      </p>
      {zones.map((zone) => (
        <ZoneList key={zone.key} zone={zone.key} title={zone.label} config={config} update={update} />
      ))}
    </div>
  );
}

/** The one on/off option some widgets have. */
const OPTION_TOGGLES: Record<string, { key: string; label: string }> = {
  clock: { key: "showDate", label: "הצגת תאריך" },
  media: { key: "showArtist", label: "הצגת אמן" },
  performance: { key: "showRam", label: "הצגת זיכרון" },
};

function ZoneList({ zone, title, config, update }: { zone: ZoneKey; title: string; config: Config; update: (next: Config) => void }) {
  const items = getZone(config, zone);
  return (
    <Card title={title}>
      {items.length === 0 && <div className="px-5 py-4 text-[13px] text-muted">ריק</div>}
      {items.map((item, index) => (
        <div key={item.id} className="flex items-center gap-3 border-b border-white/[.06] px-5 py-3 last:border-b-0">
          <span className="w-28 text-[14px] font-semibold">{widgetLabel(item.widget)}</span>

          {OPTION_TOGGLES[item.widget] && (
            <label className="flex items-center gap-2 text-[13px] text-muted">
              <input
                type="checkbox"
                checked={item.options[OPTION_TOGGLES[item.widget].key] !== false}
                onChange={(e) =>
                  update(updateWidgetOptions(config, zone, item.id, { [OPTION_TOGGLES[item.widget].key]: e.target.checked }))
                }
                style={{ accentColor: "var(--color-accent)" }}
              />
              {OPTION_TOGGLES[item.widget].label}
            </label>
          )}

          <div className="ms-auto flex items-center gap-1.5">
            <select
              aria-label="מיקום"
              value={zone}
              onChange={(e) => {
                const to = e.target.value as ZoneKey;
                update(moveWidget(config, zone, item.id, to, getZone(config, to).length));
              }}
              className="h-8 rounded-lg border border-white/10 bg-[#24223a] px-2 text-[12px]"
            >
              {ZONES.map((z) => (
                <option key={z.key} value={z.key}>
                  {z.label}
                </option>
              ))}
            </select>
            <IconButton label="הזזה קדימה" disabled={index === 0} onClick={() => update(moveWidget(config, zone, item.id, zone, index - 1))}>
              ↑
            </IconButton>
            <IconButton
              label="הזזה אחורה"
              disabled={index === items.length - 1}
              onClick={() => update(moveWidget(config, zone, item.id, zone, index + 2))}
            >
              ↓
            </IconButton>
            <IconButton label="הסרה" onClick={() => update(removeWidget(config, zone, item.id))}>
              ×
            </IconButton>
          </div>
        </div>
      ))}
      <div className="px-5 py-3">
        <select
          aria-label={`הוספת ווידג'ט ל${title}`}
          value=""
          onChange={(e) => e.target.value && update(addWidget(config, zone, e.target.value as WidgetType))}
          className="h-8 rounded-lg border border-dashed border-white/20 bg-transparent px-2 text-[13px] text-muted"
        >
          <option value="">+ הוספת ווידג'ט</option>
          {WIDGET_TYPES.map((w) => (
            <option key={w.type} value={w.type}>
              {w.label}
            </option>
          ))}
        </select>
      </div>
    </Card>
  );
}

function IconButton({ label, disabled, onClick, children }: { label: string; disabled?: boolean; onClick: () => void; children: string }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={onClick}
      className="flex h-8 w-8 items-center justify-center rounded-lg text-[14px] hover:bg-white/10 disabled:opacity-30 disabled:hover:bg-transparent"
    >
      {children}
    </button>
  );
}
